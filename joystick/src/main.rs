//! Native Linux output experiment. This process never opens physical input devices.
use evdev::{
    AbsInfo, AbsoluteAxisCode, AbsoluteAxisEvent, AttributeSet, BusType, InputEvent, InputId,
    KeyCode, UinputAbsSetup, uinput::VirtualDevice,
};
use head_motion::{MAX_PITCH, MAX_YAW, Pose, test_sequence};
use std::{
    io::{self, BufRead},
    thread::sleep,
    time::Duration,
};

const LIMIT: i32 = 32767;
const NAME: &str = "Head Motion Virtual Joystick";
const X: AbsoluteAxisCode = AbsoluteAxisCode::ABS_X;
const Y: AbsoluteAxisCode = AbsoluteAxisCode::ABS_Y;

fn create() -> io::Result<VirtualDevice> {
    let range = AbsInfo::new(0, -LIMIT, LIMIT, 0, 0, 0);
    // Advertise joystick buttons for device classification. Never press them.
    let mut keys = AttributeSet::new();
    keys.insert(KeyCode::BTN_TRIGGER);
    keys.insert(KeyCode::BTN_THUMB);
    VirtualDevice::builder()?
        .name(NAME)
        .input_id(InputId::new(BusType::BUS_VIRTUAL, 0, 1, 1))
        .with_keys(&keys)?
        .with_absolute_axis(&UinputAbsSetup::new(X, range))?
        .with_absolute_axis(&UinputAbsSetup::new(Y, range))?
        .build()
}

fn axis(degrees: f64, maximum: f64) -> i32 {
    if !degrees.is_finite() {
        return 0;
    }
    ((degrees / maximum).clamp(-1., 1.) * f64::from(LIMIT)).round() as i32
}

fn frame(pose: Pose) -> [InputEvent; 2] {
    // Joystick Y increases downwards.
    [
        *AbsoluteAxisEvent::new(X, axis(pose.yaw, MAX_YAW)),
        *AbsoluteAxisEvent::new(Y, axis(-pose.pitch, MAX_PITCH)),
    ]
}

fn replay(device: &mut VirtualDevice) -> io::Result<()> {
    for (hold, pose) in test_sequence() {
        let events = frame(pose);
        device.emit(&events)?;
        println!(
            "Yaw {}°, pitch {}° -> X {}, Y {}",
            pose.yaw,
            pose.pitch,
            events[0].value(),
            events[1].value()
        );
        sleep(hold);
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let once = match args.as_slice() {
        [] => false,
        [arg] if arg == "--replay" => true,
        _ => {
            eprintln!("Usage: head-joystick [--replay]");
            std::process::exit(2);
        }
    };
    let mut device = create().map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("Cannot create {NAME} via /dev/uinput. Check device access. {e}"),
        )
    })?;
    println!("{NAME} connected.");
    if once {
        // Allow consumers to discover the new device before starting.
        sleep(Duration::from_secs(2));
        replay(&mut device)?;
    } else {
        println!("Press Enter to replay, or type q and press Enter to disconnect.");
        for line in io::stdin().lock().lines() {
            match line?.trim() {
                "q" => break,
                "" => replay(&mut device)?,
                _ => println!("Use Enter to replay or q to quit."),
            }
        }
    }
    device.emit(&frame(Pose::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signs_and_calibration_match_replay() {
        let frames: Vec<_> = test_sequence()
            .map(|(_, p)| frame(p).map(|e| e.value()))
            .collect();
        assert_eq!(
            frames,
            [
                [0, 0],
                [7710, 0],
                [0, 0],
                [-7710, 0],
                [0, 0],
                [0, -5461],
                [0, 0],
                [0, 5461],
                [0, 0]
            ]
        );
    }
    #[test]
    fn finite_range_and_neutral_on_invalid_samples() {
        assert_eq!(axis(100., MAX_YAW), LIMIT);
        assert_eq!(axis(-100., MAX_PITCH), -LIMIT);
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(axis(invalid, MAX_YAW), 0);
        }
    }
}
