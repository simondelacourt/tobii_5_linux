use crate::wire::{PORT, SIZE, Sample};

const INVALID: usize = usize::MAX;
#[repr(C)]
struct Address {
    family: u16,
    port: u16,
    ip: [u8; 4],
    padding: [u8; 8],
}

#[link(name = "ws2_32", kind = "raw-dylib")]
unsafe extern "system" {
    fn WSAStartup(version: u16, data: *mut u64) -> i32;
    fn WSACleanup() -> i32;
    fn socket(family: i32, kind: i32, protocol: i32) -> usize;
    fn bind(s: usize, addr: *const Address, len: i32) -> i32;
    fn ioctlsocket(s: usize, cmd: u32, arg: *mut u32) -> i32;
    fn recvfrom(
        s: usize,
        data: *mut u8,
        len: i32,
        flags: i32,
        addr: *mut Address,
        addrlen: *mut i32,
    ) -> i32;
    fn sendto(
        s: usize,
        data: *const u8,
        len: i32,
        flags: i32,
        addr: *const Address,
        addrlen: i32,
    ) -> i32;
    fn closesocket(s: usize) -> i32;
}
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetSystemTimeAsFileTime(time: *mut u64);
}

pub struct Receiver {
    socket: usize,
    latest: Option<Sample>,
}

impl Receiver {
    pub fn open() -> Option<Self> {
        // Win64 WSADATA is 408 bytes. Keep aligned space for the entire result.
        let mut data = [0u64; 64];
        let address = Address {
            family: 2,
            port: PORT.to_be(),
            ip: [127, 0, 0, 1],
            padding: [0; 8],
        };
        // SAFETY: all buffers live through their calls. Take ownership of the
        // Winsock reference and socket together, including on setup failure.
        unsafe {
            if WSAStartup(0x0202, data.as_mut_ptr()) != 0 {
                return None;
            }
            let receiver = Self {
                socket: socket(2, 2, 17),
                latest: None,
            };
            if receiver.socket == INVALID
                || ioctlsocket(receiver.socket, 0x8004667e, &mut 1) != 0
                || bind(receiver.socket, &address, size_of::<Address>() as i32) != 0
            {
                return None;
            }
            Some(receiver)
        }
    }

    pub fn poll(&mut self) -> Option<Sample> {
        let mut ticks = 0;
        // SAFETY: FILETIME contains two contiguous 32-bit words on Win64.
        unsafe {
            GetSystemTimeAsFileTime(&mut ticks);
        }
        let now = (ticks / 10_000).saturating_sub(11_644_473_600_000);
        self.latest = self.latest.filter(|s| s.fresh(now));
        // Bound work per game frame even if another local program floods the port.
        let mut bytes = [0; SIZE + 1];
        for _ in 0..32 {
            // SAFETY: the live nonblocking socket writes at most bytes.len() bytes.
            let mut peer = Address {
                family: 0,
                port: 0,
                ip: [0; 4],
                padding: [0; 8],
            };
            let mut len = size_of::<Address>() as i32;
            let n = unsafe {
                recvfrom(
                    self.socket,
                    bytes.as_mut_ptr(),
                    bytes.len() as i32,
                    0,
                    &mut peer,
                    &mut len,
                )
            };
            if n < 0 {
                break;
            }
            if let Some(s) = Sample::decode(&bytes[..n as usize], now)
                && self.latest.is_none_or(|old| s.time >= old.time)
            {
                self.latest = Some(s);
                if peer.ip == [127, 0, 0, 1] && len == size_of::<Address>() as i32 {
                    // Only acknowledge local, fresh poses actually polled by a client.
                    let ack = crate::wire::ACK;
                    unsafe {
                        sendto(self.socket, ack.as_ptr(), ack.len() as i32, 0, &peer, len);
                    }
                }
            }
        }
        self.latest
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        // SAFETY: each opened socket and WSAStartup reference has one owner.
        unsafe {
            if self.socket != INVALID {
                closesocket(self.socket);
            }
            WSACleanup();
        }
    }
}
