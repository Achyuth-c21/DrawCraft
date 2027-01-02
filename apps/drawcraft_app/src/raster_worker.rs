//! Latest-only settled render work. The worker owns snapshots and CPU pixels;
//! egui texture uploads remain on the UI thread.
use super::shape_canvas::RasterKey;
use drawcraft_render::RenderViewport;
use drawcraft_scene::Scene;
use eframe::egui;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicU64, Ordering},
};

struct Job {
    serial: u64,
    key: RasterKey,
    scene: Scene,
    viewport: RenderViewport,
    color: [u8; 4],
    context: egui::Context,
}
type ResultPixels = (u64, RasterKey, Option<egui::ColorImage>);
#[derive(Default)]
struct Queue {
    next: Option<Job>,
    ready: Option<ResultPixels>,
    stop: bool,
}
#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    generation: AtomicU64,
}
pub(super) struct RasterWorker {
    shared: Arc<Shared>,
    pending: Option<(u64, RasterKey)>,
}
impl RasterWorker {
    pub(super) fn new() -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let runner = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("drawcraft-settled-render".into())
            .spawn(move || run(runner))
            .ok()?;
        Some(Self {
            shared,
            pending: None,
        })
    }
    pub(super) fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn request(
        &mut self,
        key: RasterKey,
        scene: &Scene,
        viewport: RenderViewport,
        color: [u8; 4],
        context: &egui::Context,
    ) {
        if self.pending.is_some_and(|(_, previous)| previous == key) {
            return;
        }
        // Publish a fresh serial before cloning, so obsolete work can stop
        // while the UI prepares a single current snapshot. Queue length <= 1.
        let serial = self
            .shared
            .generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        let job = Job {
            serial,
            key,
            scene: scene.clone(),
            viewport,
            color,
            context: context.clone(),
        };
        let mut queue = self.shared.queue.lock().expect("raster queue");
        queue.ready = None;
        queue.next = Some(job);
        self.pending = Some((serial, key));
        self.shared.wake.notify_one();
    }
    pub(super) fn take(&mut self, key: RasterKey) -> Option<Option<egui::ColorImage>> {
        let (serial, expected) = self.pending?;
        if key != expected {
            return None;
        }
        let result = self
            .shared
            .queue
            .lock()
            .expect("raster queue")
            .ready
            .take()?;
        if result.0 != serial || result.1 != key {
            return None;
        }
        self.pending = None;
        Some(result.2)
    }
    pub(super) fn cancel(&mut self) {
        if self.pending.take().is_none() {
            return;
        }
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
        let mut queue = self.shared.queue.lock().expect("raster queue");
        queue.next = None;
        queue.ready = None;
    }
}
impl Drop for RasterWorker {
    fn drop(&mut self) {
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut queue) = self.shared.queue.lock() {
            queue.stop = true;
            queue.next = None;
            queue.ready = None;
            self.shared.wake.notify_one();
        }
        // No blocking join on the GUI thread. The worker exits at the next
        // cancellation boundary and owns no application/window references.
    }
}
fn run(shared: Arc<Shared>) {
    loop {
        let job = {
            let queue = shared.queue.lock().expect("raster queue");
            let mut queue = shared
                .wake
                .wait_while(queue, |q| !q.stop && q.next.is_none())
                .expect("raster queue");
            if queue.stop {
                return;
            }
            queue.next.take().expect("checked job availability")
        };
        let obsolete = || shared.generation.load(Ordering::Acquire) != job.serial;
        let image = drawcraft_render::render_scene_view_cancellable(
            &job.scene,
            None,
            None,
            job.viewport,
            job.color,
            obsolete,
        )
        .map(|pixmap| {
            egui::ColorImage::from_rgba_premultiplied(
                [pixmap.width() as usize, pixmap.height() as usize],
                pixmap.data(),
            )
        });
        if obsolete() {
            continue;
        }
        let mut queue = shared.queue.lock().expect("raster queue");
        // The generation is checked again while publishing, not just after
        // rasterization. A newer request or close cannot upload stale pixels.
        if !queue.stop && !obsolete() {
            queue.ready = Some((job.serial, job.key, image));
            drop(queue);
            job.context.request_repaint();
        }
    }
}
