//! Standalone launcher for the experimental native Tobii discovery service.
use head_motion::tobii::Discovery;
use std::io;

fn main() -> io::Result<()> {
    let dimensions = std::env::args()
        .nth(1)
        .ok_or_else(|| io::Error::other("Pass display size as WIDTHxHEIGHT"))?;
    let (width, height) = dimensions
        .split_once('x')
        .ok_or_else(|| io::Error::other("Expected WIDTHxHEIGHT"))?;
    let parse = |s: &str| {
        s.parse::<u16>()
            .ok()
            .filter(|n| *n > 0)
            .map(u32::from)
            .ok_or_else(|| io::Error::other("Invalid display size"))
    };
    let screen = [parse(width)?, parse(height)?];
    let _discovery = Discovery::open(screen)?;
    println!("Headway experimental TCP discovery ready on localhost. Press Ctrl+C to stop.");
    loop {
        std::thread::park();
    }
}
