//! A file written as it is made.

use std::io;
use std::path::Path;

#[cfg(not(web))]
mod native;
#[cfg(web)]
use super::web::Writing;
#[cfg(not(web))]
use native::Writing;

/// A file written as it is made, from any thread: a video, as it is encoded. [`Stream::finish`] ends it whole; dropped
/// unfinished, it is let go, and nothing of it is left.
pub struct Stream(Option<Writing>);

/// How a stream ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    Finished,
    LetGo,
}

impl Stream {
    /// A file made at `path`: there on a desktop, nothing asked, and a file there before stays until this one is
    /// whole. A phone and a browser take its name alone: once whole it is handed over ([`super::hand_over`]), or
    /// downloaded from the page's own storage, where it is written as the bytes come, so none of it is kept in memory.
    pub async fn at(path: &Path) -> io::Result<Stream> {
        Ok(Stream(Some(Writing::at(path).await?)))
    }

    fn writing(&mut self) -> &mut Writing {
        self.0.as_mut().expect("written until it ends")
    }

    /// Write `bytes` next, taken as they are. An error is what the system said, and the file is as good as let go.
    pub fn send(&mut self, bytes: Vec<u8>) -> io::Result<()> {
        self.writing().send(bytes)
    }

    /// How many bytes wait to be written: one who makes them faster than that waits for them.
    pub fn waiting(&self) -> usize {
        self.0.as_ref().map_or(0, Writing::waiting)
    }

    /// The file is whole: `head` first (what is known last: an MP4's index), then what was written. (In a browser it is
    /// downloaded once what waits is written, and what goes wrong from here is logged.)
    pub fn finish(mut self, head: Vec<u8>) -> io::Result<()> {
        self.0.take().expect("ended once").end(Ending::Finished, head)
    }
}

impl io::Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.send(bytes.to_vec())?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(writing) = self.0.take() {
            let _ = writing.end(Ending::LetGo, Vec::new());
        }
    }
}
