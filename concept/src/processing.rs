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
    fn infer<const N: usize>(&mut self, pixels: &[f32]) -> io::Result<[f32; N]> {
        // Same host, native endian. Each float has four initialized bytes.
        let bytes = unsafe {
            std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), std::mem::size_of_val(pixels))
        };
        self.socket.write_all(bytes)?;
        let mut buf = [[0u8; 4]; N];
        self.socket.read_exact(buf.as_flattened_mut())?;
        let values = buf.map(f32::from_ne_bytes);
        if !values.iter().all(|v| v.is_finite()) {
            return Err(io::Error::other("Invalid network output"));
        }
        Ok(values)
    }
    fn mesh(&mut self, pixels: &[f32]) -> io::Result<([f32; 1404], f32)> {
        let output = self.infer::<1405>(pixels)?;
        Ok((output[..1404].try_into().unwrap(), output[1404]))
    }
    fn when(&mut self, pixels: &[f32]) -> io::Result<[f32; 3]> {
        self.infer(pixels)
    }
}

pub struct Model {
    tracker: Tracker,
    strategy: Strategy,
    when: Option<Runner>,
    fallback: Arc<AtomicBool>,
    when_gpu: bool,
}

fn fallback(flag: &AtomicBool, error: io::Error) {
    flag.store(true, Ordering::Relaxed);
    crate::debug_log::record(format_args!("processor_fallback target=cpu error={error}"));
}
impl Model {
    pub fn new(settings: Settings, flag: Arc<AtomicBool>) -> io::Result<Self> {
        let mut tracker = Tracker::new()?;
        let mut when_gpu = false;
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
                        match Runner::new(id, "when") {
                            Ok(net) => {
                                when = Some(net);
                                when_gpu = true;
                            }
                            Err(e) => fallback(&flag, e),
                        }
                    }
                }
                Err(e) => fallback(&flag, e),
            }
        }
        if settings.strategy == Strategy::Hybrid && when.is_none() {
            when = Some(cpu_when()?);
        }
        Ok(Self {
            tracker,
            strategy: settings.strategy,
            when,
            fallback: flag,
            when_gpu,
        })
    }
    pub fn pose(&mut self, image: &Image) -> io::Result<Option<HeadPose>> {
        let Some((mut pose, [x, y, side])) = self.tracker.pose_with_crop(image)? else {
            return Ok(None);
        };
        match self.strategy {
            Strategy::Mesh => {}
            Strategy::Dual => {
                // Two views of the same instant, no temporal averaging.
                if let Some(second) = self.tracker.fit_region(image, [x, y, side * 1.08])? {
                    for (value, b) in pose.angles.iter_mut().zip(second.angles) {
                        *value = blend(*value, b);
                    }
                }
            }
            Strategy::Hybrid => {
                let mut pixels = head_camera::resample(image, [x, y, side], 224);
                for p in &mut pixels {
                    *p *= 255.;
                }
                let result = if self.when_gpu && self.fallback.load(Ordering::Relaxed) {
                    Err(io::Error::other("Mesh switched to CPU"))
                } else {
                    self.when.as_mut().unwrap().when(&pixels)
                };
                let [_, _, pitch] = match result {
                    Ok(v) => v,
                    Err(e) if self.when_gpu => {
                        fallback(&self.fallback, e);
                        self.when_gpu = false;
                        self.when = Some(cpu_when()?);
                        self.when.as_mut().unwrap().when(&pixels)?
                    }
                    Err(e) => return Err(e),
                };
                pose.angles[1] = blend(pose.angles[1], f64::from(pitch).to_radians());
            }
        }
        Ok(Some(pose))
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
            "Choose the integrated GPU to leave the main GPU free for games."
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
