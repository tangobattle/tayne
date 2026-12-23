//! Written beside its place as `NAME.body.part`, put after its head as `NAME.part` once it is whole, which then takes
//! the name.

use super::Ending;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct Writing {
    path: PathBuf,
    body: PathBuf,
    file: std::fs::File,
}

fn beside(path: &Path, what: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(what);
    path.with_file_name(name)
}

impl Writing {
    pub async fn at(path: &Path) -> io::Result<Writing> {
        #[cfg(phone)]
        let path = &crate::files::outgoing(&path.file_name().unwrap_or_default().to_string_lossy())?;
        if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
            std::fs::create_dir_all(folder)?;
        }
        let body = beside(path, ".body.part");
        Ok(Writing {
            file: std::fs::File::create(&body)?,
            path: path.to_path_buf(),
            body,
        })
    }

    pub fn send(&mut self, bytes: Vec<u8>) -> io::Result<()> {
        self.file.write_all(&bytes)
    }

    /// Nothing waits: it is written as it comes.
    pub fn waiting(&self) -> usize {
        0
    }

    pub fn end(self, ending: Ending, head: Vec<u8>) -> io::Result<()> {
        let Writing { path, body, file } = self;
        drop(file);
        let made = if ending == Ending::Finished {
            whole(&path, &body, &head)
        } else {
            Ok(())
        };
        let _ = std::fs::remove_file(body);
        #[cfg(phone)]
        if made.is_ok() && ending == Ending::Finished {
            crate::files::hand_over(&path);
        }
        made
    }
}

fn whole(path: &Path, body: &Path, head: &[u8]) -> io::Result<()> {
    let part = beside(path, ".part");
    let made = (|| {
        let mut out = io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&part)?);
        out.write_all(head)?;
        io::copy(&mut std::fs::File::open(body)?, &mut out)?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&part, path)
    })();
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

#[cfg(test)]
mod tests {
    use crate::files::Stream;
    use std::future::Future;
    use std::io::Write;
    use std::path::Path;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    fn stream(path: &Path) -> Stream {
        match pin!(Stream::at(path)).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(made) => made.unwrap(),
            Poll::Pending => panic!("a desktop's file is made at once"),
        }
    }

    fn held(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_stream_is_its_head_then_what_was_written() {
        let dir = std::env::temp_dir().join(format!("tayne-stream-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a video.mp4");
        std::fs::write(&path, b"before").unwrap();
        let mut s = stream(&path);
        s.write_all(b"samples ").unwrap();
        s.write_all(b"and more").unwrap();
        assert_eq!(held(&dir), ["a video.mp4", "a video.mp4.body.part"]);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"before",
            "the file before stays until this one is whole"
        );
        s.finish(b"head: ".to_vec()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"head: samples and more");
        assert_eq!(held(&dir), ["a video.mp4"]);

        let mut s = stream(&path);
        s.write_all(b"half").unwrap();
        drop(s);
        assert_eq!(held(&dir), ["a video.mp4"], "nothing is left of one let go");
        assert_eq!(std::fs::read(&path).unwrap(), b"head: samples and more");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
