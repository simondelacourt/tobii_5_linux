//! Rust adaptation of njmill/tobii-linux's SESP provider (Apache-2.0).
//! See ATTRIBUTION.md. Fixed-size, checked incoming frames, no capture or logging.

pub const SERIAL: &str = "IS5FF-000000000001";
pub const MODEL: &str = "IS5_Large_Eyetracker_5";
pub const NAME: &str = "Eye Tracker 5";
pub const VERSION: &str = "Headway";

pub fn discovery() -> [u8; 520] {
    let mut reply = [0; 520];
    reply[0] = 1;
    reply[4] = 1;
    reply[8..17].copy_from_slice(b"127.0.0.1");
    reply
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
fn half(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
}

// Returns the consumed length too, since a pipe message can batch frames.
pub fn decode(frame: &[u8]) -> Option<(usize, u32, u8)> {
    let size = word(frame, 4)?;
    if frame.get(..4)? != b"sesp" || word(frame, 8)? != size ^ 0x70736573 {
        return None;
    }
    let end = 12 + size as usize;
    let data = frame.get(12..end)?;
    let root = word(data, 0)? as usize;
    let vt = root.checked_add_signed(-(word(data, root)? as i32 as isize))?;
    let len = half(data, vt)?;
    let obj_len = half(data, vt + 2)?;
    if len < 10 || root < 4 || vt.checked_add(len)? > data.len() || root + obj_len > data.len() {
        return None;
    }
    let seq = half(data, vt + 4)?;
    let kind = half(data, vt + 6)?;
    if seq < 4 || kind < 4 || seq + 4 > obj_len || kind >= obj_len {
        return None;
    }
    Some((end, word(data, root + seq)?, data[root + kind]))
}

fn put(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn table(out: &mut [u8], obj: usize, vt: usize, size: u16, fields: &[u16]) -> usize {
    put(out, obj, (obj as i32 - vt as i32) as u32);
    let len = 4 + 2 * fields.len();
    let mut cursor = vt;
    for value in [len as u16, size].iter().chain(fields) {
        out[cursor..cursor + 2].copy_from_slice(&value.to_le_bytes());
        cursor += 2;
    }
    cursor
}
fn string(out: &mut [u8], field: usize, pos: usize, text: &str) -> usize {
    put(out, field, (pos - field) as u32);
    put(out, pos, text.len() as u32);
    out[pos + 4..pos + 4 + text.len()].copy_from_slice(text.as_bytes());
    (pos + 4 + text.len() + 4) & !3
}

// Wrapper and nested table use the same offsets in every response.
fn encode(out: &mut [u8; 512], seq: u32, kind: u8, body: impl FnOnce(&mut [u8]) -> usize) -> &[u8] {
    out.fill(0);
    let data = &mut out[12..];
    put(data, 0, 4);
    put(data, 8, seq);
    put(data, 12, 8);
    data[16] = kind;
    let vt = body(data);
    let len = table(data, 4, vt, 13, &[4, 12, 8]);
    out[..4].copy_from_slice(b"sesp");
    put(out, 4, len as u32);
    put(out, 8, len as u32 ^ 0x70736573);
    &out[..12 + len]
}

pub fn reply(out: &mut [u8; 512], seq: u32, request: u8, screen: [u32; 2]) -> Option<&[u8]> {
    match request {
        2 => Some(encode(out, seq, 3, |p| {
            // Leave room for all 16 vtable entries before the wrapper.
            p[24..39].fill(1);
            table(
                p,
                20,
                40,
                20,
                &[0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18],
            )
        })),
        9 => Some(encode(out, seq, 10, |p| {
            put(p, 32, screen[0]);
            put(p, 36, screen[1]);
            let vt = string(p, 28, 40, "DEFAULT_MONITOR");
            table(p, 20, vt, 20, &[4, 8, 12, 16])
        })),
        11 => Some(encode(out, seq, 12, |p| {
            put(p, 24, 4);
            put(p, 28, 1);
            put(p, 32, 4);
            let mut cursor = 68;
            for (i, s) in [
                "tobii-ttp://IS5FF-000000000001",
                NAME,
                MODEL,
                SERIAL,
                "IS5",
                VERSION,
            ]
            .iter()
            .enumerate()
            {
                cursor = string(p, 40 + 4 * i, cursor, s);
            }
            put(p, 64, 1);
            cursor = table(p, 36, cursor, 32, &[4, 8, 12, 16, 20, 24, 28]);
            table(p, 20, cursor, 8, &[4])
        })),
        4 | 6 | 13 | 16 | 20 | 22 | 26 | 33 | 35 | 50 => {
            Some(encode(out, seq, request + 1, |p| table(p, 20, 24, 4, &[0])))
        }
        _ => None,
    }
}

pub fn pose(out: &mut [u8; 512], seq: u32, micros: u64, yaw: f32, pitch: f32) -> &[u8] {
    encode(out, seq, 8, |p| {
        put(p, 24, (micros >> 32) as u32);
        put(p, 28, micros as u32);
        put(p, 40, 600f32.to_bits());
        put(p, 44, pitch.to_radians().to_bits());
        put(p, 48, yaw.to_radians().to_bits());
        for at in [56, 60, 64, 68] {
            put(p, at, 1)
        }
        table(
            p,
            20,
            72,
            52,
            &[4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48],
        )
    })
}
