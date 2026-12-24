//! Optional secondary view. Never replace the primary face or calibration.
mod video;
use gtk::{glib, prelude::*};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MAX_AGE: Duration = Duration::from_millis(75);
#[derive(Clone, Debug, PartialEq)]
struct Device {
    id: String,
    name: String,
}
impl Device {
    fn valid(&self) -> bool {
        [&self.id, &self.name]
            .iter()
            .all(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
    }
    fn path() -> std::path::PathBuf {
        glib::user_config_dir().join("head-tracking-concept/support-camera.ini")
    }
    fn encode(&self) -> String {
        format!("{}\t{}", self.id, self.name)
    }
    fn parse(value: &str) -> Option<Self> {
        let (id, name) = value.split_once('\t')?;
        let d = Self {
            id: id.into(),
            name: name.into(),
        };
        d.valid().then_some(d)
    }
    fn load() -> Option<Self> {
        Self::parse(&std::fs::read_to_string(Self::path()).ok()?)
    }
    fn save(value: &str) -> std::io::Result<()> {
        let path = Self::path();
        std::fs::create_dir_all(path.parent().unwrap())?;
        glib::file_set_contents(path, value.as_bytes()).map_err(std::io::Error::other)
    }
}

pub fn panel() -> (gtk::Box, gtk::Label) {
    let panel = crate::panel();
    let row = crate::row();
    let title = crate::text("Support camera", "heading");
    title.set_hexpand(true);
    row.append(&title);
    let picker = gtk::ComboBoxText::new();
    let note = crate::text(
        "Optional. Use a second view to steady small turns and nods. Both cameras run during tracking and preview.",
        "muted",
    );
    note.set_wrap(true);
    let status = crate::text("", "muted");
    status.set_wrap(true);
    status.set_visible(false);
    let scan = gtk::Button::with_label("Find cameras…");
    scan.set_tooltip_text(Some("Request camera access and refresh the list"));
    let fill = |picker: &gtk::ComboBoxText, mut devices: Vec<Device>| {
        let saved = Device::load();
        if let Some(d) = saved.as_ref().filter(|d| !devices.contains(d)) {
            devices.insert(0, d.clone());
        }
        picker.remove_all();
        picker.append(Some("off"), "Off");
        for (i, d) in devices.iter().enumerate() {
            let label = if devices.iter().filter(|other| other.name == d.name).count() > 1 {
                format!("{} ({})", d.name, i + 1)
            } else {
                d.name.clone()
            };
            picker.append(Some(&d.encode()), &label);
        }
        picker.set_active_id(Some(&saved.map_or_else(|| "off".into(), |d| d.encode())));
    };
    fill(&picker, vec![]);
    let message = note.clone();
    let handler = std::rc::Rc::new(picker.connect_changed(move |p| {
        let Some(id) = p.active_id() else {
            return;
        };
        let value = if id == "off" { "" } else { id.as_str() };
        if Device::save(value).is_err() {
            message.set_text("Could not save your camera choice.");
            let old = Device::load().map_or_else(|| "off".into(), |d| d.encode());
            if old != id {
                p.set_active_id(Some(&old));
            }
        } else {
            message.set_text(if value.is_empty() {
                "Using Tobii alone."
            } else {
                "Both cameras run during tracking and preview. Video stays on this device."
            });
        }
    }));
    row.append(&picker);
    row.append(&scan);
    panel.append(&row);
    panel.append(&note);
    panel.append(&status);
    scan.connect_clicked(move |scan| {
        scan.set_sensitive(false);
        note.set_text("Checking camera access…");
        let task = gio_task();
        let (scan, note, picker) = (scan.clone(), note.clone(), picker.clone());
        let handler = handler.clone();
        glib::MainContext::default().spawn_local(async move {
            let result = task.await;
            scan.set_sensitive(true);
            match result {
                Ok(Some(devices)) => {
                    note.set_text(if devices.is_empty() {
                        "No webcams found. Connect a camera and refresh."
                    } else {
                        "Choose a webcam to assist Tobii during tracking and preview."
                    });
                    picker.block_signal(&handler);
                    fill(&picker, devices);
                    picker.unblock_signal(&handler);
                }
                _ => note.set_text(
                    "Cannot list cameras. Check camera permission and PipeWire, then refresh.",
                ),
            }
        });
    });
    (panel, status)
}
fn gio_task() -> impl std::future::Future<Output = std::thread::Result<Option<Vec<Device>>>> {
    gtk::gio::spawn_blocking(|| {
        video::list()
            .map_err(|e| crate::debug_log::record(format_args!("camera_scan_failed error={e}")))
            .ok()
    })
}

#[derive(Clone, Copy)]
struct Sample {
    at: Instant,
    angles: [f64; 2],
}
#[derive(Default)]
pub struct Support {
    slot: Arc<Mutex<Option<Sample>>>,
    alignment: Alignment,
    corrections: std::collections::VecDeque<Sample>,
    pub status: &'static str,
}

impl Support {
    pub fn start() -> Option<Self> {
        let device = Device::load()?;
        let support = Self {
            status: "Starting support camera…",
            ..Self::default()
        };
        let slot = Arc::downgrade(&support.slot);
        if let Err(e) = std::thread::Builder::new()
            .name("headway-webcam".into())
            .spawn(move || {
                if let Err(e) = video::run(device, slot) {
                    crate::debug_log::record(format_args!("support_camera_unavailable error={e}"));
                }
            })
        {
            crate::debug_log::record(format_args!("support_camera_failed error={e}"));
        }
        Some(support)
    }
    pub fn observe(&mut self, at: Instant, raw: [f64; 2]) {
        let sample = self.slot.try_lock().ok().and_then(|v| *v);
        let correction = self.alignment.update(at, raw, sample);
        self.status = if correction.is_some() {
            "Support camera active"
        } else if Arc::weak_count(&self.slot) == 0 {
            "Camera unavailable. Using Tobii alone. Stop tracking and restart to retry."
        } else {
            "Using Tobii while waiting for both views to agree."
        };
        if let Some(angles) = correction {
            self.corrections.push_back(Sample { at, angles });
            if self.corrections.len() > 7 {
                self.corrections.pop_front();
            }
        } else {
            self.corrections.clear();
        }
    }
    pub fn apply(&self, at: Instant, raw: [f64; 2]) -> [f64; 2] {
        self.corrections
            .iter()
            .find(|s| s.at == at)
            .map_or(raw, |s| std::array::from_fn(|i| raw[i] + s.angles[i]))
    }
}

#[derive(Default)]
struct Alignment {
    last: Option<Sample>,
    offset: [f64; 2],
    count: u32,
}
impl Alignment {
    // Learn the mounting-angle difference from distinct, steady paired frames.
    // Once aligned, fade out disagreement and old frames to preserve quick glances.
    fn update(&mut self, at: Instant, raw: [f64; 2], sample: Option<Sample>) -> Option<[f64; 2]> {
        let sample = sample?;
        let age = at
            .max(sample.at)
            .duration_since(at.min(sample.at))
            .max(sample.at.elapsed());
        if age >= MAX_AGE || !sample.angles.iter().all(|v| v.is_finite()) {
            return None;
        }
        let delta: [f64; 2] = std::array::from_fn(|i| sample.angles[i] - raw[i]);
        if self.count < 8 {
            if let Some(last) = self.last {
                if sample.at <= last.at {
                    return None;
                }
                if sample.at - last.at > Duration::from_millis(150)
                    || (0..2).any(|i| {
                        (last.angles[i] - sample.angles[i]).abs() > 0.8_f64.to_radians()
                            || (delta[i] - self.offset[i]).abs() > 1.5_f64.to_radians()
                    })
                {
                    self.count = 0;
                }
            }
            self.last = Some(sample);
            self.count += 1;
            for (offset, d) in self.offset.iter_mut().zip(delta) {
                *offset += (d - *offset) / f64::from(self.count);
            }
            return None;
        }
        let diff: [f64; 2] = std::array::from_fn(|i| delta[i] - self.offset[i]);
        let error = diff[0].hypot(diff[1]).to_degrees();
        if error >= 3. {
            return None;
        }
        let weight =
            0.3 * (1. - (error / 3.).powi(2)) * (1. - age.as_secs_f64() / MAX_AGE.as_secs_f64());
        Some(diff.map(|v| v * weight))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_is_explicit_and_round_trips() {
        let d = Device {
            id: "v4l2_input.123".into(),
            name: "OBSBOT Meet 2".into(),
        };
        assert_eq!(Device::parse(&d.encode()), Some(d));
        for bad in ["", "off", "\tModel", "id\t", "id\tCam\nOther"] {
            assert!(Device::parse(bad).is_none());
        }
    }

    #[test]
    fn mounting_offset_and_repeated_frames_do_not_move_the_view() {
        let mut a = Alignment::default();
        let now = Instant::now();
        let mut sample = Sample {
            at: now,
            angles: [0.12, -0.25],
        };
        for _ in 0..15 {
            assert!(a.update(now, [0.; 2], Some(sample)).is_none());
        }
        assert_eq!(a.count, 1);
        for n in 1..8 {
            sample.at = now + Duration::from_millis(n * 16);
            assert!(a.update(sample.at, [0.; 2], Some(sample)).is_none());
        }
        assert_eq!(a.update(sample.at, [0.; 2], Some(sample)), Some([0.; 2]));
    }

    #[test]
    fn assists_both_axes_but_never_holds_back_a_glance_or_replays_stale_frames() {
        let mut camera = Support::default();
        camera.alignment.count = 8;
        let now = Instant::now();
        let raw = [0.01, -0.01];
        *camera.slot.lock().unwrap() = Some(Sample {
            at: now,
            angles: [0.; 2],
        });
        camera.observe(now, raw);
        let result = camera.apply(now, raw);
        assert!(result[0] > 0.006 && result[0] < 0.01);
        assert_eq!(result[0], -result[1]);
        for (dt, angles) in [(1, [0.25, 0.]), (2, [-0.25, 0.]), (75, raw)] {
            let at = now + Duration::from_millis(dt);
            camera.observe(at, angles);
            assert_eq!(camera.apply(at, angles), angles);
        }
        for sample in [
            None,
            Some(Sample {
                at: now,
                angles: [f64::NAN, 0.],
            }),
        ] {
            *camera.slot.lock().unwrap() = sample;
            camera.observe(now, raw);
            assert_eq!(camera.apply(now, raw), raw);
        }
    }
}
