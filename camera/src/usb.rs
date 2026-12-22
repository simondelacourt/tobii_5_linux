//! Rust adaptation of the session and image protocol in njmill/tobii-linux,
//! tools/app/tobii-ttp-mux.c (Apache-2.0). No file capture or display writes.
use hmac::{Hmac, Mac};
use md5::Md5;
use rusb::{DeviceHandle, GlobalContext};
use std::{
    io::{self, Error, ErrorKind},
    time::{Duration, Instant},
};
const TIMEOUT: Duration = Duration::from_secs(1);
const EYES: u32 = 0x500;
const IMAGE: u32 = 0x50e;

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "Invalid Tobii packet")
}
fn number(bytes: &[u8]) -> io::Result<u32> {
    Ok(u32::from_be_bytes(
        bytes.get(..4).ok_or_else(invalid)?.try_into().unwrap(),
    ))
}
fn tlv<'a>(bytes: &mut &'a [u8]) -> io::Result<(u8, &'a [u8])> {
    let header = bytes.get(..5).ok_or_else(invalid)?;
    let len = number(&header[1..])? as usize;
    let (value, rest) = bytes[5..].split_at_checked(len).ok_or_else(invalid)?;
    *bytes = rest;
    Ok((header[0], value))
}
fn integer(bytes: &mut &[u8]) -> io::Result<u32> {
    let (kind, value) = tlv(bytes)?;
    if kind != 2 {
        return Err(invalid());
    }
    number(value)
}
fn add(out: &mut Vec<u8>, kind: u8, val: u32) {
    out.extend([kind, 0, 0, 0, 4]);
    out.extend(val.to_be_bytes());
}

/// Tracker-space eye origins (mm), in wearer left/right order.
/// A missing eye must never inherit the previous frame's position.
#[derive(Clone, Copy, Debug, Default)]
pub struct Eyes {
    pub origins: [Option<[f64; 3]>; 2],
    pub raw: [Option<[f64; 3]>; 2],
}

fn field<'a>(bytes: &mut &'a [u8], kind: u8, size: usize) -> io::Result<&'a [u8]> {
    let (tag, value) = tlv(bytes)?;
    if tag != kind || value.len() != size {
        return Err(invalid());
    }
    Ok(value)
}

fn point3(fields: &mut &[u8]) -> io::Result<[f64; 3]> {
    if number(field(fields, 5, 4)?)? != 0x031f41 {
        return Err(invalid());
    }
    let mut point = [0.; 3];
    for v in &mut point {
        let bytes = field(fields, 4, 8)?;
        *v = i64::from_be_bytes(bytes.try_into().unwrap()) as f64 / 4398046511104.;
    }
    Ok(point)
}

// Diagnostic only. Do not write display settings when opening the camera.
fn reset_area(data: &[u8]) -> io::Result<bool> {
    let mut fields = data.get(2..).ok_or_else(invalid)?;
    let [tl, tr, bl] = [
        point3(&mut fields)?,
        point3(&mut fields)?,
        point3(&mut fields)?,
    ];
    Ok((tr[0] - tl[0]).abs() < 50. || (tl[1] - bl[1]).abs() < 50.)
}

// XDS row, column and Q22.42 point layout from TobiiArgus (ATTRIBUTION.md).
fn eyes(data: &[u8]) -> io::Result<Eyes> {
    let mut fields = data.get(2..).ok_or_else(invalid)?;
    let row = number(field(&mut fields, 5, 4)?)?;
    if row & 0xffff != 3000 {
        return Err(invalid());
    }
    let mut result = Eyes::default();
    let mut valid = [false; 2];
    let mut origins_valid = [None; 2];
    for _ in 0..((row >> 16) & 0xfff) {
        if number(field(&mut fields, 5, 4)?)? != 0x020bb9 {
            return Err(invalid());
        }
        let id = integer(&mut fields)?;
        match id {
            2 | 8 | 0x17 | 0x18 => {
                let point = point3(&mut fields)?;
                let pair = if id < 0x17 {
                    &mut result.origins
                } else {
                    &mut result.raw
                };
                pair[usize::from(id == 8 || id == 0x18)] = (point[2] > 0.).then_some(point);
            }
            0x16 | 0x15 => {
                origins_valid[usize::from(id == 0x15)] = Some(integer(&mut fields)? == 1)
            }
            7 | 13 => valid[usize::from(id == 13)] = integer(&mut fields)? == 0,
            _ => {
                let (tag, v) = tlv(&mut fields)?;
                if tag == 5 {
                    let n = (number(v)? >> 16) & 0xfff;
                    for _ in 0..n {
                        tlv(&mut fields)?;
                    }
                }
            }
        }
    }
    for (i, ok) in valid.into_iter().enumerate() {
        if !origins_valid[i].unwrap_or(ok) {
            result.origins[i] = None;
            result.raw[i] = None;
        }
    }
    Ok(result)
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub pixels: Vec<u8>,
}
fn image(data: &[u8]) -> io::Result<Image> {
    let mut fields = data.get(2..).ok_or_else(invalid)?;
    let mut dims = [0usize; 4];
    let mut pixels = None;
    while fields.len() >= 5 {
        if tlv(&mut fields)?.0 != 5 {
            return Err(invalid());
        }
        if fields.first() == Some(&5) {
            tlv(&mut fields)?;
        }
        let id = integer(&mut fields)?;
        let (_, v) = tlv(&mut fields)?;
        match id {
            2..=5 => dims[id as usize - 2] = number(v)? as usize,
            6 => {
                let len = number(v)? as usize;
                pixels = Some(v[4..].get(..len).ok_or_else(invalid)?.to_vec());
            }
            _ => {}
        }
    }
    let [bits, width, stride, height] = dims;
    let stride = if stride == 0 { width } else { stride };
    let pixels = pixels.ok_or_else(invalid)?;
    if bits != 8
        || width == 0
        || height == 0
        || width > stride
        || stride.checked_mul(height).is_none_or(|n| n > pixels.len())
    {
        return Err(invalid());
    }
    Ok(Image {
        width,
        height,
        stride,
        pixels,
    })
}

struct Packet {
    kind: u32,
    seq: u32,
    op: u32,
    data: Vec<u8>,
}
pub struct Camera {
    pub display_reset: bool,
    device: DeviceHandle<GlobalContext>,
    seq: u32,
    buffer: Vec<u8>,
}
impl Camera {
    pub fn open() -> io::Result<Self> {
        let device = rusb::open_device_with_vid_pid(0x2104, 0x0313)
            .ok_or_else(|| Error::other("Tobii 5 missing or USB access denied"))?;
        device
            .claim_interface(0)
            .map_err(|e| Error::other(format!("Cannot claim tracker. {e}")))?;
        device
            .write_control(0x41, 0x41, 0, 0, &[], TIMEOUT)
            .map_err(Error::other)?;
        let mut cam = Self {
            device,
            seq: 0,
            display_reset: false,
            buffer: Vec::new(),
        };
        // A previous client may have closed mid-frame. Drain pending transfers before hello.
        let mut stale = [0u8; 16384];
        for _ in 0..128 {
            match cam
                .device
                .read_bulk(0x83, &mut stale, Duration::from_millis(20))
            {
                Ok(_) => continue,
                Err(rusb::Error::Timeout) => break,
                Err(e) => return Err(Error::other(e)),
            }
        }
        cam.start()?;
        Ok(cam)
    }
    fn send(&mut self, op: u32, payload: &[u8]) -> io::Result<()> {
        self.seq = self.seq.wrapping_add(1);
        let mut bytes = vec![0; 4];
        bytes.extend((24 + payload.len() as u32).to_le_bytes());
        for v in [0x51, self.seq, 0, op, 0, payload.len() as u32] {
            bytes.extend(v.to_be_bytes());
        }
        bytes.extend(payload);
        if self
            .device
            .write_bulk(5, &bytes, TIMEOUT)
            .map_err(Error::other)?
            != bytes.len()
        {
            return Err(invalid());
        }
        Ok(())
    }
    fn read(&mut self, deadline: Instant) -> io::Result<Packet> {
        loop {
            if self.buffer.len() >= 32 {
                let b = &self.buffer;
                let end = 32 + number(&b[28..])? as usize;
                if b[0] != 1 || end > 2 * 1024 * 1024 {
                    return Err(invalid());
                }
                if b.len() >= end {
                    let p = Packet {
                        kind: number(&b[8..])?,
                        seq: number(&b[12..])?,
                        op: number(&b[20..])?,
                        data: b[32..end].to_vec(),
                    };
                    self.buffer.drain(..end);
                    return Ok(p);
                }
            }
            if Instant::now() >= deadline {
                return Err(Error::new(ErrorKind::TimedOut, "Tobii stream timed out"));
            }
            let mut chunk = [0; 16384];
            let n = match self
                .device
                .read_bulk(0x83, &mut chunk, Duration::from_millis(100))
            {
                Ok(n) => n,
                Err(rusb::Error::Timeout) => continue,
                Err(e) => return Err(Error::other(e)),
            };
            let skip = if self.buffer.len() >= 32 && n >= 8 && chunk.starts_with(&[1, 0, 0, 0]) {
                8
            } else {
                0
            };
            self.buffer.extend_from_slice(&chunk[skip..n]);
        }
    }
    fn request(&mut self, op: u32, payload: &[u8]) -> io::Result<Vec<u8>> {
        self.send(op, payload)?;
        let until = Instant::now() + TIMEOUT * 3;
        loop {
            let p = self
                .read(until)
                .map_err(|e| Error::other(format!("Tobii request {op:x}: {e}")))?;
            if p.kind == 0x52 && p.seq == self.seq {
                return Ok(p.data);
            }
        }
    }
    fn subscribe(&mut self, stream: u32) -> io::Result<()> {
        let mut p = vec![0, 0];
        add(&mut p, 2, stream);
        add(&mut p, 0x17, 0);
        self.send(0x4c4, &p)
    }
    fn start(&mut self) -> io::Result<()> {
        let mut hello = vec![0, 0, 0x17, 0, 0, 0, 40, 0, 0, 0, 9];
        for i in 0..9 {
            hello.extend([0, 1, 0, i]);
        }
        self.request(0x3e8, &hello)?;
        let query = self.request(0x640, &[0, 0])?;
        let realm = integer(&mut query.get(2..).ok_or_else(invalid)?)?;
        let mut p = vec![0, 0];
        add(&mut p, 2, realm);
        p.push(0);
        let open = self.request(0x76c, &p)?;
        if realm != 0 {
            let mut fields = open.get(2..).ok_or_else(invalid)?;
            let mut reply = vec![0, 0];
            for _ in 0..2 {
                add(&mut reply, 2, integer(&mut fields)?);
            }
            if fields.is_empty() {
                return Err(invalid());
            }
            // Fixed interoperability parameter published by both Linux projects.
            let mut mac = Hmac::<Md5>::new_from_slice(b"IS2LJC6GIRBBEK2K\0").unwrap();
            mac.update(fields);
            reply.extend(mac.finalize().into_bytes());
            self.request(0x776, &reply)?;
        }
        self.subscribe(EYES)?;
        self.display_reset = reset_area(&self.request(0x596, &[])?).unwrap_or(false);
        self.subscribe(IMAGE)
    }
    pub fn next_image(&mut self) -> io::Result<Image> {
        self.next_frame().map(|(image, _)| image)
    }
    /// Pair each image with at most one preceding notification by host arrival.
    pub fn next_frame(&mut self) -> io::Result<(Image, Option<Eyes>)> {
        let mut latest = None;
        let image = self.observe_frame(|at, sample| latest = Some((at, sample)))?;
        Ok((
            image,
            latest
                .filter(|(at, _)| at.elapsed() <= Duration::from_millis(50))
                .map(|(_, sample)| sample),
        ))
    }
    /// Observe notifications as they are decoded instead of waiting for the image.
    pub fn observe_frame(&mut self, mut observe: impl FnMut(Instant, Eyes)) -> io::Result<Image> {
        let until = Instant::now() + TIMEOUT * 2;
        loop {
            let p = self.read(until)?;
            if p.kind != 0x53 {
                continue;
            }
            match p.op {
                EYES => observe(Instant::now(), eyes(&p.data).unwrap_or_default()),
                IMAGE => return image(&p.data),
                _ => {}
            }
        }
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self
            .device
            .write_control(0x41, 0x42, 0, 0, &[], Duration::from_millis(500));
    }
}

#[test]
fn rejects_partial_images_and_invalid_stride() {
    let packet = |stride| {
        let mut data = vec![0, 0];
        for (id, val) in [(2, 8), (3, 2), (4, stride), (5, 2), (6, 4)] {
            add(&mut data, 5, 0);
            add(&mut data, 2, id);
            if id == 6 {
                data.extend([1, 0, 0, 0, 8, 0, 0, 0, 4, 10, 20, 30, 40]);
            } else {
                add(&mut data, 2, val);
            }
        }
        data
    };
    let data = packet(2);
    for end in 0..data.len() {
        assert!(image(&data[..end]).is_err());
    }
    assert!(image(&packet(1)).is_err());
    let mut frame = image(&data).unwrap();
    frame.enhance();
    assert_eq!((frame.pixels[0], frame.pixels[3]), (0, 255));
}

#[test]
fn eye_rows_check_each_eye_and_skip_unrelated_points() {
    fn point(data: &mut Vec<u8>, xyz: [i64; 3]) {
        add(data, 5, 0x031f41);
        for v in xyz {
            data.extend([4, 0, 0, 0, 8]);
            data.extend((v << 42).to_be_bytes());
        }
    }
    let mut data = vec![0, 0];
    add(&mut data, 5, (7 << 16) | 3000);
    for id in [3, 0x17, 0x18, 7, 13, 0x16, 0x15] {
        add(&mut data, 5, 0x020bb9);
        add(&mut data, 2, id);
        match id {
            3 | 0x17 => point(&mut data, [-32, 15, 600]),
            0x18 => point(&mut data, [32, 15, 600]),
            _ => add(&mut data, 2, u32::from(id == 0x16)),
        }
    }
    for end in 0..data.len() {
        assert!(eyes(&data[..end]).is_err());
    }
    assert_eq!(eyes(&data).unwrap().raw, [Some([-32., 15., 600.]), None]);
    for (width, reset) in [(4, true), (1000, false)] {
        let mut area = vec![0, 0];
        for p in [[0, 500, 0], [width, 500, 0], [0, 0, 0]] {
            point(&mut area, p);
        }
        assert_eq!(reset_area(&area).unwrap(), reset);
    }
}
