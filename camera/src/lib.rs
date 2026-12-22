//! Tobii Eye Tracker 5 in-band IR. See ATTRIBUTION.md for protocol sources.
mod usb;
pub use usb::{Camera, Eyes, Image};

impl Image {
    /// Stretch the central 98% of intensities. Ignore isolated IR reflections.
    pub fn enhance(&mut self) {
        let mut bins = [0usize; 256];
        for row in self.pixels.chunks_exact(self.stride).take(self.height) {
            for &p in &row[..self.width] {
                bins[p as usize] += 1;
            }
        }
        let limit = self.width * self.height / 100;
        let mut sum = 0;
        let low = bins
            .iter()
            .position(|&n| {
                sum += n;
                sum > limit
            })
            .unwrap_or(0);
        sum = 0;
        let high = bins
            .iter()
            .rposition(|&n| {
                sum += n;
                sum > limit
            })
            .unwrap_or(255);
        if high <= low + 4 {
            return;
        }
        let lut: [u8; 256] = std::array::from_fn(|i| {
            let x = (i.clamp(low, high) - low) as f32 / (high - low) as f32;
            (x.powf(0.78) * 255.).round() as u8
        });
        for p in &mut self.pixels {
            *p = lut[*p as usize];
        }
    }
}
mod face;
pub use face::{Detector, Face};

mod mesh;
pub use mesh::{HeadPose, Spatial, Tracker, resample};
