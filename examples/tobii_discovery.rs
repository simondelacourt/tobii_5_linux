//! One-shot discovery experiment. Metadata only by default. Never writes to clients.
//! The connection may come from any local process. This is not a game detector.
use std::{
    fs, io,
    io::Read,
    net::{Ipv4Addr, TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

// Compare only the client half of this connection against one nominated
// process. A closed socket, blocked procfs access or a different owner is
// inconclusive. Never report other processes or inspect socket contents.
fn matches_pid(stream: &TcpStream, pid: u32) -> io::Result<bool> {
    let endpoint = |port| {
        format!(
            "{:08X}:{port:04X}",
            u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets())
        )
    };
    let client = endpoint(stream.peer_addr()?.port());
    let server = endpoint(stream.local_addr()?.port());
    let sockets = fs::read_to_string("/proc/net/tcp")?;
    let inode = sockets.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        if fields.nth(1)? != client || fields.next()? != server {
            return None;
        }
        fields.nth(6)?.parse::<u64>().ok().filter(|n| *n != 0)
    });
    let Some(inode) = inode else { return Ok(false) };
    let target = std::path::PathBuf::from(format!("socket:[{inode}]"));
    Ok(fs::read_dir(format!("/proc/{pid}/fd"))?
        .flatten()
        .any(|fd| fs::read_link(fd.path()).is_ok_and(|link| link == target)))
}

fn observe(listener: TcpListener, timeout: Duration) -> io::Result<Option<TcpStream>> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    while start.elapsed() < timeout {
        match listener.accept() {
            Ok((stream, _)) => return Ok(Some(stream)),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(1));
            }
            Err(err) => return Err(err),
        }
    }
    Ok(None)
}

// Framing reference and scope in docs/TOBII.md. Never use a peer-supplied
// size for allocation or read beyond the first header.
fn request_header(mut input: impl Read) -> io::Result<Option<(u32, u32)>> {
    let mut header = [0u8; 24];
    input.read_exact(&mut header)?;
    let word = |offset: usize| u32::from_be_bytes(header[offset..offset + 4].try_into().unwrap());
    Ok((word(0) == 0x51).then(|| (word(12), word(20))))
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let pid = args
        .next()
        .map(|id| id.parse::<u32>())
        .transpose()
        .map_err(|_| io::Error::other("Expected a numeric process ID"))?;
    let header = match args.next().as_deref() {
        None => false,
        Some("--header") if args.next().is_none() && pid.is_some() => true,
        _ => return Err(io::Error::other("Usage: tobii_discovery [PID [--header]]")),
    };
    // Candidate endpoint from njmill/tobii-linux. See docs/TOBII.md.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 4455))?;
    println!("Listening on IPv4 loopback for up to 60 seconds");
    if let Some(stream) = observe(listener, Duration::from_secs(60))? {
        if let Some(pid) = pid
            && matches_pid(&stream, pid)?
        {
            println!("Connection matched the selected process.");
            if header {
                stream.set_read_timeout(Some(Duration::from_millis(500)))?;
                match request_header(&stream) {
                    Ok(Some((object, length))) => println!(
                        "Candidate TTP request object {object:#x}, declared payload length {length}"
                    ),
                    Ok(None) => println!("Header did not match the candidate request format."),
                    Err(e) => println!("No complete request header: {e}"),
                }
            }
        } else {
            println!("Local connection observed. Client and protocol unknown.");
        }
    } else {
        println!("No local connection observed during this interval.");
    }
    Ok(())
}

#[test]
fn detects_a_connection_without_a_payload() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let _client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let stream = observe(listener, Duration::from_secs(1)).unwrap().unwrap();
    assert!(matches_pid(&stream, std::process::id()).unwrap());
    drop(_client);
    assert!(!matches_pid(&stream, std::process::id()).unwrap());
}

#[test]
fn stops_without_a_client() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    assert!(
        observe(listener, Duration::from_millis(40))
            .unwrap()
            .is_none()
    );
}

#[test]
fn header_check_leaves_payload_unread() {
    let mut data = [0x51u32, 7, 1, 1000, 0, 4, 123]
        .map(u32::to_be_bytes)
        .concat();
    let mut stream = &data[..];
    assert_eq!(request_header(&mut stream).unwrap(), Some((1000, 4)));
    assert_eq!(stream, 123u32.to_be_bytes());
    data[3] = 0x52;
    assert_eq!(request_header(&data[..]).unwrap(), None);
    assert_eq!(
        request_header(&data[..23]).unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
}
