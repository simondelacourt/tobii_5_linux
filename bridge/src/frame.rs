//! NPClient pose layout and fixed 68-byte checksum. See ATTRIBUTION.md for
//! the original LinuxTrack and OpenTrack references.
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct Frame {
    pub status: u16,
    pub number: u16,
    pub checksum: u32,
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub translation: [f32; 3],
    pub reserved: [f32; 9],
}
const _: () = assert!(size_of::<Frame>() == 68);

impl Frame {
    #[allow(dead_code)]
    pub fn new(number: u16, angles: Option<[f32; 6]>) -> Self {
        let scale = 16383.0 / 180.0;
        let [yaw, pitch, roll, x, y, z] = angles.unwrap_or_default();
        let mut frame = Self {
            number,
            status: u16::from(angles.is_none()),
            yaw: yaw * scale,
            pitch: pitch * scale,
            roll: roll * scale,
            translation: [x, y, z].map(|mm| mm.clamp(-500., 500.) * (16383. / 500.)),
            ..Self::default()
        };
        frame.checksum = frame.calculate();
        frame
    }

    pub fn calculate(self) -> u32 {
        // The layout is exactly 17 initialized words, with no padding.
        let words: [u32; 17] = unsafe {
            core::mem::transmute(Self {
                checksum: 0,
                ..self
            })
        };
        let mut hash = 68_i32;
        for word in words {
            let low = word as i16 as i32;
            let high = (word as i32) >> 16;
            hash = hash.wrapping_add(low);
            hash ^= (high << 11) ^ (hash << 16);
            hash = hash.wrapping_add(hash >> 11);
        }
        for (left, right) in [(3, 5), (4, 17), (25, 6)] {
            hash ^= hash << left;
            hash = hash.wrapping_add(hash >> right);
        }
        hash as u32
    }
}
