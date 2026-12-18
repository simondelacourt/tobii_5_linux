//! Opt-in cross-process test. Never run this against a real game's prefix.
use head_motion::{
    test_sequence,
    wire::{PORT, Sample},
};
use std::{
    env, fs,
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::Command,
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[test]
#[ignore = "requires a locally built bridge and Proton"]
fn isolated_proton_receiver() {
    let steam = PathBuf::from(
        env::var_os("STEAM_ROOT").expect("set STEAM_ROOT to the native Steam directory"),
    )
    .canonicalize()
    .unwrap();
    let prefix = PathBuf::from(
        env::var_os("PROBE_DIR").expect("set PROBE_DIR to a fresh temporary directory"),
    )
    .canonicalize()
    .unwrap()
    .join("prefix");
    fs::create_dir(&prefix).expect("refusing to reuse a prefix");
    let report = prefix.join("pfx/drive_c/head-motion-test.log");
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("bridge/target/x86_64-pc-windows-msvc/release/head-motion-bridge.exe");
    assert!(
        exe.is_file() && exe.with_file_name("NPClient64.dll").is_file(),
        "build the bridge first"
    );
    let mut child = Command::new(steam.join("steamapps/common/Proton 10.0/proton"))
        .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", &steam)
        .env("STEAM_COMPAT_DATA_PATH", &prefix)
        .arg("run")
        .arg(exe)
        .spawn()
        .unwrap();
    let wait = |marker: &str| {
        let until = Instant::now() + Duration::from_secs(45);
        loop {
            let output = fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !output.contains("FAIL") && Instant::now() < until,
                "missing {marker}, report {output}"
            );
            if output.lines().any(|line| line == marker) {
                break;
            }
            sleep(Duration::from_millis(20));
        }
    };
    wait("READY");
    let send = |socket: &UdpSocket, yaw: f32, pitch: f32| {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        socket
            .send_to(
                &Sample { time, yaw, pitch }.encode(),
                (Ipv4Addr::LOCALHOST, PORT),
            )
            .unwrap();
        sleep(Duration::from_millis(16));
    };
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    for (hold, pose) in test_sequence() {
        let end = Instant::now() + hold;
        while Instant::now() < end {
            send(&socket, pose.yaw as f32, pose.pitch as f32);
        }
    }
    drop(socket);
    wait("RESTARTED");
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    for yaw in [20., -20.] {
        for _ in 0..20 {
            send(&socket, yaw, 0.);
        }
    }
    drop(socket);
    wait("PASS");
    assert!(child.wait().unwrap().success());
    let report = fs::read_to_string(report).unwrap();
    println!("{report}");
    assert_eq!(report.matches("POSE OK").count(), 9);
    assert!(report.contains("RECENTERED\nTURNED\nDROPOUT NEUTRAL"));
    UdpSocket::bind((Ipv4Addr::LOCALHOST, PORT)).expect("receiver did not release its port");
}
