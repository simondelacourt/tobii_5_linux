//! Three-dimensional face orientation from MediaPipe landmarks.
//! Model and reference geometry provenance in ATTRIBUTION.md.
use crate::{Detector, Face, Image};
use ort::{session::Session, value::TensorRef};
use std::io::{self, Error};

const SIDE: usize = 192;
#[derive(Clone, Copy, Debug)]
pub struct HeadPose {
    /// Eyelid centers in pixels relative to the image center, ordered by image X.
    pub eyes: [[f64; 2]; 2],
    pub angles: [f64; 2],
    pub spatial: Option<Spatial>,
}

#[derive(Clone, Copy, Debug)]
pub struct Spatial {
    pub roll: f64,
    // Projected template origin in sensor pixels, relative to image center.
    pub origin: [f64; 2],
    pub pixels_per_mm: f64,
}

impl Spatial {
    /// Relative to a seated reference. The monocular distance scale assumes
    /// a nominal 600 mm neutral depth, not a measured camera focal length.
    pub fn relative_to(self, reference: Self) -> [f64; 4] {
        let ratio = reference.pixels_per_mm / self.pixels_per_mm;
        let delta = |i: usize| {
            self.origin[i] / self.pixels_per_mm - reference.origin[i] / reference.pixels_per_mm
        };
        let roll = self.roll - reference.roll;
        [
            roll.sin().atan2(roll.cos()).to_degrees(),
            delta(0),
            -delta(1),
            600. * (ratio - 1.),
        ]
    }
}

/// Returns 468 XYZ landmarks and the presence logit. None uses the CPU path.
type MeshRunner = Box<dyn FnMut(&[f32]) -> Option<([f32; 1404], f32)> + Send>;
pub struct Tracker {
    accelerator: Option<MeshRunner>,
    detector: Detector,
    mesh: Session,
    pixels: Vec<f32>,
    fast: bool,
    region: FaceRegion,
}

impl Tracker {
    pub fn new() -> io::Result<Self> {
        let detector = Detector::new()?;
        let mesh = Session::builder()
            .map_err(Error::other)?
            .with_intra_threads(2)
            .map_err(|e| Error::other(e.to_string()))?
            .commit_from_memory(include_bytes!("../models/face_landmark.onnx"))
            .map_err(Error::other)?;
        Ok(Self {
            accelerator: None,
            fast: false,
            pixels: Vec::new(),
            detector,
            mesh,
            region: FaceRegion::default(),
        })
    }

    pub fn set_accelerator(
        &mut self,
        run: impl FnMut(&[f32]) -> Option<([f32; 1404], f32)> + Send + 'static,
    ) {
        self.accelerator = Some(Box::new(run));
    }

    /// Camera-relative yaw and pitch in radians. A failed fit is a missed frame.
    pub fn direction(&mut self, frame: &Image) -> io::Result<Option<[f64; 2]>> {
        Ok(self.pose(frame)?.map(|pose| pose.angles))
    }

    pub fn pose(&mut self, frame: &Image) -> io::Result<Option<HeadPose>> {
        Ok(self.pose_with_crop(frame)?.map(|(pose, _)| pose))
    }

    /// The actual accepted crop, including any fallback, for matched comparisons.
    pub fn pose_with_crop(&mut self, frame: &Image) -> io::Result<Option<(HeadPose, [f32; 3])>> {
        self.pose_with_crop_hook(frame, |_| {})
    }

    /// Reuse a recently verified crop on stable frames. Landmark detection
    /// and confidence checks still run on every frame.
    pub fn set_fast_tracking(&mut self, enabled: bool) {
        self.fast = enabled;
        self.region.anchor = None;
    }

    /// Start a second estimator before the first mesh fit. If recovery changes
    /// the crop, the caller must discard that speculative estimator result.
    pub fn pose_with_crop_hook(
        &mut self,
        frame: &Image,
        before_fit: impl FnMut([f32; 3]),
    ) -> io::Result<Option<(HeadPose, [f32; 3])>> {
        let mut before_fit = Some(before_fit);
        let mut fit = |this: &mut Self, region| {
            if let Some(mut hook) = before_fit.take() {
                hook(region);
            }
            this.fit_region(frame, region)
        };
        let dims = [frame.width, frame.height];
        let mut tried = None;
        if let Some(mut anchor) = self.region.anchor.take()
            && !self.region.baseline
            && anchor.usable(dims)
        {
            let pose = fit(self, anchor.crop)?;
            if let Some(pose) = pose
                && anchor.stable(pose)
            {
                anchor.remaining -= 1;
                self.region.anchor = Some(anchor);
                return Ok(Some((pose, anchor.crop)));
            }
            // Detect again on this very frame. If YuNet selects the same
            // crop, reuse the fit (or its failure) rather than repeating it.
            tried = Some((anchor.crop, pose));
        }

        let detected = self
            .detector
            .detect(frame)?
            .filter(|face| face.confidence >= 0.65)
            .as_ref()
            .and_then(crop);
        let mut region = std::mem::take(&mut self.region);
        let result = region.track(detected, |r| {
            let pose = match tried {
                Some((previous, pose)) if previous == r => pose,
                _ => fit(self, r)?,
            };
            Ok(pose.map(|p| (p, r)))
        });
        self.region = region;
        let result = result?;
        if self.fast
            && !self.region.baseline
            && detected.is_some()
            && let Some((pose, accepted)) = result
            && self.region.last_good == Some(accepted)
            && let Some(spatial) = pose.spatial
        {
            self.region.anchor = Some(Anchor::new(accepted, spatial, dims));
        }
        Ok(result)
    }

    /// WHENet expects planar intensities in [0,255].
    pub fn resample_when_into(frame: &Image, region: [f32; 3], size: usize, pixels: &mut Vec<f32>) {
        resample_into::<false>(frame, region, size, pixels);
    }

    /// Diagnostic control for a stationary subject. Lock the first successful
    /// crop and repeat inference without following the detector. Use a separate tracker.
    pub fn stationary_pose(&mut self, frame: &Image) -> io::Result<Option<HeadPose>> {
        match self.region.last_good {
            Some(region) => self.fit_region(frame, region),
            None => self.pose(frame),
        }
    }

    /// Control for paired diagnostics. Use the original detector smoothing
    /// on a separate tracker so the two crop histories remain independent.
    pub fn baseline_pose(&mut self, frame: &Image) -> io::Result<Option<HeadPose>> {
        self.region.baseline = true;
        let result = self.pose(frame);
        self.region.baseline = false;
        result
    }

    /// Fit a previously selected crop for offline model evaluation.
    pub fn fit_region(&mut self, frame: &Image, region: [f32; 3]) -> io::Result<Option<HeadPose>> {
        resample_into::<true>(frame, region, SIDE, &mut self.pixels);
        if let Some(run) = &mut self.accelerator {
            if let Some((xyz, score)) = run(&self.pixels) {
                return Ok(Self::decode(frame, region, &xyz, score));
            }
            self.accelerator = None;
        }
        let input = TensorRef::from_array_view(([1, 3, SIDE, SIDE], self.pixels.as_slice()))
            .map_err(Error::other)?;
        let results = self.mesh.run(ort::inputs![input]).map_err(Error::other)?;
        let (_, score) = results[1]
            .try_extract_tensor::<f32>()
            .map_err(Error::other)?;
        let (_, xyz) = results[0]
            .try_extract_tensor::<f32>()
            .map_err(Error::other)?;
        Ok(Self::decode(frame, region, xyz, score[0]))
    }

    fn decode(frame: &Image, region: [f32; 3], xyz: &[f32], score: f32) -> Option<HeadPose> {
        // Presence is a logit. Require at least 90% confidence.
        if score >= 2.2 {
            let [x, y, side] = region;
            let offset = [
                x as f64 - frame.width as f64 / 2.,
                y as f64 - frame.height as f64 / 2.,
            ];
            estimate(xyz, offset, side as f64 / SIDE as f64)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    crop: [f32; 3],
    spatial: Spatial,
    dimensions: [usize; 2],
    verified: std::time::Instant,
    remaining: u8,
}

impl Anchor {
    fn new(crop: [f32; 3], spatial: Spatial, dimensions: [usize; 2]) -> Self {
        Self {
            crop,
            spatial,
            dimensions,
            verified: std::time::Instant::now(),
            remaining: 3,
        }
    }

    fn usable(self, dimensions: [usize; 2]) -> bool {
        self.remaining > 0
            && self.dimensions == dimensions
            && self.verified.elapsed() < std::time::Duration::from_millis(120)
    }

    fn stable(self, pose: HeadPose) -> bool {
        let Some(now) = pose.spatial else {
            return false;
        };
        let [x, y] = now.origin;
        let [u, v] = self.spatial.origin;
        // Compare with the last detector-verified frame, never with the
        // previous estimate. Small cumulative leans must trigger a new crop.
        (x - u).hypot(y - v) < 0.03 * f64::from(self.crop[2])
            && (now.pixels_per_mm / self.spatial.pixels_per_mm - 1.).abs() < 0.06
    }
}

#[derive(Default)]
struct FaceRegion {
    anchor: Option<Anchor>,
    last_good: Option<[f32; 3]>,
    misses: u8,
    baseline: bool,
}

impl FaceRegion {
    fn track<T>(
        &mut self,
        detected: Option<[f32; 3]>,
        mut fit: impl FnMut([f32; 3]) -> io::Result<Option<T>>,
    ) -> io::Result<Option<T>> {
        if let Some(raw) = detected {
            let mut region = raw;
            if let Some(old) = self.last_good {
                let shift = (raw[0] - old[0]).hypot(raw[1] - old[1]) / old[2];
                let resize = (raw[2] - old[2]).abs() / old[2];
                if shift < 0.15 && resize < 0.30 {
                    // Small detector fluctuations move the resampling grid even
                    // on a stationary face. Let real leans move the crop quickly.
                    let weight = if self.baseline {
                        0.30
                    } else {
                        // Anchor only the sampling window. Landmarks and angles
                        // are still measured afresh even for subpixel movements.
                        let t = ((shift.max(resize * 0.5) - 0.03) / 0.07).clamp(0., 1.);
                        t * t * (3. - 2. * t)
                    };
                    region = std::array::from_fn(|i| old[i] + weight * (raw[i] - old[i]));
                }
            }
            if let Some(angles) = fit(region)? {
                self.last_good = Some(region);
                self.misses = 0;
                return Ok(Some(angles));
            }
            if !self.baseline
                && region != raw
                && let Some(angles) = fit(raw)?
            {
                self.last_good = Some(raw);
                self.misses = 0;
                return Ok(Some(angles));
            }
        }

        // Recheck the last reliable region with a wider crop. A steep tilt can
        // move the face in the image or hide features used by the detector.
        // The landmark confidence check still applies to every retry.
        if let Some([x, y, side]) = self.last_good {
            if let Some(angles) = fit([x, y, side * 1.15])? {
                self.misses = 0;
                return Ok(Some(angles));
            }
            self.misses += 1;
            if self.misses >= 4 {
                self.last_good = None;
                self.misses = 0;
            }
        }
        Ok(None)
    }
}

fn crop(face: &Face) -> Option<[f32; 3]> {
    let [a, b, _, l, r] = face.points;
    let eye = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let mouth = [(l[0] + r[0]) * 0.5, (l[1] + r[1]) * 0.5];
    let width = (a[0] - b[0]).hypot(a[1] - b[1]);
    let height = (mouth[0] - eye[0]).hypot(mouth[1] - eye[1]);
    let side = (width * 3.8).max(height * 3.5);
    (width > 6. && height > 6. && side.is_finite()).then_some([
        (eye[0] + mouth[0]) * 0.5,
        (eye[1] + mouth[1]) * 0.5,
        side,
    ])
}

/// Square, planar RGB crop in [0,1] with identical channels for infrared.
pub fn resample(frame: &Image, region: [f32; 3], size: usize) -> Vec<f32> {
    let mut pixels = Vec::new();
    resample_into::<true>(frame, region, size, &mut pixels);
    pixels
}

fn resample_into<const NORMALIZE: bool>(
    frame: &Image,
    [x, y, side]: [f32; 3],
    size: usize,
    pixels: &mut Vec<f32>,
) {
    pixels.resize(size * size * 3, 0.);
    let coord = |i: usize, center: f32, limit: usize| {
        let f =
            (center + ((i as f32 + 0.5) / size as f32 - 0.5) * side).clamp(0., (limit - 1) as f32);
        (f as usize, (f as usize + 1).min(limit - 1), f.fract())
    };
    let horizontal: Vec<_> = (0..size).map(|i| coord(i, x, frame.width)).collect();
    for j in 0..size {
        let (top, bottom, v) = coord(j, y, frame.height);
        for (i, &(left, right, u)) in horizontal.iter().enumerate() {
            let row = |k| {
                let p = &frame.pixels[k * frame.stride..];
                p[left] as f32 * (1. - u) + p[right] as f32 * u
            };
            let value = row(top) * (1. - v) + row(bottom) * v;
            pixels[j * size + i] = if NORMALIZE { value / 255. } else { value };
        }
    }
    pixels.copy_within(0..size * size, size * size);
    pixels.copy_within(0..size * size, 2 * size * size);
}

// Symmetric face points excluding eyelids, lips and movable jaw.
// Reference coordinates converted to x right, y down, z away from camera.
const REFERENCE: &[(usize, [f64; 3])] = &[
    (10, [0.0, -8.261778, -4.481535]),
    (151, [0.0, -6.54539, -5.027311]),
    (9, [0.0, -4.885979, -5.385258]),
    (168, [0.0, -3.271027, -5.236015]),
    (6, [0.0, -2.473255, -5.788627]),
    (197, [0.0, -1.728369, -6.31675]),
    (4, [0.0, 0.46317, -7.58658]),
    (1, [0.0, 1.126865, -7.475604]),
    (33, [-4.445859, -2.663991, -3.173422]),
    (263, [4.445859, -2.663991, -3.173422]),
    (133, [-1.856432, -2.585245, -3.757904]),
    (362, [1.856432, -2.585245, -3.757904]),
    (127, [-7.743095, -2.364999, 2.005167]),
    (356, [7.743095, -2.364999, 2.005167]),
    (234, [-7.664182, -0.673132, 2.435867]),
    (454, [7.664182, -0.673132, 2.435867]),
    (93, [-7.542244, 1.049282, 2.431321]),
    (323, [7.542244, 1.049282, 2.431321]),
    (50, [-4.765501, 0.701554, -3.534632]),
    (280, [4.765501, 0.701554, -3.534632]),
    (116, [-6.46517, -0.937119, -1.689873]),
    (345, [6.46517, -0.937119, -1.689873]),
    (117, [-5.258659, -0.945811, -2.974312]),
    (346, [5.258659, -0.945811, -2.974312]),
    (118, [-4.432338, -0.722096, -3.522615]),
    (347, [4.432338, -0.722096, -3.522615]),
    (123, [-6.338145, 0.529279, -1.881175]),
    (352, [6.338145, 0.529279, -1.881175]),
    (147, [-6.234883, 1.94443, -1.663542]),
    (376, [6.234883, 1.94443, -1.663542]),
    (205, [-3.832928, 1.537326, -4.137731]),
    (425, [3.832928, 1.537326, -4.137731]),
    (101, [-3.327324, -0.104863, -4.11386]),
    (330, [3.327324, -0.104863, -4.11386]),
    (36, [-2.844939, 0.720868, -4.43313]),
    (266, [2.844939, 0.720868, -4.43313]),
    (209, [-1.542374, 0.136843, -5.201008]),
    (429, [1.542374, 0.136843, -5.201008]),
    (45, [-0.496396, 0.475659, -7.440358]),
    (275, [0.496396, 0.475659, -7.440358]),
    (103, [-5.133204, -7.485602, -2.660442]),
    (332, [5.133204, -7.485602, -2.660442]),
    (54, [-6.279331, -6.615427, -1.42585]),
    (284, [6.279331, -6.615427, -1.42585]),
    (67, [-3.523964, -8.005976, -3.729163]),
    (297, [3.523964, -8.005976, -3.729163]),
    (109, [-1.891399, -8.236377, -4.274997]),
    (338, [1.891399, -8.236377, -4.274997]),
    (21, [-7.08796, -5.434801, -0.09962]),
    (251, [7.08796, -5.434801, -0.09962]),
];

fn estimate(xyz: &[f32], offset: [f64; 2], sensor_scale: f64) -> Option<HeadPose> {
    if xyz.len() != 468 * 3 {
        return None;
    }
    // Least squares on the symmetric template. X is orthogonal to Y and Z.
    // Remove correlation with depth before estimating the vertical axis.
    let mut mean = [0.; 3];
    for (_, p) in REFERENCE {
        for i in 0..3 {
            mean[i] += p[i] / REFERENCE.len() as f64;
        }
    }
    let mut cov = [[0.; 3]; 3];
    let mut image_mean = [0.; 2];
    let (mut xx, mut yy) = (0., 0.);
    let (mut yz, mut zz) = (0., 0.);
    for &(k, p) in REFERENCE {
        xx += (p[0] - mean[0]).powi(2);
        yy += (p[1] - mean[1]).powi(2);
        for i in 0..2 {
            image_mean[i] += xyz[k * 3 + i] as f64 / REFERENCE.len() as f64;
        }
        yz += (p[1] - mean[1]) * (p[2] - mean[2]);
        zz += (p[2] - mean[2]).powi(2);
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += (p[i] - mean[i]) * xyz[k * 3 + j] as f64;
            }
        }
    }
    let [right, mut down, depth] = cov;
    for i in 0..3 {
        down[i] -= depth[i] * yz / zz;
    }
    let [a, b, c] = right;
    let [d, e, f] = down;
    let (x, y, z) = (b * f - c * e, c * d - a * f, a * e - b * d);
    let yaw = x.atan2(z);
    let pitch = y.atan2(x.hypot(z));
    if !(z > 0. && yaw.abs() < 1.35 && pitch.abs() < 1.35) {
        return None;
    }
    // Fit a weak-perspective similarity transform. Use the 3D basis lengths
    // rather than the apparent eye separation, which shrinks during yaw.
    let norm = |[x, y, z]: [f64; 3]| x.hypot(y).hypot(z);
    let scale = (norm(right) / xx + norm(down) / (yy - yz * yz / zz)) * 0.5;
    let normal = [x, y, z];
    let origin = std::array::from_fn(|i| {
        let shift = mean[0] * right[i] / norm(right)
            + mean[1] * down[i] / norm(down)
            + mean[2] * normal[i] / norm(normal);
        offset[i] + sensor_scale * (image_mean[i] - scale * shift - SIDE as f64 * 0.5)
    });
    // The MediaPipe reference template uses centimetres.
    let pixels_per_mm = scale * sensor_scale / 10.;
    let spatial =
        (pixels_per_mm.is_finite() && pixels_per_mm > 0.01 && origin.iter().all(|v| v.is_finite()))
            .then_some(Spatial {
                roll: b.atan2(a),
                origin,
                pixels_per_mm,
            });
    // Average inner/outer corners and upper/lower lids in the original sensor crop.
    let mut eyes = [[33, 133, 159, 145], [362, 263, 386, 374]].map(|indices: [usize; 4]| {
        std::array::from_fn(|axis| {
            let mean = indices
                .iter()
                .map(|&i| xyz[i * 3 + axis] as f64)
                .sum::<f64>()
                / 4.;
            offset[axis] + (mean - SIDE as f64 / 2.) * sensor_scale
        })
    });
    eyes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    Some(HeadPose {
        eyes,
        angles: [yaw, pitch],
        spatial,
    })
}

#[test]
fn reacquires_a_tilted_face_in_the_last_region_without_holding_stale_poses() {
    let mut tracking = FaceRegion::default();
    let region = [100., 80., 200.];
    let neutral = [0., 0.];
    let nod = [0., 0.3];
    assert_eq!(
        tracking.track(Some(region), |_| Ok(Some(neutral))).unwrap(),
        Some(neutral)
    );
    for _ in 0..8 {
        assert_eq!(
            tracking
                .track(None, |region| {
                    assert_eq!(region, [100., 80., 230.]);
                    Ok(Some(nod))
                })
                .unwrap(),
            Some(nod)
        );
    }
    for _ in 0..4 {
        assert_eq!(
            tracking.track::<[f64; 2]>(None, |_| Ok(None)).unwrap(),
            None
        );
    }
    assert_eq!(
        tracking
            .track::<[f64; 2]>(None, |_| panic!("expired region must not be used"))
            .unwrap(),
        None
    );
    assert_eq!(
        tracking.track(Some(region), |_| Ok(Some(neutral))).unwrap(),
        Some(neutral)
    );
}

#[test]
fn separates_turns_and_nods_at_different_scales() {
    for (yaw, pitch, scale) in [(0.4_f64, 0.0_f64, 3.), (0., -0.3, 7.), (-0.2, 0.25, 5.)] {
        let mut xyz = vec![0.; 468 * 3];
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        for &(k, [x, y, z]) in REFERENCE {
            let depth = z * cp - y * sp;
            let v = [x * cy + depth * sy, y * cp + z * sp, depth * cy - x * sy];
            for i in 0..3 {
                xyz[k * 3 + i] = (v[i] * scale + 90.) as f32;
            }
        }
        let pose = estimate(&xyz, [6., 6.], 1.).unwrap();
        let [h, v] = pose.angles;
        let spatial = pose.spatial.unwrap();
        assert!(spatial.origin.iter().all(|v| v.abs() < 1e-4));
        assert!((spatial.pixels_per_mm - scale / 10.).abs() < 1e-5);
        assert!((h - yaw).abs() < 1e-5 && (v - pitch).abs() < 1e-5);
    }
    assert!(estimate(&[0.; 468 * 3], [0.; 2], 1.).is_none());
}

#[test]
fn separates_roll_lean_and_distance_from_crop_changes() {
    let pose = |angle: f64, scale: f64, origin: [f64; 2], crop: [f64; 2], resize: f64| {
        let mut xyz = vec![0.; 468 * 3];
        let (s, c) = angle.sin_cos();
        for &(k, [x, y, z]) in REFERENCE {
            for (i, p) in [c * x - s * y, s * x + c * y, z].into_iter().enumerate() {
                let offset = if i < 2 { origin[i] - crop[i] } else { 0. };
                xyz[3 * k + i] = (96. + (p * scale + offset) / resize) as f32;
            }
        }
        estimate(&xyz, crop, resize).unwrap().spatial.unwrap()
    };
    let center = pose(0., 3., [0.; 2], [0.; 2], 1.);
    let moved = pose(15f64.to_radians(), 3.6, [18., -9.], [8., -13.], 1.3);
    for (got, want) in moved
        .relative_to(center)
        .into_iter()
        .zip([15., 50., 25., -100.])
    {
        assert!((got - want).abs() < 0.001, "{got} != {want}");
    }
}

#[test]
#[ignore = "requires Linux ONNX Runtime with API 24"]
fn no_pose_on_blank_input() {
    let image = Image {
        width: 280,
        height: 280,
        stride: 280,
        pixels: vec![0; 280 * 280],
    };
    let mut tracker = Tracker::new().unwrap();
    assert!(tracker.direction(&image).unwrap().is_none());
    let crop = [140., 140., 200.];
    tracker.set_fast_tracking(true);
    tracker.region.last_good = Some(crop);
    tracker.region.anchor = Some(Anchor::new(
        crop,
        Spatial {
            origin: [0., 0.],
            roll: 0.,
            pixels_per_mm: 1.,
        },
        [280; 2],
    ));
    let mut hooks = Vec::new();
    assert!(
        tracker
            .pose_with_crop_hook(&image, |r| hooks.push(r))
            .unwrap()
            .is_none()
    );
    // A failed cached fit triggers detection and a wider retry immediately.
    // The speculative worker only sees the initial crop.
    assert_eq!(hooks, [crop]);
    assert!(tracker.region.anchor.is_none());
    assert_eq!(tracker.region.misses, 1);
    for _ in 1..4 {
        assert!(tracker.direction(&image).unwrap().is_none());
    }
    assert!(tracker.region.last_good.is_none());
    assert!(
        tracker
            .fit_region(&image, [140., 140., 200.])
            .unwrap()
            .is_none()
    );
}

#[test]
fn crop_damps_noise_follows_leans_and_retries_current_detection() {
    for sign in [-1., 1.] {
        let mut crop = FaceRegion::default();
        let mut fit = |region| Ok(Some(region));
        crop.track(Some([100., 80., 200.]), &mut fit).unwrap();
        let [x, _, _] = crop
            .track(Some([100. + sign, 80., 200.]), &mut fit)
            .unwrap()
            .unwrap();
        assert_eq!(x, 100.);
        let lean = [100. + sign * 25., 80., 200.];
        assert_eq!(crop.track(Some(lean), &mut fit).unwrap(), Some(lean));
        let raw = [lean[0] + 2., 80., 200.];
        assert_eq!(
            crop.track(Some(raw), |r| Ok((r == raw).then_some(r)))
                .unwrap(),
            Some(raw)
        );
    }
}

#[test]
fn crop_reuse_is_bounded_and_follows_leans_in_both_directions() {
    let pose = |x, scale| HeadPose {
        angles: [0., 0.],
        spatial: Some(Spatial {
            origin: [x, 0.],
            pixels_per_mm: scale,
            roll: 0.,
        }),
        eyes: [[0.; 2]; 2],
    };
    let dims = [280; 2];
    let mut anchor = Anchor::new([140., 140., 200.], pose(0., 1.).spatial.unwrap(), dims);
    assert!(anchor.usable(dims));
    assert!(!anchor.usable([320, 240]));
    for sign in [-1., 1.] {
        assert!(anchor.stable(pose(sign * 3., 1.)));
        assert!(!anchor.stable(pose(sign * 7., 1.)));
        assert!(!anchor.stable(pose(0., 1. + sign * 0.07)));
    }
    assert!(!anchor.stable(HeadPose {
        spatial: None,
        ..pose(0., 1.)
    }));
    anchor.remaining = 0;
    assert!(!anchor.usable(dims));
    anchor.remaining = 1;
    anchor.verified -= std::time::Duration::from_secs(1);
    assert!(!anchor.usable(dims));
}

#[test]
fn resampling_preserves_padding_edges_channels_and_intensity() {
    let mut frame = Image {
        width: 2,
        height: 2,
        stride: 3,
        pixels: vec![0, 20, 255, 100, 120, 255],
    };
    let mut when = Vec::new();
    for shift in [0u8, 5] {
        let region = [0.5, 0.5, 3.];
        let mesh = resample(&frame, region, 3);
        Tracker::resample_when_into(&frame, region, 3, &mut when);
        let expected = [0., 10., 20., 50., 60., 70., 100., 110., 120.];
        for i in 0..27 {
            assert_eq!(when[i], expected[i % 9] + f32::from(shift));
            assert_eq!(mesh[i], when[i] / 255.);
        }
        for p in &mut frame.pixels {
            *p = p.saturating_add(5u8);
        }
    }
}
