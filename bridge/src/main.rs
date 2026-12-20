#![no_std]
#![no_main]
//! Test-only stand-in for a Win64 game. Its import table loads our adjacent DLL.
mod frame;
mod runtime;
use frame::Frame;

#[link(name = "NPClient64", kind = "raw-dylib")]
unsafe extern "system" {
    fn NP_StartDataTransmission() -> i32;
    fn NP_StopDataTransmission() -> i32;
    fn NP_GetSignature(out: *mut u8) -> i32;
    fn NP_QueryVersion(out: *mut u16) -> i32;
    fn NP_GetData(out: *mut Frame) -> i32;
    fn NP_ReCenter() -> i32;
}
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn Sleep(ms: u32);
    fn CreateFileA(
        path: *const u8,
        access: u32,
        sharing: u32,
        security: usize,
        disposition: u32,
        flags: u32,
        template: usize,
    ) -> isize;
    fn CloseHandle(file: isize) -> i32;
    fn WriteFile(
        file: isize,
        bytes: *const u8,
        len: u32,
        written: *mut u32,
        overlapped: *mut u8,
    ) -> i32;
    fn ExitProcess(code: u32) -> !;
}
fn log(msg: &str) {
    // SAFETY: synchronous write with a valid byte slice and byte count.
    unsafe {
        // Append-only test markers inside this test client's private prefix.
        let file = CreateFileA(c"C:/head-motion-test.log".as_ptr().cast(), 4, 1, 0, 4, 0, 0);
        if file == -1 {
            ExitProcess(12);
        }
        let mut written = 0;
        let ok = WriteFile(
            file,
            msg.as_ptr(),
            msg.len() as u32,
            &mut written,
            core::ptr::null_mut(),
        );
        CloseHandle(file);
        if ok == 0 || written != msg.len() as u32 {
            ExitProcess(13);
        }
    }
}

fn check() -> u32 {
    let mut version = 0;
    let mut frame = Frame::default();
    // SAFETY: the DLL uses the same fixed-size version and frame layouts.
    unsafe {
        let mut signature = [255u8; 400];
        if NP_GetSignature(signature.as_mut_ptr()) != 0
            // FNV-1a of both complete fields from the independent OpenTrack reference.
            || signature.iter().fold(0x811c9dc5u32, |acc, &byte| {
                (acc ^ u32::from(byte)).wrapping_mul(16777619)
            }) != 0xf5c8b2e8
        {
            return 16;
        }
        log("IDENTIFIED\n");
        if NP_QueryVersion(&mut version) != 0 || version != 0x500 || NP_StartDataTransmission() != 0
        {
            return 1;
        }
        if NP_GetData(&mut frame) != 0 || frame.status != 0 || frame.yaw != 0. || frame.pitch != 0.
        {
            return 2;
        }
        log("READY\n");
        let expected = [
            (0., 0.),
            (20., 0.),
            (0., 0.),
            (-20., 0.),
            (0., 0.),
            (0., 10.),
            (0., 0.),
            (0., -10.),
            (0., 0.),
        ];
        let mut step = 0;

        for _ in 0..4000 {
            Sleep(10);
            let status = NP_GetData(&mut frame);
            if frame.checksum != frame.calculate() || status != frame.status as i32 {
                return 3;
            }
            if status != 0 {
                return 4;
            }
            let matches = |(yaw, pitch): (f32, f32)| {
                (frame.yaw * 180. / 16383. - yaw).abs() < 0.01
                    && (frame.roll * 180. / 16383. - yaw / 2.).abs() < 0.01
                    && frame
                        .translation
                        .iter()
                        .zip([yaw, -yaw, pitch])
                        .all(|(value, mm)| (*value * 500. / 16383. - mm).abs() < 0.01)
                    && (frame.pitch * 180. / 16383. - pitch).abs() < 0.01
            };
            if step < expected.len() && matches(expected[step]) {
                step += 1;
                log("POSE OK\n");
                if step == expected.len() {
                    // Simulate Alt-Tab. The sender continues for another two
                    // seconds, so the first resumed poll has a stale backlog.
                    Sleep(2800);
                    for _ in 0..5 {
                        if NP_GetData(&mut frame) != 0
                            || frame.status != 0
                            || frame.yaw != 0.
                            || frame.pitch != 0.
                            || frame.roll != 0.
                            || frame.translation != [0.; 3]
                            || frame.checksum != frame.calculate()
                        {
                            return 5;
                        }
                    }
                    log("POLL RESUMED\n");
                    for _ in 0..500 {
                        Sleep(10);
                        if NP_GetData(&mut frame) != 0 || frame.status != 0 {
                            return 6;
                        }
                        if frame.yaw > 1000. {
                            if NP_ReCenter() != 0
                                || NP_GetData(&mut frame) != 0
                                || frame.yaw != 0.
                                || frame.roll != 0.
                                || frame.translation != [0.; 3]
                            {
                                return 7;
                            }
                            log("RECENTERED\n");
                            let mut turned = false;
                            for _ in 0..500 {
                                Sleep(10);
                                if NP_GetData(&mut frame) != 0 || frame.status != 0 {
                                    return 8;
                                }
                                if !turned && frame.yaw < -1000. {
                                    log("TURNED\n");
                                    turned = true;
                                } else if turned && frame.yaw == 0. && frame.pitch == 0. {
                                    log("DROPOUT NEUTRAL\n");
                                    if NP_StopDataTransmission() != 0
                                        || NP_GetData(&mut frame) != 1
                                        || frame.status != 1
                                        || NP_StartDataTransmission() != 0
                                        || NP_GetData(&mut frame) != 0
                                        || frame.status != 0
                                    {
                                        return 9;
                                    }
                                    log("RESTARTED\n");
                                    return 0;
                                }
                            }
                            return 15;
                        }
                    }
                    return 14;
                }
            } else if step == 0 || !matches(expected[step - 1]) {
                return 10;
            }
        }
        11
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn probe_main() -> ! {
    let code = check();
    log(if code == 0 { "PASS\n" } else { "FAIL\n" });
    unsafe {
        NP_StopDataTransmission();
        ExitProcess(code)
    }
}
