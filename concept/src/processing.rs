use gtk::{glib, prelude::*};
use head_camera::{HeadPose, Image, Tracker};
use std::{
    io::{self, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    #[default]
    Mesh,
    Dual,
    Hybrid,
}

impl Strategy {
    pub fn key(self) -> &'static str {
        match self {
            Self::Mesh => "mesh",
            Self::Dual => "dual",
            Self::Hybrid => "hybrid",
        }
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    gpu: Option<String>,
    pub strategy: Strategy,
}

impl Settings {
    fn path() -> PathBuf {
        glib::user_config_dir().join("head-tracking-concept/processing.ini")
    }
    fn parse(data: &str) -> Self {
        let mut lines = data.lines();
        let strategy = match lines.next() {
            Some("dual") => Strategy::Dual,
            Some("hybrid") => Strategy::Hybrid,
            _ => Strategy::Mesh,
        };
        let gpu = lines.next().filter(|id| valid_id(id)).map(String::from);
        Self { gpu, strategy }
    }
    pub fn load() -> Self {
        let mut settings = Self::parse(&std::fs::read_to_string(Self::path()).unwrap_or_default());
        if settings.strategy == Strategy::Hybrid && !has_whenet() {
            settings.strategy = Strategy::Mesh;
        }
        settings
    }
    fn encode(&self) -> String {
        format!(
            "{}\n{}\n",
            self.strategy.key(),
            self.gpu.as_deref().unwrap_or("cpu")
        )
    }
    fn save(&self) -> io::Result<()> {
        let path = Self::path();
        std::fs::create_dir_all(path.parent().unwrap())?;
        glib::file_set_contents(path, self.encode().as_bytes()).map_err(io::Error::other)
    }
}
fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()) && id.bytes().any(|c| c != b'0')
}

fn directory() -> PathBuf {
    std::env::var_os("HEADWAY_NCNN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/app/lib/headway"))
}
fn has_whenet() -> bool {
    ["when.ncnn.param", "when.ncnn.bin"]
        .iter()
        .all(|f| directory().join(f).is_file())
}
fn helper() -> Command {
    let dir = directory();
    let mut cmd = Command::new(dir.join("headway-ncnn"));
    cmd.current_dir(dir);
    cmd
}

struct Runner {
    child: Child,
    socket: UnixStream,
}
impl Drop for Runner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Runner {
    fn new(id: &str, model: &str) -> io::Result<Self> {
        let (socket, other) = UnixStream::pair()?;
        socket.set_read_timeout(Some(Duration::from_secs(8)))?;
        socket.set_write_timeout(Some(Duration::from_secs(8)))?;
        let child = helper()
            .args([id, model])
            .stdin(Stdio::from(OwnedFd::from(other)))
            .spawn()?;
        let mut runner = Self { child, socket };
        // Compile shaders and verify the protocol before opening the camera.
        if model == "mesh" {
            runner.mesh(&vec![0.; 192 * 192 * 3])?;
        } else {
            runner.when(&vec![0.; 224 * 224 * 3])?;
        }
        runner
            .socket
            .set_read_timeout(Some(Duration::from_millis(500)))?;
        runner
            .socket
            .set_write_timeout(Some(Duration::from_millis(500)))?;
        Ok(runner)
    }
    fn send(&mut self, pixels: &[f32]) -> io::Result<()> {
        // Same host, native endian. Each float has four initialized bytes.
        let bytes = unsafe {
            std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), std::mem::size_of_val(pixels))
        };
        self.socket.write_all(bytes)
    }
    fn receive<const N: usize>(&mut self) -> io::Result<[f32; N]> {
        let mut buf = [[0u8; 4]; N];
        self.socket.read_exact(buf.as_flattened_mut())?;
        let values = buf.map(f32::from_ne_bytes);
        if !values.iter().all(|v| v.is_finite()) {
            return Err(io::Error::other("Invalid network output"));
        }
        Ok(values)
    }
    fn mesh(&mut self, pixels: &[f32]) -> io::Result<([f32; 1404], f32)> {
        self.send(pixels)?;
        let output = self.receive::<1405>()?;
        Ok((output[..1404].try_into().unwrap(), output[1404]))
    }
    fn when(&mut self, pixels: &[f32]) -> io::Result<[f32; 3]> {
        self.send(pixels)?;
        self.receive()
    }
}

type Crop = [f32; 3];

/// A single outstanding request on a persistent worker. The socket already
/// gives us parallel execution without copying the IR image between threads.
struct Pitch {
    runner: Runner,
    gpu: bool,
    pixels: Vec<f32>,
}

impl Pitch {
    fn submit(&mut self, image: &Image, crop: Crop) -> io::Result<()> {
        Tracker::resample_when_into(image, crop, 224, &mut self.pixels);
        self.runner.send(&self.pixels)
    }
    fn receive(&mut self) -> io::Result<f64> {
        let [_, _, pitch] = self.runner.receive::<3>()?;
        Ok(f64::from(pitch).to_radians())
    }
    fn predict(&mut self, image: &Image, crop: Crop) -> io::Result<f64> {
        self.submit(image, crop)?;
        self.receive()
    }
}

fn pitch_for_crop(
    completed: Option<(Crop, f64)>,
    accepted: Crop,
    retry: impl FnOnce(Crop) -> io::Result<f64>,
) -> io::Result<f64> {
    if let Some((submitted, pitch)) = completed
        && submitted == accepted
    {
        return Ok(pitch);
    }
    retry(accepted)
}

pub struct Model {
    tracker: Tracker,
    strategy: Strategy,
    when: Option<Pitch>,
    fallback: Arc<AtomicBool>,
    parallel: bool,
}

fn fallback(flag: &AtomicBool, error: io::Error) {
    flag.store(true, Ordering::Relaxed);
    crate::debug_log::record(format_args!("processor_fallback target=cpu error={error}"));
}

fn mesh_only(flag: &AtomicBool, error: io::Error) {
    flag.store(true, Ordering::Relaxed);
    crate::debug_log::record(format_args!("processor_fallback target=mesh error={error}"));
}

impl Model {
    pub fn new(settings: Settings, flag: Arc<AtomicBool>) -> io::Result<Self> {
        Self::build(settings, flag, true)
    }

    #[cfg(test)]
    pub(crate) fn baseline(settings: Settings, flag: Arc<AtomicBool>) -> io::Result<Self> {
        Self::build(settings, flag, false)
    }

    fn build(settings: Settings, flag: Arc<AtomicBool>, parallel: bool) -> io::Result<Self> {
        let mut tracker = Tracker::new()?;
        tracker.set_fast_tracking(parallel);
        let mut when = None;
        if let Some(id) = &settings.gpu {
            match Runner::new(id, "mesh") {
                Ok(mut mesh) => {
                    let failed = flag.clone();
                    tracker.set_accelerator(move |pixels| {
                        if failed.load(Ordering::Relaxed) {
                            return None;
                        }
                        mesh.mesh(pixels).map_err(|e| fallback(&failed, e)).ok()
                    });
                    if settings.strategy == Strategy::Hybrid {
                        let split = parallel
                            && adapters().iter().any(|(uuid, name)| {
                                uuid == id && name.starts_with("Integrated · ")
                            });
                        if !split {
                            match Runner::new(id, "when") {
                                Ok(net) => when = Some(net),
                                Err(e) => fallback(&flag, e),
                            }
                        }
                    }
                }
                Err(e) => fallback(&flag, e),
            }
        }
        let gpu = when.is_some();
        if settings.strategy == Strategy::Hybrid && when.is_none() {
            when = cpu_when().map_err(|e| mesh_only(&flag, e)).ok();
        }
        Ok(Self {
            tracker,
            strategy: settings.strategy,
            when: when.map(|runner| Pitch {
                runner,
                gpu,
                pixels: Vec::new(),
            }),
            fallback: flag,
            parallel,
        })
    }

    pub fn pose(&mut self, image: &Image) -> io::Result<Option<HeadPose>> {
        let mut pending = None;
        let result = self.tracker.pose_with_crop_hook(image, |crop| {
            if self.parallel
                && let Some(net) = &mut self.when
            {
                pending = Some(net.submit(image, crop).map(|()| crop));
            }
        });
        let mut pitch = None;
        if let Some(net) = &mut self.when {
            // Drain even on a rejected fit or a mesh error. Otherwise the next
            // frame could receive this frame's pitch. Never queue a second image.
            let completed = pending.map(|sent| Ok((sent?, net.receive()?))).transpose();
            let accepted = match &result {
                Ok(Some((_, crop))) => Some(*crop),
                _ => None,
            };
            let prediction = completed.and_then(|done| {
                if net.gpu && self.fallback.load(Ordering::Relaxed) {
                    return Err(io::Error::other("Mesh switched to CPU"));
                }
                accepted
                    .map(|crop| pitch_for_crop(done, crop, |c| net.predict(image, c)))
                    .transpose()
            });
            pitch = match prediction {
                Ok(value) => value,
                Err(e) => self.recover_pitch(image, accepted, e),
            };
        }
        let Some((mut pose, [x, y, side])) = result? else {
            return Ok(None);
        };
        if let Some(pitch) = pitch {
            pose.angles[1] = blend(pose.angles[1], pitch);
        } else if self.strategy == Strategy::Dual {
            // Two views of the same instant, no temporal averaging.
            if let Some(second) = self.tracker.fit_region(image, [x, y, side * 1.08])? {
                for (value, b) in pose.angles.iter_mut().zip(second.angles) {
                    *value = blend(*value, b);
                }
            }
        }
        Ok(Some(pose))
    }

    // Always drop the failed helper and its possibly partial response.
    // Retry once on CPU, then continue with the validated mesh alone.
    fn recover_pitch(
        &mut self,
        image: &Image,
        accepted: Option<Crop>,
        error: io::Error,
    ) -> Option<f64> {
        if !self.when.take()?.gpu {
            mesh_only(&self.fallback, error);
            return None;
        }
        fallback(&self.fallback, error);
        let mut cpu = Pitch {
            runner: cpu_when().map_err(|e| mesh_only(&self.fallback, e)).ok()?,
            gpu: false,
            pixels: Vec::new(),
        };
        let pitch = accepted
            .map(|crop| cpu.predict(image, crop))
            .transpose()
            .map_err(|e| mesh_only(&self.fallback, e))
            .ok()?;
        self.when = Some(cpu);
        pitch
    }
}
fn cpu_when() -> io::Result<Runner> {
    Runner::new("cpu", "when")
        .map_err(|_| io::Error::other("WHENet unavailable. Choose Face mesh in Settings."))
}
fn blend(a: f64, b: f64) -> f64 {
    a + (b - a).clamp(-0.35, 0.35) * 0.5
}

fn adapters() -> Vec<(String, String)> {
    let Ok(result) = helper().args(["list", "mesh"]).output() else {
        return vec![];
    };
    String::from_utf8_lossy(&result.stdout)
        .lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            valid_id(id).then(|| (id.to_string(), name.to_string()))
        })
        .collect()
}

// Keep the choice visible even while the running tracker locks it.
pub fn panel(changed: std::rc::Rc<std::cell::Cell<bool>>) -> (gtk::Box, gtk::Label) {
    let current = Settings::load();
    let panels = crate::row();
    let processor = crate::panel();
    let strategy = crate::panel();
    panels.set_homogeneous(true);
    panels.append(&processor);
    panels.append(&strategy);
    let note = crate::text("Stop the tracker to change processor or strategy.", "muted");
    note.set_wrap(true);
    note.set_visible(false);
    let status = crate::text("Checking for GPUs…", "muted");
    status.set_wrap(true);
    let changes = std::rc::Rc::new(std::cell::RefCell::new(current.clone()));
    let bind = move |b: &gtk::CheckButton, gpu: Option<String>, kind: Option<Strategy>| {
        let changes = changes.clone();
        let changed = changed.clone();
        let msg = crate::text(
            "Could not save this choice. Check your configuration folder.",
            "error",
        );
        msg.set_wrap(true);
        msg.set_visible(false);
        b.connect_toggled({
            let msg = msg.clone();
            move |b| {
                if !b.is_active() {
                    msg.set_visible(false);
                    return;
                }
                let mut next = changes.borrow_mut();
                if let Some(kind) = kind {
                    next.strategy = kind;
                } else {
                    next.gpu = gpu.clone();
                }
                let saved = next.save().is_ok();
                msg.set_visible(!saved);
                if saved {
                    changed.set(true);
                }
            }
        });
        msg
    };
    processor.append(&crate::text("Processor", "heading"));
    let cpu = gtk::CheckButton::with_label("CPU");
    cpu.set_active(current.gpu.is_none());
    processor.append(&cpu);
    processor.append(&bind(&cpu, None, None));
    let devices = gtk::Box::new(gtk::Orientation::Vertical, 10);
    processor.append(&devices);
    processor.append(&status);
    strategy.append(&crate::text("Tracking strategy", "heading"));
    let mut group = None;
    for (kind, name, help) in [
        (
            Strategy::Mesh,
            "Face mesh",
            "Recommended for everyday tracking.",
        ),
        (
            Strategy::Dual,
            "Dual crop",
            "Checks each frame twice. Uses more processing time.",
        ),
        (
            Strategy::Hybrid,
            "Face mesh + WHENet",
            "Combines two estimates for up and down movement.",
        ),
    ] {
        if kind == Strategy::Hybrid && !has_whenet() {
            continue;
        }
        let b = gtk::CheckButton::with_label(name);
        if let Some(first) = &group {
            b.set_group(Some(first))
        } else {
            group = Some(b.clone())
        }
        b.set_active(kind == current.strategy);
        strategy.append(&b);
        strategy.append(&bind(&b, None, Some(kind)));
        let h = crate::text(help, "muted");
        h.set_margin_start(24);
        h.set_wrap(true);
        strategy.append(&h);
    }
    let choice = current;
    glib::MainContext::default().spawn_local(async move {
        let found = gtk::gio::spawn_blocking(adapters).await.unwrap_or_default();
        let mut matched = choice.gpu.is_none();
        for (id, name) in &found {
            let b = gtk::CheckButton::new();
            b.set_group(Some(&cpu));
            let (kind, model) = name.split_once(" · ").unwrap_or(("Vulkan", name));
            let label = crate::text(&format!("{kind} GPU"), "strong");
            b.set_property("child", &label);
            b.set_tooltip_text(Some(name));
            if !cpu.is_active() && choice.gpu.as_ref() == Some(id) {
                b.set_active(true);
                matched = true;
            }
            devices.append(&b);
            devices.append(&bind(&b, Some(id.clone()), None));
            let details = crate::text(model.split(" (RADV").next().unwrap_or(model), "muted");
            details.set_margin_start(24);
            details.set_wrap(true);
            details.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            devices.append(&details);
        }
        status.set_text(if !matched && !cpu.is_active() {
            "Saved GPU unavailable. Tracking will use the CPU."
        } else if found.is_empty() {
            "No supported Vulkan GPU found."
        } else {
            "The integrated GPU leaves the main GPU free for games. With this choice, WHENet runs on the CPU."
        });
        status.set_visible(
            !matched || found.is_empty() || found.iter().any(|(_, n)| n.starts_with("Integrated")),
        );
    });
    (panels, note)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pitch_is_only_reused_for_an_exact_crop_match() {
        let a = [120., 132., 80.];
        let b = [120., 132., 92.];
        let done = Some((a, 0.2));
        assert_eq!(
            pitch_for_crop(done, a, |_| panic!("duplicate inference")).unwrap(),
            0.2
        );
        for pending in [None, done] {
            assert_eq!(
                pitch_for_crop(pending, b, |crop| {
                    assert_eq!(crop, b);
                    Ok(-0.2)
                })
                .unwrap(),
                -0.2
            );
        }
        assert!(pitch_for_crop(done, b, |_| Err(io::Error::other("unavailable"))).is_err());
    }

    #[test]
    fn processing_preferences_round_trip() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("other\nlist"), Settings::default());
        for strategy in [Strategy::Mesh, Strategy::Dual, Strategy::Hybrid] {
            for gpu in [None, Some("ab".repeat(16))] {
                let s = Settings { strategy, gpu };
                assert_eq!(Settings::parse(&s.encode()), s);
            }
        }
        assert_eq!(blend(0.1, 0.2), -blend(-0.1, -0.2));
    }

    #[test]
    #[ignore = "requires installed ncnn and WHENet models, no camera"]
    fn parallel_workers_match_serial_results() {
        let image = Image {
            width: 280,
            height: 280,
            stride: 280,
            pixels: (0..280 * 280).map(|i| (i / 273) as u8).collect(),
        };
        for (id, name) in adapters() {
            let settings = Settings {
                gpu: Some(id),
                strategy: Strategy::Hybrid,
            };
            let flag = Arc::new(AtomicBool::new(false));
            let mut model = Model::new(settings.clone(), flag.clone()).unwrap();
            let mut serial = Model::baseline(settings, flag.clone()).unwrap();
            let net = model.when.as_mut().unwrap();
            assert_eq!(net.gpu, !name.starts_with("Integrated · "));
            let baseline = serial.when.as_mut().unwrap();
            assert!(baseline.gpu);
            for x in [110., 130., 150.] {
                let crop = [x, 140., 180.];
                let expected = baseline.predict(&image, crop).unwrap();
                net.submit(&image, crop).unwrap();
                let _ = model.tracker.fit_region(&image, crop).unwrap();
                let actual = net.receive().unwrap();
                assert!((actual - expected).abs() < 0.01_f64.to_radians());
            }
            assert!(!flag.load(Ordering::Relaxed));
        }
    }

    #[test]
    #[ignore = "requires the ncnn worker and Vulkan hardware, no camera"]
    fn check_processors() {
        let devices = adapters();
        assert!(!devices.is_empty());
        for (id, name) in devices {
            eprintln!("{name}");
            let mesh = vec![0.5; 192 * 192 * 3];
            let mut runner = Runner::new(&id, "mesh").unwrap();
            let (landmarks, score) = runner.mesh(&mesh).unwrap();
            assert!(landmarks.iter().any(|v| v.abs() > 1.));
            assert!(score < 2.2);
            if directory().join("when.ncnn.bin").exists() {
                let pixels = vec![128.; 224 * 224 * 3];
                let cpu = cpu_when().unwrap().when(&pixels).unwrap();
                let gpu = Runner::new(&id, "when").unwrap().when(&pixels).unwrap();
                assert!(cpu.iter().zip(gpu).all(|(a, b)| (a - b).abs() < 0.01));
            }
        }
        let flag = Arc::new(AtomicBool::new(false));
        let _model = Model::new(
            Settings {
                gpu: Some("ff".repeat(16)),
                strategy: Strategy::Mesh,
            },
            flag.clone(),
        )
        .unwrap();
        assert!(flag.load(Ordering::Relaxed));
    }
}
