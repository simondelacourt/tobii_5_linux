//! Experimental head-only provider. Rust adaptation of the discovery subset
//! of njmill/tobii-linux's middleware (Apache-2.0). See ATTRIBUTION.md.
#[allow(dead_code)]
#[path = "../bridge/src/sesp.rs"]
mod sesp;

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener},
    thread,
    time::Duration,
};

const ADDRESS: (Ipv4Addr, u16) = (Ipv4Addr::LOCALHOST, 4455);

#[derive(Default)]
struct Fields(Vec<u8>);
impl Fields {
    fn field(&mut self, tag: u8, bytes: &[u8]) {
        self.0.push(tag);
        self.0
            .extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        self.0.extend_from_slice(bytes);
    }
    fn number(&mut self, kind: u8, n: u32) {
        self.field(kind, &n.to_be_bytes())
    }
    fn entries(&mut self, values: &[(u32, &str)]) {
        for &(id, value) in values {
            self.number(5, 0x22710);
            self.number(2, id);
            self.text(value);
        }
    }
    fn point(&mut self, coords: [f64; 3]) {
        self.number(5, 0x31f41);
        for v in coords {
            self.field(4, &((v * 4398046511104.) as i64).to_be_bytes());
        }
    }
    fn text(&mut self, s: &str) {
        let size = (s.len() as u32).to_be_bytes();
        self.field(0x14, &[size.as_slice(), s.as_bytes()].concat());
    }
}

fn response(seq: u32, object: u32, screen: [u32; 2]) -> Vec<u8> {
    let mut fields = Fields(vec![0, 0]);
    let mut status = 0;
    match object {
        0x03e8 => fields.number(2, 0x10008),
        0x0640 => {
            for _ in 0..3 {
                fields.number(2, 0)
            }
        }
        0x076c | 0x0672 | 0x0c62 | 0x04ce => fields.0.clear(),
        0x058c => {
            for text in [sesp::SERIAL, sesp::MODEL, "IS5", sesp::VERSION] {
                fields.text(text)
            }
        }
        0x06a4 => fields.text(sesp::MODEL),
        0x0532 => fields.entries(&[
            (0, "Peripheral"),
            (1, "true"),
            (2, "HELLO_NIR"),
            (3, "IS5LEYETRACKER5"),
            (5, "false"),
            (6, "false"),
            (7, "false"),
            (12, "4"),
        ]),
        0x05d2 => fields.entries(&[
            (0, "false"),
            (1, "false"),
            (2, "false"),
            (3, "false"),
            (4, ""),
            (5, "ok"),
            (6, "ok"),
            (7, "0"),
            (8, "false"),
        ]),
        0x083e => {
            // Nominal tracker geometry from the reference, not a user calibration.
            fields.number(2, 2);
            fields.number(3, 184 << 16);
            fields.number(3, 20 << 16);
            fields.point([0., -0.16, 13.85]);
            fields.point([0., 5.38, 9.86]);
        }
        0x0546 => {
            // Upstream launcher selects headpose capability 12, leaving 10 off.
            fields.number(5, 0xe0100);
            fields.number(2, 10000);
            for i in 0..13 {
                fields.number(5, 0x22710);
                fields.number(2, i);
                fields.text(if matches!(i, 0..=2 | 5..=9 | 11..=12) {
                    "true"
                } else {
                    "false"
                });
            }
        }
        0x04b0 => {
            // Match the upstream host-headpose catalog. These are discovery
            // descriptors. Only presence events are served over TCP.
            fields.number(5, 0xa0100);
            fields.number(2, 5001);
            for (id, name) in [
                (0x500, "gaze"),
                (0x501, "image"),
                (0x504, "presence"),
                (0x508, "image_collection"),
                (0x50e, "primary_camera_image"),
                (0x1770, "algodbg"),
                (0x1771, "is5_sync_stream"),
                (0x1772, "log"),
                (0x1774, "custom"),
                // Upstream aliases use the gaze descriptor with a different ID.
                (0x11, "gaze"),
                (0x10, "gaze"),
                (0x12, "gaze"),
            ] {
                fields.number(5, 0x41389);
                fields.number(2, id);
                fields.text(name);
                fields.text("");
                fields.number(2, if id == 0x508 { 1000 } else { 0 });
            }
        }
        0x0596 => {
            let [w, h] = screen.map(i64::from);
            for (x, y) in [(-w, h), (w, h), (-w, 0)] {
                fields.number(5, 0x31f41);
                for v in [x << 41, y << 42, 0] {
                    fields.field(4, &v.to_be_bytes());
                }
            }
            fields.number(5, 0x10100);
            fields.number(2, 12345);
        }
        0x05b4 => fields.number(2, 1),
        0x0bf4 => fields.number(0x1a, 0),
        _ => {
            status = 0x20000504;
            fields.0.clear();
        }
    }
    let mut out = Vec::new();
    for word in [0x52, seq, 1, object, status, fields.0.len() as u32] {
        out.extend_from_slice(&word.to_be_bytes())
    }
    out.extend(fields.0);
    out
}

fn serve(mut stream: impl Read + Write, screen: [u32; 2]) -> io::Result<()> {
    loop {
        let mut header = [0; 24];
        if stream.read(&mut header[..1])? == 0 {
            return Ok(());
        }
        stream.read_exact(&mut header[1..])?;
        let word = |i: usize| u32::from_be_bytes(header[i..i + 4].try_into().unwrap());
        let len = word(20) as u64;
        if word(0) != 0x51 || len > 1024 * 1024 - 24 {
            return Err(io::Error::other("invalid TTP frame"));
        }
        // Keep only the stream identifier for subscription requests.
        let mut subscription = [0u8; 11];
        let size = if word(12) == 0x04c4 {
            len.min(11) as usize
        } else {
            0
        };
        stream.read_exact(&mut subscription[..size])?;
        let rest = len - size as u64;
        if io::copy(&mut Read::by_ref(&mut stream).take(rest), &mut io::sink())? != rest {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let object = word(12);
        eprintln!("TTP object {object:#x}");
        if subscription == [0, 0, 2, 0, 0, 0, 4, 0, 0, 5, 4] {
            // Presence here describes availability of the software provider.
            let mut ok = response(word(4), 0x076c, screen);
            ok[12..16].copy_from_slice(&object.to_be_bytes());
            stream.write_all(&ok)?;
            let mut event = Fields(vec![0, 0]);
            event.number(5, 0x20bb8);
            event.number(5, 0x20bb9);
            event.number(2, 1);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            event.field(6, &(now.as_micros() as u64).to_be_bytes());
            event.number(5, 0x20bb9);
            event.number(2, 2);
            event.number(1, 1);
            for n in [0x53, 1, 1, 0x504, 0, event.0.len() as u32] {
                stream.write_all(&n.to_be_bytes())?
            }
            stream.write_all(&event.0)?;
        } else {
            stream.write_all(&response(word(4), object, screen))?;
        }
    }
}

fn main() -> io::Result<()> {
    let dimensions = std::env::args()
        .nth(1)
        .ok_or_else(|| io::Error::other("Pass display size as WIDTHxHEIGHT"))?;
    let (width, height) = dimensions
        .split_once('x')
        .ok_or_else(|| io::Error::other("Expected WIDTHxHEIGHT"))?;
    let parse = |s: &str| {
        s.parse::<u16>()
            .ok()
            .filter(|n| *n > 0)
            .map(u32::from)
            .ok_or_else(|| io::Error::other("Invalid display size"))
    };
    let screen = [parse(width)?, parse(height)?];
    let listener = TcpListener::bind(ADDRESS)?;
    println!("Headway experimental TCP discovery ready on localhost. Press Ctrl+C to stop.");
    // Limit simultaneous clients and avoid storing any queries or identifiers.
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| -> io::Result<()> {
                for connection in listener.incoming() {
                    let stream = connection?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
                    let _ = serve(stream, screen);
                }
                Ok(())
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn discovery_and_consecutive_requests() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let service = thread::spawn(move || serve(listener.accept().unwrap().0, [1920, 1080]));
        let mut requests = Vec::new();
        for obj in [1000, 1600u32] {
            for field in [0x51, 42, 1, obj, 0, 3] {
                requests.extend(field.to_be_bytes())
            }
            requests.extend([1, 2, 3])
        }
        for chunk in requests.chunks(7) {
            client.write_all(chunk).unwrap()
        }
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut bytes = Vec::new();
        client.read_to_end(&mut bytes).unwrap();
        service.join().unwrap().unwrap();
        assert_eq!(bytes.len(), 35 + 53);
        assert_eq!(&bytes[..4], &0x52u32.to_be_bytes());
        assert_eq!(&bytes[4..8], &42u32.to_be_bytes());
        assert_eq!(&bytes[31..35], &0x10008u32.to_be_bytes());
        assert_eq!(&bytes[47..51], &1600u32.to_be_bytes());
    }

    #[test]
    fn only_presence_receives_a_subscription_event() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let service = thread::spawn(move || serve(listener.accept().unwrap().0, [1920, 1080]));
        for id in [0x500, 0x504] {
            let mut payload = Fields(vec![0, 0]);
            payload.number(2, id);
            for word in [0x51u32, 2, 1, 0x4c4, 0, payload.0.len() as u32] {
                client.write_all(&word.to_be_bytes()).unwrap()
            }
            client.write_all(&payload.0).unwrap();
        }
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut bytes = Vec::new();
        client.read_to_end(&mut bytes).unwrap();
        service.join().unwrap().unwrap();
        assert_ne!(&bytes[16..20], &[0; 4]);
        assert_eq!(&bytes[40..44], &[0; 4]);
        assert_eq!(&bytes[48..52], &0x53u32.to_be_bytes());
        assert_eq!(&bytes[60..64], &0x504u32.to_be_bytes());
        assert_eq!(
            bytes.len(),
            72 + u32::from_be_bytes(bytes[68..72].try_into().unwrap()) as usize
        );
    }

    #[test]
    fn invalid_length_rejected_before_body() {
        let mut data = [0u8; 24];
        data[3] = 0x51;
        data[20] = 0xff;
        assert!(serve(io::Cursor::new(data), [1, 1]).is_err());
    }
    #[test]
    fn discovery_device_and_no_gaze() {
        let info = response(4, 0x58c, [1, 1]);
        assert!(
            info.windows(sesp::SERIAL.len())
                .any(|s| s == sesp::SERIAL.as_bytes())
        );
        assert_eq!(&sesp::discovery()[8..17], b"127.0.0.1");
        assert_ne!(&response(2, 0x4c4, [1, 1])[16..20], &[0; 4]);
    }
    #[test]
    fn published_metadata_matches_upstream() {
        // FNV-1a of the reference responses with the upstream startup flags
        // (headpose capability, host-headpose stream catalog). No raw fixtures.
        for (object, expected) in [
            (0x546, 0x1baddca1),
            (0x4b0, 0x59789ff1),
            (0x532, 0x17823ecb),
            (0x5d2, 0x0937a268),
            (0x83e, 0xeacc7a10),
        ] {
            let frame = response(7, object, [1920, 1080]);
            assert_eq!(
                frame[24..]
                    .iter()
                    .fold(2166136261u32, |h, b| (h ^ u32::from(*b))
                        .wrapping_mul(16777619)),
                expected,
                "object {object:#x}"
            );
        }
    }

    #[test]
    fn initialize_matches_windows_capture() {
        // SESP frames only. They contain no device ID or machine-specific metadata.
        let request = [
            0x73, 0x65, 0x73, 0x70, 0x3a, 0x00, 0x00, 0x00, 0x49, 0x65, 0x73, 0x70,
            0x04, 0x00, 0x00, 0x00, 0xd4, 0xff, 0xff, 0xff, 0x01, 0x00, 0x00, 0x00,
            0x08, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0xec, 0xff, 0xff, 0xff,
            0x08, 0x00, 0x00, 0x00, 0x11, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x0c, 0x00, 0x04, 0x00, 0x08, 0x00,
            0x0a, 0x00, 0x0d, 0x00, 0x04, 0x00, 0x0c, 0x00, 0x08, 0x00,
        ];
        let reply = [
            0x73, 0x65, 0x73, 0x70, 0x46, 0x00, 0x00, 0x00, 0x35, 0x65, 0x73, 0x70,
            0x04, 0x00, 0x00, 0x00, 0xc8, 0xff, 0xff, 0xff, 0x01, 0x00, 0x00, 0x00,
            0x08, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0xf8, 0xff, 0xff, 0xff,
            0x01, 0x01, 0x01, 0x00, 0x20, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x04, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x00,
            0x0a, 0x00, 0x0d, 0x00, 0x04, 0x00, 0x0c, 0x00, 0x08, 0x00,
        ];
        let mut out = [0; 512];
        assert_eq!(sesp::initialize_channel(&request), Some(0x11));
        assert_eq!(sesp::initialize_request(&mut out, 1, 0x11), request);
        assert_eq!(sesp::reply(&mut out, 1, 2, [0, 0]).unwrap(), reply);
        assert!(sesp::initialize_channel(&request[..request.len() - 1]).is_none());
        let mut invalid = request;
        invalid[36] = 9;
        assert!(sesp::initialize_channel(&invalid).is_none());
    }

    #[test]
    fn tables_do_not_overlap() {
        let mut out = [0; 512];
        let display = sesp::reply(&mut out, 6, 9, [5120, 2160]).unwrap();
        assert_eq!(
            &display[44..52],
            &[5120u32, 2160].map(u32::to_le_bytes).concat()
        );
        for req in [2, 4, 6, 9, 11] {
            let frame = sesp::reply(&mut out, 7, req, [1, 1]).unwrap();
            assert_eq!(sesp::decode(frame), Some((frame.len(), 7, req + 1)));
            for len in 0..frame.len() {
                assert!(sesp::decode(&frame[..len]).is_none());
            }
        }
    }
    #[test]
    fn pose_axes_and_units() {
        let mut out = [0; 512];
        let frame = sesp::pose(&mut out, 12, 0x1234567812345678, 90., -45.);
        assert_eq!(sesp::decode(frame), Some((122, 12, 8)));
        assert_eq!(
            &frame[56..64],
            &[-core::f32::consts::FRAC_PI_4, core::f32::consts::FRAC_PI_2]
                .map(f32::to_le_bytes)
                .concat()
        );
        out[8] ^= 1;
        assert!(sesp::decode(&out).is_none());
    }
}
