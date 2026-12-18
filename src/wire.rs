//! Versioned loopback datagram. Angles are degrees and time is Unix milliseconds.
pub const PORT: u16 = 45871;
pub const NATIVE_PORT: u16 = 45872;
pub const ACK: &[u8; 4] = b"HMOK";
pub const SIZE: usize = 20;
pub const MAX_AGE_MS: u64 = 250;

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Sample {
    pub time: u64,
    pub yaw: f32,
    pub pitch: f32,
}

impl Sample {
    pub fn encode(self) -> [u8; SIZE] {
        let mut bytes = [0; SIZE];
        bytes[..4].copy_from_slice(b"HM01");
        bytes[4..12].copy_from_slice(&self.time.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.yaw.to_le_bytes());
        bytes[16..].copy_from_slice(&self.pitch.to_le_bytes());
        bytes
    }

    pub fn decode(bytes: &[u8], now: u64) -> Option<Self> {
        if bytes.len() != SIZE || &bytes[..4] != b"HM01" {
            return None;
        }
        let sample = Self {
            time: u64::from_le_bytes(bytes[4..12].try_into().ok()?),
            yaw: f32::from_le_bytes(bytes[12..16].try_into().ok()?),
            pitch: f32::from_le_bytes(bytes[16..20].try_into().ok()?),
        };
        (sample.fresh(now) && sample.yaw.abs() <= 180. && sample.pitch.abs() <= 90.)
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
    fn only_accept_fresh_valid_poses() {
        let s = Sample {
            time: 1000,
            yaw: -20.,
            pitch: 10.,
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
        raw[3] = b'2';
        assert_eq!(Sample::decode(&raw, 1000), None);
    }
}
