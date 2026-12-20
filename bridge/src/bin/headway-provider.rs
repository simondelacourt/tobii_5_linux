//! Opt-in Wine provider. Adapted from njmill/tobii-linux, Apache-2.0.
//! See ATTRIBUTION.md. No capture, installation or registry writes.
#![no_std]
#![no_main]
#[path = "../receiver.rs"]
mod receiver;
#[path = "../runtime.rs"]
mod runtime;
#[path = "../sesp.rs"]
mod sesp;
#[allow(dead_code)]
#[path = "../../../src/wire.rs"]
mod shared_wire;
mod wire {
    pub use super::shared_wire::{ACK, SIZE, Sample};
    pub const PORT: u16 = super::shared_wire::NATIVE_PORT;
}

use core::{
    ffi::CStr,
    ptr::null_mut,
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
};
type Handle = usize;
const INVALID: Handle = usize::MAX;
const DEFAULT: &CStr = c"\\\\.\\pipe\\ETDefaultPIPE";
const SERVICE: &CStr = c"\\\\.\\pipe\\streamengineservices";
const MARKER: &CStr = c"\\\\.\\pipe\\TOBII-127.0.0.1";
const DEVICE: &CStr = c"\\\\.\\pipe\\TOBIIPRP-IS5FF-000000000001";

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateNamedPipeA(
        name: *const u8,
        mode: u32,
        flags: u32,
        count: u32,
        out: u32,
        input: u32,
        timeout: u32,
        sec: usize,
    ) -> Handle;
    fn ConnectNamedPipe(pipe: Handle, overlap: usize) -> i32;
    fn GetStdHandle(which: u32) -> Handle;
    fn GetLastError() -> u32;
    fn CreateFileA(
        name: *const u8,
        access: u32,
        share: u32,
        sec: usize,
        open: u32,
        flags: u32,
        template: usize,
    ) -> Handle;
    fn ReadFile(file: Handle, p: *mut u8, len: u32, n: *mut u32, o: usize) -> i32;
    fn WriteFile(file: Handle, p: *const u8, len: u32, n: *mut u32, o: usize) -> i32;
    fn FlushFileBuffers(file: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn CreateThread(
        attr: usize,
        stack: usize,
        start: extern "system" fn(usize) -> u32,
        arg: usize,
        flags: u32,
        id: *mut u32,
    ) -> Handle;
    fn PeekNamedPipe(
        pipe: Handle,
        buffer: usize,
        len: u32,
        read: usize,
        available: *mut u32,
        remaining: usize,
    ) -> i32;
    fn GetTickCount64() -> u64;
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
    fn GetEnvironmentVariableA(name: *const u8, buf: *mut u8, size: u32) -> u32;
}
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetSystemMetrics(index: i32) -> i32;
}

// Own synchronous Win32 handles. Pointers stay valid for each blocking call.
struct Pipe(Handle);
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Pipe {
    fn create(name: &CStr, mode: u32) -> Option<Self> {
        // Message mode, reject remote clients.
        let h =
            unsafe { CreateNamedPipeA(name.as_ptr().cast(), mode, 0xe, 16, 65536, 65536, 1000, 0) };
        (h != INVALID).then(|| Self(h))
    }
    fn connect(&self) -> bool {
        unsafe { ConnectNamedPipe(self.0, 0) != 0 || GetLastError() == 535 }
    }
    fn open(name: &CStr, access: u32) -> Option<Self> {
        // OPEN_EXISTING with anonymous security context.
        let h = unsafe { CreateFileA(name.as_ptr().cast(), access, 0, 0, 3, 0x100000, 0) };
        (h != INVALID).then(|| Self(h))
    }
    fn write(&self, data: &[u8]) -> bool {
        let mut n = 0;
        unsafe {
            WriteFile(self.0, data.as_ptr(), data.len() as u32, &mut n, 0) != 0
                && n as usize == data.len()
        }
    }
    fn pending_bytes(&self) -> Option<u32> {
        let mut available = 0;
        (unsafe { PeekNamedPipe(self.0, 0, 0, 0, &mut available, 0) } != 0).then_some(available)
    }

    fn read<'a>(&self, data: &'a mut [u8]) -> Option<&'a [u8]> {
        let mut n = 0;
        if unsafe { ReadFile(self.0, data.as_mut_ptr(), data.len() as u32, &mut n, 0) } == 0
            || n == 0
        {
            return None;
        }
        Some(&data[..n as usize])
    }
}
fn spawn(f: extern "system" fn(usize) -> u32, arg: usize) -> bool {
    let thread = unsafe { CreateThread(0, 0, f, arg, 0, null_mut()) };
    if thread == 0 {
        return false;
    }
    unsafe {
        CloseHandle(thread);
    }
    true
}

// Fixed diagnostic labels only, never raw requests or camera data.
fn event(label: &[u8]) {
    let mut n = 0;
    unsafe {
        WriteFile(
            GetStdHandle(-11i32 as u32),
            label.as_ptr(),
            label.len() as u32,
            &mut n,
            0,
        );
    }
}

static READY: AtomicU32 = AtomicU32::new(0);
extern "system" fn listen(index: usize) -> u32 {
    let name = [DEFAULT, MARKER, DEVICE, SERVICE][index];
    loop {
        let Some(pipe) = Pipe::create(name, if index == 0 { 3 } else { 1 }) else {
            if READY.load(Ordering::Acquire) & (1 << index) == 0 {
                return 1;
            }
            unsafe { Sleep(100) };
            continue;
        };
        READY.fetch_or(1 << index, Ordering::Release);
        if !pipe.connect() {
            continue;
        }
        event(match index {
            0 => b"default pipe\n",
            1 => b"loopback marker\n",
            2 => b"device marker\n",
            _ => b"service pipe\n",
        });
        if index == 0 {
            if pipe.read(&mut [0; 64]).is_some() && pipe.write(&sesp::discovery()) {
                unsafe {
                    FlushFileBuffers(pipe.0);
                }
            }
        } else if index == 3 && spawn(session, pipe.0) {
            core::mem::forget(pipe); // ownership moved to session
        }
    }
}

fn callback(reg: &[u8]) -> Option<(u32, Pipe)> {
    let channel = u32::from_le_bytes(reg.get(..4)?.try_into().ok()?);
    if !(0x2711..=0x2714).contains(&channel) {
        return None;
    }
    let name = CStr::from_bytes_until_nul(&reg[4..]).ok()?.to_bytes();
    if !name.starts_with(b"client_streamengineservices_")
        || name.len() > 240
        || !name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return None;
    }
    let mut path = [0u8; 256];
    let base = b"\\\\.\\pipe\\";
    path[..base.len()].copy_from_slice(base);
    path[base.len()..base.len() + name.len()].copy_from_slice(name);
    let client = Pipe::open(CStr::from_bytes_until_nul(&path).ok()?, 0x40000000)?;
    Some((channel, client))
}

const COMMAND_CHANNEL: u32 = 0x2711;
const POSE_CHANNEL: u32 = 0x2712;
static NEXT_CALLBACK_ID: AtomicU32 = AtomicU32::new(0x10);
const INITIALIZED: u64 = 1 << 32;
const STREAMING: u64 = 1 << 33;
static POSE_CALLBACKS: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];

struct PoseRegistration(&'static AtomicU64);
impl PoseRegistration {
    fn open(id: u32) -> Option<Self> {
        POSE_CALLBACKS
            .iter()
            .find(|slot| {
                slot.compare_exchange(0, u64::from(id), Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
            })
            .map(Self)
    }
}
fn set_pose_state(id: u32, state: u64) {
    for slot in &POSE_CALLBACKS {
        if slot
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                (current as u32 == id).then_some(u64::from(id) | state)
            })
            .is_ok()
        {
            break;
        }
    }
}

impl Drop for PoseRegistration {
    fn drop(&mut self) {
        self.0.store(0, Ordering::Release);
    }
}

// A client can open a replacement pose channel before closing the old one.
// Keep one socket owner and publish coherent poses to all callback threads.
static CLIENTS: AtomicU32 = AtomicU32::new(0);
// Single writer. An odd revision means a write is in progress.
static REVISION: AtomicU32 = AtomicU32::new(0);
static AXES: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
fn snapshot() -> [f32; 6] {
    loop {
        let before = REVISION.load(Ordering::SeqCst);
        let axes = AXES
            .each_ref()
            .map(|axis| f32::from_bits(axis.load(Ordering::SeqCst)));
        if before & 1 == 0 && before == REVISION.load(Ordering::SeqCst) {
            return axes;
        }
        core::hint::spin_loop();
    }
}
extern "system" fn receive(_: usize) -> u32 {
    let mut input = None;
    loop {
        let pose = if CLIENTS.load(Ordering::Acquire) > 0 {
            if input.is_none() {
                input = receiver::Receiver::open();
            }
            input.as_mut().and_then(receiver::Receiver::poll)
        } else {
            input = None;
            None
        };
        let p = pose.unwrap_or_default();
        let [x, y, z] = p.position;
        REVISION.fetch_add(1, Ordering::SeqCst);
        for (axis, value) in AXES.iter().zip([p.yaw, p.pitch, p.roll, x, y, z]) {
            axis.store(value.to_bits(), Ordering::SeqCst);
        }
        REVISION.fetch_add(1, Ordering::SeqCst);
        unsafe { Sleep(if input.is_some() { 4 } else { 25 }) }
    }
}
extern "system" fn session(handle: usize) -> u32 {
    let service = Pipe(handle);
    let mut buf = [0; 3072];
    let Some(registration) = service.read(&mut buf) else {
        event(b"service registration read failed\n");
        return 1;
    };
    let Some((channel, client)) = callback(registration) else {
        event(b"service callback rejected or unavailable\n");
        return 1;
    };
    let Ok(id) =
        NEXT_CALLBACK_ID.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
    else {
        return 2;
    };
    let pose_registration = if channel == POSE_CHANNEL {
        let Some(registration) = PoseRegistration::open(id) else {
            return 2;
        };
        Some(registration)
    } else {
        None
    };
    // Publish the pose ID before acknowledging it. Initialize can arrive immediately.
    if !client.write(&id.to_le_bytes()) {
        event(b"service callback acknowledgement failed\n");
        return 2;
    }
    if channel == COMMAND_CHANNEL {
        event(b"command channel\n");
    } else if channel != POSE_CHANNEL {
        event(b"other service channel\n");
    }
    if let Some(registration) = pose_registration {
        event(b"pose channel\n");
        // Stock TGI sends Initialize after both registration acknowledgements.
        // An early pose event can interrupt that exchange.
        let deadline = unsafe { GetTickCount64() } + 5_000;
        while registration.0.load(Ordering::Acquire) & INITIALIZED == 0 {
            if unsafe { GetTickCount64() } >= deadline {
                event(b"pose channel expired before initialize\n");
                return 3;
            }
            unsafe { Sleep(4) };
        }
        CLIENTS.fetch_add(1, Ordering::AcqRel);
        let mut seq = 1u32;
        let mut reported_motion = false;
        loop {
            if registration.0.load(Ordering::Acquire) & STREAMING == 0 {
                reported_motion = false;
                if service.pending_bytes().is_none() {
                    break;
                }
                unsafe { Sleep(16) };
                continue;
            }
            let axes = snapshot();
            let mut out = [0; 512];
            let frame = sesp::pose(&mut out, seq, unsafe { GetTickCount64() } * 1000, axes);
            if !client.write(frame) {
                break;
            }
            if !reported_motion && axes != [0.; 6] {
                event(b"moving pose written to callback\n");
                reported_motion = true;
            }
            seq = seq.wrapping_add(1);
            unsafe { Sleep(16) }
        }
        CLIENTS.fetch_sub(1, Ordering::AcqRel);
        return 0;
    }
    let screen = unsafe { [GetSystemMetrics(0) as u32, GetSystemMetrics(1) as u32] };
    let mut out = [0; 512];
    let mut initialized_pose = None;
    while let Some(mut bytes) = service.read(&mut buf) {
        while !bytes.is_empty() {
            let Some((len, seq, kind)) = sesp::decode(bytes) else {
                event(b"unsupported frame\n");
                return 3;
            };
            let mut other = *b"command 00\n";
            let digits = b"0123456789abcdef";
            other[8] = digits[(kind >> 4) as usize];
            other[9] = digits[(kind & 15) as usize];
            event(match kind {
                2 => b"initialize\n",
                9 => b"display\n",
                11 => b"device list\n",
                4 => b"head start\n",
                6 => b"head stop\n",
                _ => &other,
            });
            let mut pose_id = None;
            if kind == 2 {
                pose_id = sesp::initialize_channel(&bytes[..len]).filter(|&id| {
                    id != 0
                        && POSE_CALLBACKS
                            .iter()
                            .any(|slot| slot.load(Ordering::Acquire) as u32 == id)
                });
                if pose_id.is_none() {
                    event(b"initialize pose callback unavailable\n");
                    return 3;
                }
            }
            if kind == 6 {
                if let Some(id) = initialized_pose {
                    set_pose_state(id, INITIALIZED);
                }
            }
            match sesp::reply(&mut out, seq, kind, screen) {
                Some(reply) => {
                    if !client.write(reply) {
                        return 4;
                    }
                    if let Some(id) = pose_id {
                        set_pose_state(id, INITIALIZED);
                        initialized_pose = Some(id);
                    } else if kind == 4 {
                        if let Some(id) = initialized_pose {
                            set_pose_state(id, INITIALIZED | STREAMING);
                        }
                    }
                }
                None => event(b"unsupported command\n"),
            }
            bytes = &bytes[len..];
        }
    }
    0
}

fn start() -> u32 {
    if !spawn(receive, 0) {
        return 2;
    }
    for i in 0..4 {
        if !spawn(listen, i) {
            return 2;
        }
    }
    for _ in 0..200 {
        if READY.load(Ordering::Acquire) == 15 {
            event(b"provider ready\n");
            let mut mode = [0; 8];
            if unsafe {
                GetEnvironmentVariableA(c"HEADWAY_PIPE_TRIAL".as_ptr().cast(), mode.as_mut_ptr(), 8)
            } == 1
                && mode[0] == b'1'
            {
                unsafe { Sleep(120_000) }
                return 0;
            }
            if unsafe {
                GetEnvironmentVariableA(c"HEADWAY_PIPE_TEST".as_ptr().cast(), mode.as_mut_ptr(), 8)
            } == 1
                && mode[0] == b'1'
            {
                return check().unwrap_or(3);
            }
            loop {
                unsafe { Sleep(1000) }
            }
        }
        unsafe { Sleep(10) }
    }
    1
}
#[unsafe(no_mangle)]
pub extern "system" fn probe_main() -> ! {
    unsafe { ExitProcess(start()) }
}

// Disposable-prefix smoke test. No physical tracker or game required.
fn check() -> Option<u32> {
    let d = Pipe::open(DEFAULT, 0xc0000000)?;
    let mut buf = [0; 520];
    if !d.write(&1u32.to_le_bytes()) || d.read(&mut buf)? != sesp::discovery() {
        return Some(4);
    }
    for marker in [MARKER, DEVICE] {
        drop(Pipe::open(marker, 0x40000000)?)
    }
    let (command, command_reply, command_id) = check_register(
        COMMAND_CHANNEL,
        c"\\\\.\\pipe\\client_streamengineservices_headway_command",
    )?;
    let (_pose, pose_reply, pose_id) = check_register(
        POSE_CHANNEL,
        c"\\\\.\\pipe\\client_streamengineservices_headway_pose",
    )?;
    if command_id == 0 || pose_id == 0 || command_id == pose_id {
        return Some(5);
    }
    // Give the pose worker time to run, then verify registration returned
    // only its acknowledgement. No pose may precede Initialize.
    unsafe { Sleep(50) };
    if pose_reply.pending_bytes() != Some(0) {
        return Some(11);
    }
    let mut out = [0; 512];
    if !command.write(sesp::initialize_request(&mut out, 123, pose_id)) {
        return Some(7);
    }
    let (_, seq, kind) = sesp::decode(command_reply.read(&mut buf)?)?;
    if (seq, kind) != (123, 3) {
        return Some(8);
    }
    unsafe { Sleep(50) };
    if pose_reply.pending_bytes() != Some(0) {
        return Some(12);
    }
    for kind in [9, 11, 4] {
        let len = sesp::reply(&mut out, 123, 4, [0, 0])?.len();
        out[28] = kind;
        if !command.write(&out[..len]) {
            return Some(7);
        }
        let (_, seq, reply) = sesp::decode(command_reply.read(&mut buf)?)?;
        if seq != 123 || reply != kind + 1 {
            return Some(8);
        }
    }

    // The Linux test process sends yaw +30 and pitch -15 until HMOK.
    let mut moved = false;
    for _ in 0..300 {
        let frame = pose_reply.read(&mut buf)?;
        if sesp::decode(frame)?.2 != 8 {
            return Some(6);
        }
        let pitch = f32::from_le_bytes(frame.get(56..60)?.try_into().ok()?);
        let yaw = f32::from_le_bytes(frame.get(60..64)?.try_into().ok()?);
        let extras =
            [44, 48, 52, 64].map(|at| f32::from_le_bytes(frame[at..at + 4].try_into().unwrap()));
        if extras == [25., -35., 560., 12f32.to_radians()]
            && (yaw - 30f32.to_radians()).abs() < 1e-5
            && (pitch + 15f32.to_radians()).abs() < 1e-5
        {
            moved = true;
        } else if moved && yaw == 0. && pitch == 0. && extras == [0., 0., 600., 0.] {
            let len = sesp::reply(&mut out, 123, 4, [0, 0])?.len();
            out[28] = 6;
            if !command.write(&out[..len]) || sesp::decode(command_reply.read(&mut buf)?)?.2 != 7 {
                return Some(13);
            }
            // Let any in-flight write complete, drain it, then check for silence.
            unsafe { Sleep(50) };
            while pose_reply.pending_bytes()? != 0 {
                pose_reply.read(&mut buf)?;
            }
            unsafe { Sleep(50) };
            if pose_reply.pending_bytes() != Some(0) {
                return Some(14);
            }
            let report = unsafe {
                CreateFileA(
                    c"C:/headway-provider.ok".as_ptr().cast(),
                    0x40000000,
                    0,
                    0,
                    1,
                    0,
                    0,
                )
            };
            if report == INVALID || !Pipe(report).write(b"POSE AND NEUTRAL") {
                return Some(9);
            }
            return Some(0);
        }
    }
    Some(10)
}

fn check_register(channel: u32, name: &CStr) -> Option<(Pipe, Pipe, u32)> {
    let result = Pipe::create(name, 1)?;
    let service = (0..100).find_map(|_| {
        unsafe { Sleep(10) }
        Pipe::open(SERVICE, 0x40000000)
    })?;
    let mut reg = [0; 96];
    reg[..4].copy_from_slice(&channel.to_le_bytes());
    let client = &name.to_bytes_with_nul()[9..];
    reg[4..4 + client.len()].copy_from_slice(client);
    if !service.write(&reg) || !result.connect() {
        return None;
    }
    let id = u32::from_le_bytes(result.read(&mut [0; 4])?.try_into().ok()?);
    Some((service, result, id))
}
