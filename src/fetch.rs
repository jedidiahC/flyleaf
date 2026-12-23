//! Threads for reading whole books off disk. On Google Drive each read is a download that spends its
//! time waiting, so many run at once, away from the pool that draws pages.
use std::sync::{Arc, Condvar, Mutex};

/// Drive kept getting faster up to about this many downloads at once.
pub const AT_ONCE: usize = 24;
/// Bytes of books held in memory at a time, across every thread.
const BUDGET: u64 = 256 << 20;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone)]
pub struct Fetchers {
    jobs: async_channel::Sender<Job>,
    room: Arc<Room>,
}

impl Fetchers {
    pub fn start() -> Self {
        let (jobs, todo) = async_channel::unbounded::<Job>();
        for i in 0..AT_ONCE {
            let todo = todo.clone();
            std::thread::Builder::new()
                .name(format!("fetch {i}"))
                .spawn(move || {
                    while let Ok(job) = todo.recv_blocking() {
                        // One bad book shouldn't cost us a thread.
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    }
                })
                .expect("spawn fetch thread");
        }
        Self { jobs, room: Arc::new(Room::new(BUDGET)) }
    }

    /// Run `work`, which holds about `bytes` in memory. The answer is `Err` if it panicked.
    pub fn run<T: Send + 'static>(
        &self,
        bytes: u64,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> async_channel::Receiver<T> {
        let (tx, rx) = async_channel::bounded(1);
        let room = self.room.clone();
        let _ = self.jobs.try_send(Box::new(move || {
            let _held = room.take(bytes);
            let _ = tx.send_blocking(work());
        }));
        rx
    }
}

struct Room {
    size: u64,
    used: Mutex<u64>,
    freed: Condvar,
}

struct Held<'a>(&'a Room, u64);

impl Room {
    fn new(size: u64) -> Self {
        Self { size, used: Mutex::new(0), freed: Condvar::new() }
    }

    fn take(&self, bytes: u64) -> Held<'_> {
        // Something bigger than the whole room goes in alone.
        let bytes = bytes.min(self.size);
        let used = self.used.lock().unwrap();
        *self.freed.wait_while(used, |used| *used + bytes > self.size).unwrap() += bytes;
        Held(self, bytes)
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        *self.0.used.lock().unwrap() -= self.1;
        self.0.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU64, Ordering::SeqCst},
        time::Duration,
    };

    #[test]
    fn room_is_never_overfull() {
        let room = Room::new(100);
        let (now, most) = (AtomicU64::new(0), AtomicU64::new(0));
        std::thread::scope(|s| {
            for i in 0..40u64 {
                let (room, now, most) = (&room, &now, &most);
                s.spawn(move || {
                    let bytes = [10, 40, 90, 500][i as usize % 4];
                    let _held = room.take(bytes);
                    let bytes = bytes.min(100);
                    most.fetch_max(now.fetch_add(bytes, SeqCst) + bytes, SeqCst);
                    std::thread::sleep(Duration::from_millis(1));
                    now.fetch_sub(bytes, SeqCst);
                });
            }
        });
        assert!(most.load(SeqCst) <= 100);
        assert_eq!(*room.used.lock().unwrap(), 0);
    }

    #[test]
    fn a_panic_costs_one_answer() {
        let f = Fetchers::start();
        let bad: Vec<_> = (0..AT_ONCE * 2).map(|_| f.run(BUDGET, || panic!("on purpose"))).collect();
        assert!(bad.iter().all(|r: &async_channel::Receiver<()>| r.recv_blocking().is_err()));
        assert_eq!(f.run(1, || 7).recv_blocking(), Ok(7));
    }
}
