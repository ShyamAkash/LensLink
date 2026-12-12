use crate::bridge::{HEIGHT, SIZE, WIDTH};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};
use zune_jpeg::{
    zune_core::{colorspace::ColorSpace, options::DecoderOptions},
    JpegDecoder,
};

pub fn address(text: &str) -> io::Result<Ipv4Addr> {
    let host = text
        .trim()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let host = host.strip_suffix(":8080").unwrap_or(host);
    host.parse()
        .map_err(|_| io::Error::other("Enter the phone's IPv4 address"))
}
fn line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut s = String::new();
    if reader.take(4096).read_line(&mut s)? == 0 || !s.ends_with('\n') {
        return Err(io::Error::other("Stream interrupted"));
    }
    Ok(s.trim().to_owned())
}
fn headers(reader: &mut impl BufRead) -> io::Result<Option<usize>> {
    let mut length = None;
    for _ in 0..48 {
        let text = line(reader)?;
        if text.is_empty() {
            return Ok(length);
        }
        if let Some((name, value)) = text.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                length = value.trim().parse().ok()
            }
        }
    }
    Err(io::Error::other("Too many headers"))
}
pub fn connect(ip: Ipv4Addr) -> io::Result<BufReader<TcpStream>> {
    let mut stream =
        TcpStream::connect_timeout(&SocketAddr::from((ip, 8080)), Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        stream,
        "GET /v1/preview.mjpg HTTP/1.1\r\nHost: {ip}:8080\r\nConnection: close\r\n\r\n"
    )?;
    let mut reader = BufReader::new(stream);
    if !line(&mut reader)?.starts_with("HTTP/1.1 200 ") {
        return Err(io::Error::other("Phone rejected preview"));
    }
    headers(&mut reader)?;
    Ok(reader)
}
pub fn receive(reader: &mut impl BufRead, frame: &mut [u8]) -> io::Result<()> {
    let mut boundary = line(reader)?;
    if boundary.is_empty() {
        boundary = line(reader)?
    }
    if boundary != "--lensframe" {
        return Err(io::Error::other("Invalid MJPEG stream"));
    }
    let len = headers(reader)?
        .filter(|size| (4..=4_194_304).contains(size))
        .ok_or_else(|| io::Error::other("Invalid JPEG size"))?;
    let mut jpeg = vec![0; len];
    reader.read_exact(&mut jpeg)?;
    let options = DecoderOptions::default()
        .set_max_width(4096)
        .set_max_height(4096)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(jpeg.as_slice(), options);
    let rgb = decoder
        .decode()
        .map_err(|_| io::Error::other("JPEG decoding failed"))?;
    let info = decoder
        .info()
        .ok_or_else(|| io::Error::other("Missing JPEG dimensions"))?;
    convert(&rgb, info.width as usize, info.height as usize, frame)
}

// Fit the entire image inside the negotiated camera frame. NV12 chroma samples
// are shared by 2 by 2 blocks, so the destination edges must be even.
fn convert(rgb: &[u8], w: usize, h: usize, out: &mut [u8]) -> io::Result<()> {
    if w == 0 || h == 0 || rgb.len() != w * h * 3 || out.len() != SIZE {
        return Err(io::Error::other("Frame size mismatch"));
    }
    let dx = WIDTH.min(HEIGHT * w / h) & !1;
    let dy = HEIGHT.min(WIDTH * h / w) & !1;
    let left = (WIDTH - dx) / 2 & !1;
    let top = (HEIGHT - dy) / 2 & !1;
    out[..WIDTH * HEIGHT].fill(16);
    out[WIDTH * HEIGHT..].fill(128);
    let columns: Vec<_> = (0..dx).map(|x| x * w / dx * 3).collect();
    for y in 0..dy {
        let row = y * h / dy * w * 3;
        let pos = (top + y) * WIDTH + left;
        let chroma = WIDTH * HEIGHT + (top + y) / 2 * WIDTH + left;
        for (x, &col) in columns.iter().enumerate() {
            let p = row + col;
            let (r, g, b) = (rgb[p] as i32, rgb[p + 1] as i32, rgb[p + 2] as i32);
            out[pos + x] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
            if (x | y) & 1 == 0 {
                out[chroma + x] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
                out[chroma + x + 1] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn square_is_centered() {
        let mut out = vec![0; SIZE];
        convert(&[255, 255, 255], 1, 1, &mut out).unwrap();
        assert_eq!(out[279], 16);
        assert_eq!(out[280], 235);
        assert_eq!(out[999], 235);
        assert_eq!(out[1000], 16);
        assert_eq!(out[WIDTH * HEIGHT + 280], 128);
    }
    #[test]
    fn reject_oversized_frame() {
        let bytes = b"--lensframe\r\nContent-Length: 800000000\r\n\r\n";
        assert!(receive(&mut bytes.as_slice(), &mut []).is_err());
    }
    #[test]
    fn validate_phone_input() {
        assert_eq!(
            address("http://192.168.1.4:8080/").unwrap().octets(),
            [192, 168, 1, 4]
        );
        assert!(address("192.168.1.4:8080/foo").is_err());
    }
}
