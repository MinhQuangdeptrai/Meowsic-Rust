//! Rustamic owns a Win32 message loop. Only start it when requested, from this EXE.
//! Closing the pipe on exit also shuts the managed island down after a crash.
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

type Packet = (String, Vec<dynamic_rust::LyricLine>);
type Latest = Arc<Mutex<Option<Packet>>>;

fn receive_lyrics(pipe: impl BufRead, slot: std::sync::Weak<Mutex<Option<Packet>>>) {
    for line in pipe.lines().map_while(Result::ok) {
        let Some(slot) = slot.upgrade() else { break };
        if line.len() <= 512 * 1024
            && let Ok(packet) = serde_json::from_str::<Packet>(&line)
            && let Ok(mut latest) = slot.lock()
        {
            *latest = Some(packet);
        }
    }
}

#[derive(Default)]
pub struct Island {
    child: Option<Child>,
    latest: Latest,
}
impl Island {
    fn launch(managed: bool, smoke: bool) -> io::Result<Child> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("--windows-island");
        if managed {
            cmd.args(["--meowsic-host", "--share-lyrics"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
        }
        if smoke {
            cmd.arg("--smoke");
        }
        cmd.spawn()
    }
    fn start(&mut self, smoke: bool) -> io::Result<()> {
        let mut child = Self::launch(true, smoke)?;
        self.latest = Latest::default();
        if let Some(pipe) = child.stdout.take() {
            let slot = Arc::downgrade(&self.latest);
            std::thread::Builder::new()
                .name("rustamic-lyrics".into())
                .spawn(move || receive_lyrics(BufReader::new(pipe), slot))?;
        }
        self.child = Some(child);
        Ok(())
    }
    pub fn take_lyrics(&self, key: &str) -> Option<Vec<dynamic_rust::LyricLine>> {
        let mut slot = self.latest.lock().ok()?;
        if slot.as_ref()?.0 != key {
            return None;
        }
        slot.take().map(|(_, lines)| lines)
    }
    #[cfg(test)]
    pub fn feed_lyrics(&self, data: &[u8]) {
        receive_lyrics(data, Arc::downgrade(&self.latest));
    }
    fn send(&mut self, action: &str) -> io::Result<()> {
        let pipe = self
            .child
            .as_mut()
            .and_then(|child| child.stdin.as_mut())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "Rustamic chưa chạy"))?;
        writeln!(pipe, "{action}")
    }
    pub fn studio(&mut self, smoke: bool) -> io::Result<()> {
        if self.child.is_none() {
            self.start(smoke)?;
        }
        self.send("studio")
    }
    pub fn standalone(&mut self) -> io::Result<()> {
        if self.child.is_some() {
            self.send("detach")?;
            self.child.take();
            self.latest = Latest::default();
        } else {
            Self::launch(false, false)?;
        }
        Ok(())
    }
    pub fn sync(&mut self, enabled: &mut bool, smoke: bool) -> io::Result<()> {
        if let Some(child) = self.child.as_mut() {
            if let Some(status) = child.try_wait()? {
                self.child = None;
                self.latest = Latest::default();
                *enabled = false;
                if !status.success() {
                    return Err(io::Error::other(format!("Rustamic đã dừng ({status})")));
                }
            } else if !*enabled {
                self.child.take();
                self.latest = Latest::default();
            }
        } else if *enabled {
            self.start(smoke)?;
        }
        Ok(())
    }
}
