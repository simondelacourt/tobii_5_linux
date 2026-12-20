//! Versioned loopback datagram. Angles are degrees and time is Unix milliseconds.
pub const PORT: u16 = 45871;
pub const NATIVE_PORT: u16 = 45872;
pub const ACK: &[u8; 4] = b"HMOK";
pub const SIZE: usize = 36;
pub const LEGACY_SIZE: usize = 20;
pub const MAX_AGE_MS: u64 = 250;

#[derive(Debug, Copy, Clone, PartialEq, Default)]
pub struct Sample {
    pub time: u64,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Relative millimetres, right, up and away from the screen.
    pub position: [f32; 3],
}

impl Sample {
    pub fn encode(self) -> [u8; SIZE] {
        let mut bytes = [0; SIZE];
        bytes[..4].copy_from_slice(b"HM02");
        bytes[4..12].copy_from_slice(&self.time.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.yaw.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.pitch.to_le_bytes());
        bytes[20..24].copy_from_slice(&self.roll.to_le_bytes());
        for (dst, value) in bytes[24..].chunks_exact_mut(4).zip(self.position) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    pub fn decode(bytes: &[u8], now: u64) -> Option<Self> {
        let extended = bytes.len() == SIZE && &bytes[..4] == b"HM02";
        if !extended && (bytes.len() != LEGACY_SIZE || &bytes[..4] != b"HM01") {
            return None;
        }
        let mut sample = Self {
            time: u64::from_le_bytes(bytes[4..12].try_into().ok()?),
            yaw: f32::from_le_bytes(bytes[12..16].try_into().ok()?),
            pitch: f32::from_le_bytes(bytes[16..20].try_into().ok()?),
            ..Self::default()
        };
        if extended {
            sample.roll = f32::from_le_bytes(bytes[20..24].try_into().ok()?);
            for (dst, word) in sample.position.iter_mut().zip(bytes[24..].chunks_exact(4)) {
                *dst = f32::from_le_bytes(word.try_into().ok()?);
            }
        }
        (sample.roll.abs() <= 180.
            && sample.position.iter().all(|v| v.abs() <= 500.)
            && sample.fresh(now)
            && sample.yaw.abs() <= 180.
            && sample.pitch.abs() <= 90.)
            .then_some(sample)
    }

    pub fn fresh(self, now: u64) -> bool {
        now >= self.time && now - self.time <= MAX_AGE_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extended_pose_round_trip_and_bounds() {
        let s = Sample {
            time: 100,
            yaw: -8.,
            pitch: 9.,
            roll: -10.,
            position: [15., -20., 50.],
        };
        assert_eq!(Sample::decode(&s.encode(), 100), Some(s));
        for n in 0..SIZE {
            assert!(Sample::decode(&s.encode()[..n], 100).is_none());
        }
        for v in [f32::NAN, f32::INFINITY, 501.] {
            assert!(Sample::decode(&Sample { roll: v, ..s }.encode(), 100).is_none());
            assert!(
                Sample::decode(
                    &Sample {
                        position: [0., 0., v],
                        ..s
                    }
                    .encode(),
                    100
                )
                .is_none()
            );
        }
    }

    #[test]
    fn only_accept_fresh_valid_poses() {
        let s = Sample {
            time: 1000,
            yaw: -20.,
            pitch: 10.,
            ..Sample::default()
        };
        let mut raw = s.encode();
        assert_eq!(Sample::decode(&raw, 1250), Some(s));
        for time in [999, 1251, u64::MAX] {
            assert_eq!(Sample::decode(&raw, time), None);
        }
        for yaw in [181., f32::NAN, f32::INFINITY] {
            assert_eq!(Sample::decode(&Sample { yaw, ..s }.encode(), 1000), None);
        }
        assert_eq!(Sample::decode(&raw[..19], 1000), None);
        raw[3] = b'1';
        assert_eq!(Sample::decode(&raw[..LEGACY_SIZE], 1000), Some(s));
        assert_eq!(Sample::decode(&raw, 1000), None);
    }
}
