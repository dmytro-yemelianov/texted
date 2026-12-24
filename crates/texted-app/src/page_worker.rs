//! One cancellable page job, one replaceable request, one result. Never queues a
//! whole document or retains scenes for every visited page.
use crate::{
    appearance::{FontFamily, Typography},
    bitmap_fonts::BitmapFace,
    graphics::FontEngine,
    Wake,
};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Condvar, Mutex,
};
use std::thread::{self, JoinHandle};
use texted_buffer::BufferSnapshot;
use texted_layout::page::{self, PageCursor, PageScene, PageSpec, Rect};

pub(crate) type Key = (u64, u64, PageSpec, FontFamily);
struct Request {
    key: Key,
    index: usize,
    cursor: PageCursor,
    snapshot: BufferSnapshot,
    epoch: u64,
}
pub(crate) struct Completed {
    pub key: Key,
    pub index: usize,
    pub scene: Arc<PageScene>,
}
#[derive(Default)]
struct Slots {
    pending: Option<Request>,
    done: Option<Completed>,
    stop: bool,
}
#[derive(Default)]
struct Shared {
    slots: Mutex<Slots>,
    ready: Condvar,
    epoch: AtomicU64,
}
pub(crate) struct Worker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn new(wake: Wake) -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        let thread = thread::Builder::new()
            .name("page-layout".into())
            .spawn(move || loop {
                let request = {
                    let mut slots = s.slots.lock().unwrap();
                    while slots.pending.is_none() && !slots.stop {
                        slots = s.ready.wait(slots).unwrap();
                    }
                    if slots.stop {
                        return;
                    }
                    slots.pending.take().unwrap()
                };
                let cancelled = || s.epoch.load(Ordering::Relaxed) != request.epoch;
                let family = request.key.3;
                let font = FontEngine::with_typography(Typography {
                    family,
                    size_px: family.cell().1,
                    ..Default::default()
                });
                let face = font.face();
                let scene = if request.key.2.vector {
                    crate::publication_vector::layout(
                        &request.snapshot,
                        request.key.2,
                        request.cursor,
                        &cancelled,
                    )
                } else {
                    page::layout_page(
                        &request.snapshot,
                        request.key.2,
                        f32::from(face.width) / f32::from(face.height),
                        request.cursor,
                        &cancelled,
                        |ch| ink_bounds(face, ch),
                    )
                };
                if let Some(scene) = scene {
                    let mut slots = s.slots.lock().unwrap();
                    if !slots.stop && !cancelled() {
                        slots.done = Some(Completed {
                            key: request.key,
                            index: request.index,
                            scene: Arc::new(scene),
                        });
                        drop(slots);
                        wake();
                    }
                }
            })
            .map_err(|e| format!("Could not start page layout: {e}"))?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }
    pub fn request(&self, key: Key, index: usize, cursor: PageCursor, snapshot: BufferSnapshot) {
        let epoch = self.shared.epoch.fetch_add(1, Ordering::Relaxed) + 1;
        let mut slots = self.shared.slots.lock().unwrap();
        slots.done = None;
        slots.pending = Some(Request {
            key,
            index,
            cursor,
            snapshot,
            epoch,
        });
        self.shared.ready.notify_one();
    }
    pub fn poll(&self) -> Option<Completed> {
        self.shared.slots.lock().unwrap().done.take()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::Relaxed);
        {
            let mut slots = self.shared.slots.lock().unwrap();
            slots.stop = true;
            slots.pending = None;
        }
        self.shared.ready.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn ink_bounds(face: BitmapFace, ch: char) -> Option<Rect> {
    let glyph = face.glyph(ch)?;
    let mut min = [face.width, face.height];
    let mut max = [0, 0];
    for y in 0..face.height {
        for x in 0..face.width {
            if glyph[usize::from(y) * usize::from(face.width.div_ceil(8)) + usize::from(x / 8)]
                & (0x80 >> (x % 8))
                != 0
            {
                min[0] = min[0].min(x);
                min[1] = min[1].min(y);
                max[0] = max[0].max(x + 1);
                max[1] = max[1].max(y + 1);
            }
        }
    }
    (max[0] > min[0] && max[1] > min[1]).then(|| Rect {
        x: f32::from(min[0]) / f32::from(face.width),
        y: f32::from(min[1]) / f32::from(face.height),
        w: f32::from(max[0] - min[0]) / f32::from(face.width),
        h: f32::from(max[1] - min[1]) / f32::from(face.height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use texted_buffer::TextBuffer;

    #[test]
    fn replaced_work_only_publishes_the_current_document_and_shutdown_cancels() {
        let worker = Worker::new(Arc::new(|| {})).unwrap();
        let long = TextBuffer::from_string(" \n".repeat(500_000)).create_snapshot();
        let short = TextBuffer::from_string("Їжак".into()).create_snapshot();
        let old = (1, long.revision, PageSpec::default(), FontFamily::Spleen);
        let current = (2, short.revision, PageSpec::default(), FontFamily::Spleen);
        worker.request(old, 0, PageCursor::default(), long.clone());
        worker.request(current, 0, PageCursor::default(), short);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(done) = worker.poll() {
                assert_eq!(done.key, current);
                assert_eq!(done.scene.glyphs[0].ch, 'Ї');
                break;
            }
            assert!(Instant::now() < deadline, "latest page did not finish");
            thread::yield_now();
        }
        worker.request(old, 0, PageCursor::default(), long);
        drop(worker); // joins only after requesting cancellation
    }
}
