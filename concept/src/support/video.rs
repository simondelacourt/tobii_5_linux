//! Keep portal access and the entire webcam pipeline off the Tobii thread.
use super::{Device, Sample};
use ashpd::desktop::camera::Camera;
use gstreamer::{self as gst, prelude::*};
use gtk::glib;
use std::{
    os::fd::AsRawFd,
    sync::{Mutex, Weak},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn access() -> Result<Camera<'static>> {
    gst::init()?;
    glib::MainContext::new().block_on(async {
        let camera = Camera::new().await?;
        camera.request_access().await?.response()?;
        Ok(camera)
    })
}

fn enumerate(camera: &Camera<'_>) -> Result<Vec<(Device, String)>> {
    // The provider is a singleton. Don't let a rescan replace a live lookup's fd.
    static SCAN: Mutex<()> = Mutex::new(());
    let _guard = SCAN.lock().unwrap();
    let fd = glib::MainContext::new().block_on(camera.open_pipe_wire_remote())?;
    let provider = gst::DeviceProviderFactory::by_name("pipewiredeviceprovider")
        .ok_or("Missing GStreamer PipeWire plugin")?;
    if provider.find_property("fd").is_none() {
        return Err("PipeWire plugin lacks camera portal support".into());
    }
    provider.set_property("fd", fd.as_raw_fd());
    provider.start()?;
    let devices = provider
        .devices()
        .iter()
        .filter_map(|d| {
            if d.device_class() != "Video/Source" {
                return None;
            }
            let props = d.properties()?;
            let get = |key| props.get::<String>(key).ok();
            let name = get("node.nick").unwrap_or_else(|| d.display_name().to_string());
            // Node names can identify a USB port. Include the model to avoid
            // opening an unrelated device plugged into that port later.
            let device = Device {
                id: get("node.name")?,
                name,
            };
            let serial = get("object.serial")?;
            (device.valid() && serial.parse::<u64>().is_ok()).then_some((device, serial))
        })
        .collect();
    provider.stop();
    Ok(devices)
}

pub fn list() -> Result<Vec<Device>> {
    Ok(enumerate(&access()?)?.into_iter().map(|(d, _)| d).collect())
}

pub fn run(device: Device, slot: Weak<Mutex<Option<Sample>>>) -> Result<()> {
    let camera = access()?;
    if slot.strong_count() == 0 {
        return Ok(());
    }
    let mut matches = enumerate(&camera)?
        .into_iter()
        .filter(|(d, _)| d == &device);
    let (_, serial) = matches.next().ok_or("Selected webcam is offline")?;
    if matches.next().is_some() {
        return Err("Ambiguous camera identity".into());
    }
    let fd = glib::MainContext::new().block_on(camera.open_pipe_wire_remote())?;
    let source = gst::ElementFactory::make("pipewiresrc")
        .property("fd", fd.as_raw_fd())
        .property("target-object", serial)
        .build()?;
    let mut model = head_camera::Tracker::new()?;
    if slot.strong_count() == 0 {
        return Ok(());
    }
    stream(
        source,
        |at, image| {
            let angles = model.direction(&image)?;
            let Some(slot) = slot.upgrade() else {
                return Ok(());
            };
            *slot.lock().unwrap() = angles.map(|angles| Sample { at, angles });
            Ok(())
        },
        || slot.strong_count() > 0,
    )
}

fn stream(
    source: gst::Element,
    mut process: impl FnMut(Instant, head_camera::Image) -> Result<()>,
    running: impl Fn() -> bool,
) -> Result<()> {
    // Letterbox instead of distorting the geometry of a wide-angle camera.
    // Negotiate raw or MJPEG, keeping only the latest decoded image.
    let pipe = gst::parse::launch("decodebin name=input ! videoconvert ! videoscale add-borders=true ! video/x-raw,format=GRAY8,width=480,height=360,pixel-aspect-ratio=1/1 ! appsink name=frames sync=false max-buffers=1 drop=true wait-on-eos=false")?
        .downcast::<gst::Pipeline>().map_err(|_|"Invalid camera pipeline")?;
    let input = pipe.by_name("input").ok_or("Missing decoder")?;
    pipe.add(&source)?;
    source.link_filtered(&input, &"video/x-raw;image/jpeg".parse::<gst::Caps>()?)?;
    let sink = pipe
        .by_name("frames")
        .ok_or("Missing video sink")?
        .downcast::<gstreamer_app::AppSink>()
        .map_err(|_| "Invalid sink")?;
    let result = (|| -> Result<()> {
        pipe.set_state(gst::State::Playing)?;
        let mut last = Instant::now();
        while running() {
            let Some(frame) = sink.try_pull_sample(gst::ClockTime::from_mseconds(50)) else {
                if sink.is_eos() || last.elapsed() > Duration::from_secs(5) {
                    return Err("Camera stopped sending frames".into());
                }
                continue;
            };
            last = Instant::now();
            let buffer = frame.buffer().ok_or("Empty frame")?;
            let Some((now, pts)) = sink.current_running_time().zip(buffer.pts()) else {
                continue;
            };
            let age = Duration::from_nanos(now.saturating_sub(pts).nseconds());
            if age > super::MAX_AGE {
                continue;
            }
            let map = buffer.map_readable()?;
            if map.len() != 480 * 360 {
                return Err("Unexpected camera stride".into());
            }
            process(
                last - age,
                head_camera::Image {
                    width: 480,
                    height: 360,
                    stride: 480,
                    pixels: map.to_vec(),
                },
            )?;
        }
        Ok(())
    })();
    pipe.set_state(gst::State::Null)?;
    result
}

#[test]
#[ignore = "requires GStreamer video plugins"]
fn synthetic_video() {
    gst::init().unwrap();
    let source = gst::ElementFactory::make("videotestsrc")
        .property("is-live", true)
        .build()
        .unwrap();
    let count = std::cell::Cell::new(0);
    stream(
        source,
        |_, image| {
            assert_eq!(image.pixels.len(), 480 * 360);
            count.set(count.get() + 1);
            Ok(())
        },
        || count.get() < 4,
    )
    .unwrap();
    assert_eq!(count.get(), 4);
}
