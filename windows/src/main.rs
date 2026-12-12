#![cfg_attr(windows, windows_subsystem = "windows")]
#[allow(dead_code)]
mod bridge;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod registration;
mod video;

#[cfg(windows)]
fn main() {
    desktop::run();
}

// The same network and colour conversion path can be checked without Windows.
#[cfg(not(windows))]
fn main() -> std::io::Result<()> {
    let ip = video::address(
        &std::env::args()
            .nth(1)
            .expect("Pass the phone IPv4 address"),
    )?;
    let mut reader = video::connect(ip)?;
    let mut frame = vec![0; bridge::SIZE];
    for _ in 0..20 {
        video::receive(&mut reader, &mut frame)?;
    }
    println!(
        "Decoded 20 frames. Luma range {} to {}",
        frame[..1280 * 720].iter().min().unwrap(),
        frame[..1280 * 720].iter().max().unwrap()
    );
    Ok(())
}
