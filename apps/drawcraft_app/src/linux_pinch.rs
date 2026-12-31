//! Linux Wayland gestures not forwarded by the current winit backend.
//! Subscribe to the existing window's pointer-gestures protocol, never raw input devices.
use eframe::egui;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};
use wayland_backend::client::{Backend, WaylandError};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_pointer, wl_registry, wl_seat},
};
use wayland_protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_pinch_v1, zwp_pointer_gestures_v1,
};

/// Convert cumulative protocol scales to independent per-frame factors.
#[derive(Default)]
struct PinchScale {
    last: Option<f64>,
}
impl PinchScale {
    fn begin(&mut self, enabled: bool) {
        self.last = enabled.then_some(1.);
    }
    fn update(&mut self, scale: f64) -> Option<f32> {
        let last = self.last?;
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        self.last = Some(scale);
        Some((scale / last) as f32)
    }
    fn end(&mut self) {
        self.last = None;
    }
}

/// The guest queue only receives events for Wayland pointer capabilities it registered.
struct State {
    gestures: zwp_pointer_gestures_v1::ZwpPointerGesturesV1,
    pointer: Option<wl_pointer::WlPointer>,
    pinch: Option<zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1>,
    surface: usize,
    scale: PinchScale,
    send: mpsc::Sender<f32>,
    ctx: egui::Context,
}

impl State {
    /// Release guest gesture objects on capability removal as well as shutdown.
    /// Reset the scale so a new pointer starts a fresh, independent gesture.
    fn release_pointer(&mut self) {
        self.scale.end();
        if let Some(pinch) = self.pinch.take() {
            pinch.destroy();
        }
        if let Some(pointer) = self.pointer.take()
            && pointer.version() >= 3
        {
            pointer.release();
        }
    }
}

/// A shared display can be read by winit first, or temporarily interrupted.
/// Those are retryable; a broken connection or protocol error is terminal.
fn transient_display_error(error: &WaylandError) -> bool {
    matches!(error, WaylandError::Io(io)
        if matches!(io.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted))
}

/// Never treat a hung-up or invalid descriptor as fresh readable gesture input.
const TERMINAL_POLL: PollFlags = PollFlags::HUP.union(PollFlags::ERR).union(PollFlags::NVAL);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
wayland_client::delegate_noop!(State: ignore wl_pointer::WlPointer);
wayland_client::delegate_noop!(State: ignore zwp_pointer_gestures_v1::ZwpPointerGesturesV1);

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    let pointer = seat.get_pointer(qh, ());
                    state.pinch = Some(state.gestures.get_pinch_gesture(&pointer, qh, ()));
                    state.pointer = Some(pointer);
                }
            } else {
                // A removed pointer must not prevent binding its replacement.
                state.release_pointer();
            }
        }
    }
}
impl Dispatch<zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1,
        event: zwp_pointer_gesture_pinch_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_pointer_gesture_pinch_v1::Event::Begin {
                surface, fingers, ..
            } => {
                // Only two-finger pinch on the DrawCraft surface changes its camera.
                state
                    .scale
                    .begin(fingers == 2 && surface.id().as_ptr() as usize == state.surface);
            }
            zwp_pointer_gesture_pinch_v1::Event::Update { scale, .. } => {
                if let Some(factor) = state.scale.update(scale) {
                    // Compositors may report translation-only updates with scale unchanged.
                    // Skip those unnecessary frames without discarding any real zoom inputs.
                    if (factor - 1.).abs() > 1e-6 {
                        let _ = state.send.send(factor);
                        state.ctx.request_repaint();
                    }
                }
            }
            zwp_pointer_gesture_pinch_v1::Event::End { .. } => state.scale.end(),
            _ => {}
        }
    }
}

/// Owns the gesture worker and joins it before the app's foreign Wayland display can disappear.
pub(super) struct LinuxPinch {
    receive: mpsc::Receiver<f32>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl LinuxPinch {
    pub(super) fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        let RawDisplayHandle::Wayland(display) = cc.display_handle().ok()?.as_raw() else {
            return None;
        };
        let RawWindowHandle::Wayland(window) = cc.window_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: eframe owns this live display for the entire app lifetime. This guest backend
        // does not disconnect it and the worker is joined in Drop before the app is destroyed.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let conn = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
        let qh = queue.handle();
        let gestures = globals
            .bind::<zwp_pointer_gestures_v1::ZwpPointerGesturesV1, _, _>(&qh, 1..=3, ())
            .ok()?;
        let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=7, ()).ok()?;
        let (send, receive) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let mut state = State {
            gestures,
            pointer: None,
            pinch: None,
            surface: window.surface.as_ptr() as usize,
            scale: PinchScale::default(),
            send,
            ctx: cc.egui_ctx.clone(),
        };
        // Use a dedicated event queue on the same display. The timeout keeps shutdown bounded
        // and lets us dispatch events read by winit's own queue without spinning at idle.
        let worker = std::thread::spawn(move || {
            while !cancelled.load(Ordering::Relaxed) {
                if queue.dispatch_pending(&mut state).is_err() {
                    break;
                }
                if let Err(error) = queue.flush()
                    && !transient_display_error(&error)
                {
                    break;
                }
                // Winit may read the shared display before our worker can poll it;
                // those guest events are already queued and won't wake the display fd.
                // Poll more frequently only during pinch, avoiding 20ms input batches.
                let timeout = Timespec {
                    tv_sec: 0,
                    tv_nsec: if state.scale.last.is_some() {
                        4_000_000
                    } else {
                        12_000_000
                    },
                };
                let Some(guard) = queue.prepare_read() else {
                    continue;
                };
                let mut fds = [PollFd::new(&queue, PollFlags::IN)];
                match poll(&mut fds, Some(&timeout)) {
                    // A dead socket reports readiness repeatedly. Break before
                    // calling read, and let the pending-read guard drop.
                    Ok(_) if fds[0].revents().intersects(TERMINAL_POLL) => break,
                    Ok(n) if n > 0 && fds[0].revents().contains(PollFlags::IN) => {
                        if let Err(error) = guard.read()
                            && !transient_display_error(&error)
                        {
                            break;
                        }
                    }
                    Ok(_) | Err(rustix::io::Errno::INTR) => drop(guard),
                    Err(_) => break,
                }
            }
            // Release only our own protocol objects; winit still owns the shared display.
            state.release_pointer();
            if seat.version() >= 5 {
                seat.release();
            }
            if state.gestures.version() >= 2 {
                state.gestures.release();
            }
            let _ = queue.flush();
        });
        eprintln!("DrawCraft: native Wayland pinch hook initialized");
        Some(Self {
            receive,
            stop,
            worker: Some(worker),
        })
    }

    /// Drain any pending gesture factors once per frame to avoid redundant renders.
    pub(super) fn factor(&self) -> f32 {
        self.receive
            .try_iter()
            .fold(1., |value, factor| value * factor)
    }
}
impl Drop for LinuxPinch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A closed peer keeps reporting readiness/hangup even when nothing can
    /// be read; treating every positive poll as readable can spin indefinitely.
    #[test]
    fn closed_display_socket_reports_repeated_hangup() {
        use std::os::unix::net::UnixStream;
        let (socket, peer) = UnixStream::pair().unwrap();
        drop(peer);
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        for _ in 0..3 {
            let mut fds = [PollFd::new(&socket, PollFlags::IN)];
            assert_eq!(poll(&mut fds, Some(&timeout)).unwrap(), 1);
            assert!(fds[0].revents().contains(PollFlags::HUP));
            assert!(fds[0].revents().intersects(TERMINAL_POLL));
        }
        assert!(!PollFlags::IN.intersects(TERMINAL_POLL));
        // Winit may win the shared read race; do not terminate for that alone.
        for kind in [
            std::io::ErrorKind::WouldBlock,
            std::io::ErrorKind::Interrupted,
        ] {
            assert!(transient_display_error(&WaylandError::Io(kind.into())));
        }
        assert!(!transient_display_error(&WaylandError::Io(
            std::io::ErrorKind::BrokenPipe.into()
        )));
    }
    #[test]
    fn cumulative_scale_is_converted_to_deltas() {
        let mut scale = PinchScale::default();
        assert!(scale.update(2.).is_none());
        scale.begin(true);
        assert_eq!(scale.update(2.), Some(2.));
        assert_eq!(scale.update(3.), Some(1.5));
        scale.end();
        assert!(scale.update(1.).is_none());
        scale.begin(false);
        assert!(scale.update(1.2).is_none());
    }
}
