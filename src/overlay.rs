//! Optional, read-only loopback browser source. No access to files or playback commands.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
pub const URL: &str = "http://127.0.0.1:18462/obs";
#[derive(Default)]
struct Frame {
    json: String,
    cover: Arc<Vec<u8>>,
}
pub struct Obs {
    frame: Arc<Mutex<Frame>>,
    stop: Arc<AtomicBool>,
    last: Option<eframe::egui::TextureId>,
}
impl Drop for Obs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Obs {
    pub fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:18462")?;
        listener.set_nonblocking(true)?;
        let frame = Arc::new(Mutex::new(Frame::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let server = Self {
            frame: frame.clone(),
            stop: stop.clone(),
            last: None,
        };
        std::thread::Builder::new()
            .name("obs".into())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = serve(stream, &frame);
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(35)),
                    }
                }
            })?;
        Ok(server)
    }
    pub fn publish(&mut self, json: String, art: &crate::artwork::Artwork) {
        let id = art.texture.as_ref().map(|t| t.id());
        let mut frame = self.frame.lock().unwrap();
        frame.json = json;
        if self.last != id {
            self.last = id;
            let mut png = Vec::new();
            if let Some(img) = &art.image {
                let [w, h] = img.size;
                let bytes = img
                    .pixels
                    .iter()
                    .flat_map(|c| c.to_srgba_unmultiplied())
                    .collect::<Vec<_>>();
                use image::ImageEncoder;
                let _ = image::codecs::png::PngEncoder::new(&mut png).write_image(
                    &bytes,
                    w as u32,
                    h as u32,
                    image::ExtendedColorType::Rgba8,
                );
            }
            frame.cover = Arc::new(png);
        }
    }
}
fn serve(mut stream: TcpStream, state: &Mutex<Frame>) -> std::io::Result<()> {
    let start = std::time::Instant::now();
    let limit = Duration::from_millis(300);
    stream.set_read_timeout(Some(limit))?;
    stream.set_write_timeout(Some(limit))?;
    let mut buf = [0; 8192];
    let mut n = 0;
    loop {
        let size = stream.read(&mut buf[n..])?;
        if size == 0 || start.elapsed() > limit {
            return Ok(());
        }
        n += size;
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let request = String::from_utf8_lossy(&buf[..n]);
    if !request
        .lines()
        .any(|v| v.eq_ignore_ascii_case("host: 127.0.0.1:18462"))
    {
        return Ok(());
    }
    let Some(path) = request
        .strip_prefix("GET ")
        .and_then(|r| r.split([' ', '?']).next())
    else {
        return Ok(());
    };
    let json;
    let png;
    let (mime, data): (&str, &[u8]) = match path {
        "/obs" => ("text/html", include_bytes!("obs.html")),
        "/state" => {
            json = state.lock().unwrap().json.clone();
            ("application/json", json.as_bytes())
        }
        "/cover" => {
            png = state.lock().unwrap().cover.clone();
            ("image/png", png.as_slice())
        }
        _ => {
            return stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
        }
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCross-Origin-Resource-Policy: same-origin\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        data.len()
    )?;
    stream.write_all(data)
}
#[test]
fn obs_loopback_views() {
    fn request(route: &str, host: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut conn = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        write!(conn, "GET {route} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let data = Mutex::new(Frame {
            json: r#"{"title":"Meowsic"}"#.into(),
            ..Default::default()
        });
        serve(listener.accept().unwrap().0, &data).unwrap();
        let mut result = String::new();
        conn.read_to_string(&mut result).unwrap();
        result
    }
    let host = "127.0.0.1:18462";
    assert!(request("/obs", host).contains("<title>Meowsic OBS</title>"));
    assert!(request("/state", host).ends_with(r#"{"title":"Meowsic"}"#));
    assert!(request("/unknown", host).starts_with("HTTP/1.1 404"));
    assert!(request("/state", "example.org").is_empty());
}
