use super::*;
use std::sync::{Condvar, Mutex};
type Job = Box<dyn FnOnce(&mut Canvas2D) -> Result<(), Error> + Send>;
/// Completed frame with the application's sequence number.
pub struct WorkerFrame {
    /// Identifier passed to submit.
    pub sequence: u64,
    /// Immutable image or drawing error.
    pub image: Result<Image, Error>,
}
#[derive(Default)]
struct Mailbox {
    next: Option<(u64, Job)>,
    ready: Option<WorkerFrame>,
    closed: bool,
}
/// A native offscreen thread with one pending job and one completed frame.
/// Every job starts transparent. Submit complete frames, not incremental edits.
pub struct FrameWorker {
    shared: Arc<(Mutex<Mailbox>, Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl FrameWorker {
    /// Start the worker. The wake callback runs without the mailbox lock.
    pub fn new(size: [u32; 2], wake: impl Fn() + Send + 'static) -> Result<Self, Error> {
        valid_size(size)?;
        let shared = Arc::new((Mutex::new(Mailbox::default()), Condvar::new()));
        let queue = shared.clone();
        let thread = std::thread::Builder::new()
            .name("canvas".into())
            .spawn(move || {
                let (lock, cv) = &*queue;
                loop {
                    let mut m = cv
                        .wait_while(lock.lock().unwrap(), |m| !m.closed && m.next.is_none())
                        .unwrap();
                    if m.closed {
                        break;
                    }
                    let (sequence, job) = m.next.take().unwrap();
                    drop(m);
                    let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut canvas = Canvas2D::new(size[0], size[1])?;
                        job(&mut canvas)?;
                        Ok(canvas.finish())
                    }))
                    .unwrap_or(Err(Error::Surface));
                    let mut m = lock.lock().unwrap();
                    if m.closed {
                        break;
                    }
                    m.ready = Some(WorkerFrame { sequence, image });
                    drop(m);
                    wake();
                }
            })
            .map_err(|_| Error::Surface)?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }
    /// Enqueue a frame and return the sequence of any replaced pending job.
    pub fn submit(
        &self,
        sequence: u64,
        draw: impl FnOnce(&mut Canvas2D) -> Result<(), Error> + Send + 'static,
    ) -> Option<u64> {
        let old = self
            .shared
            .0
            .lock()
            .unwrap()
            .next
            .replace((sequence, Box::new(draw)));
        self.shared.1.notify_one();
        old.map(|a| a.0)
    }
    /// Take the latest completed frame without waiting for the renderer.
    pub fn take(&self) -> Option<WorkerFrame> {
        self.shared.0.lock().unwrap().ready.take()
    }
    fn close(&self) {
        self.shared.0.lock().unwrap().closed = true;
        self.shared.1.notify_one()
    }
    /// Cancel pending work and wait for the active job to exit.
    pub fn join(mut self) -> std::thread::Result<()> {
        self.close();
        self.thread.take().unwrap().join()
    }
}
impl Drop for FrameWorker {
    fn drop(&mut self) {
        self.close()
    }
}
