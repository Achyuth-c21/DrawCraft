//! Temporary presentation laser, rendered as an egui overlay rather than saved scene ink.
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use std::{collections::VecDeque, time::Duration};

/// The brief trail fades independently at each sampled position.
const FADE_SECONDS: f64 = 0.85;
const MAX_SAMPLES: usize = 1024;
const RED: Color32 = Color32::from_rgb(255, 52, 52);

/// One transient sample; a break prevents joining separate gestures or floating controls.
#[derive(Clone, Copy)]
struct Sample {
    pos: Pos2,
    time: f64,
    connect: bool,
}

/// Desktop-only presentation state. No scene revision or permanent object is created.
#[derive(Default)]
pub(super) struct LaserTrail {
    samples: VecDeque<Sample>,
    pressed: bool,
    connected: bool,
    hover: Option<Pos2>,
}

impl LaserTrail {
    /// Active or fading presentation ink owns Escape before idle selection.
    pub(super) fn has_trail(&self) -> bool {
        self.pressed || !self.samples.is_empty()
    }

    /// Listen to canvas-only pointer events while the laser tool is active.
    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) -> bool {
        if !enabled
            || !ui.input(|input| input.focused)
            || ui.input(|input| input.key_pressed(egui::Key::Escape))
        {
            *self = Self::default();
            return enabled;
        }
        let allowed = |p: Pos2| screen.contains(p) && !occupied.iter().any(|rect| rect.contains(p));
        let now = ui.input(|input| {
            let now = input.time;
            for event in &input.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } if allowed(*pos) => {
                        self.pressed = true;
                        self.connected = false;
                        self.sample(*pos, now, occupied);
                    }
                    egui::Event::PointerMoved(pos) if self.pressed && allowed(*pos) => {
                        self.sample(*pos, now, occupied)
                    }
                    egui::Event::PointerMoved(_) => self.connected = false,
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        if self.pressed && allowed(*pos) {
                            self.sample(*pos, now, occupied);
                        }
                        self.pressed = false;
                        self.connected = false;
                    }
                    _ => {}
                }
            }
            if !input.pointer.primary_down() {
                self.pressed = false;
                self.connected = false;
            }
            self.hover = input.pointer.hover_pos().filter(|pos| allowed(*pos));
            now
        });
        // Pruning old samples bounds memory and stops requesting frames when the trail is gone.
        while self
            .samples
            .front()
            .is_some_and(|sample| now - sample.time >= FADE_SECONDS)
        {
            self.samples.pop_front();
        }
        if self.hover.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }
        if !self.samples.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        true
    }

    /// Sample changed pointer positions only; keep a small cap for exceptionally fast input.
    fn sample(&mut self, pos: Pos2, time: f64, occupied: &[Rect]) {
        // Sparse mouse events can jump over a control without sampling inside it.
        // Break the trail before the new point instead of painting hidden ink.
        if self.connected
            && self
                .samples
                .back()
                .is_some_and(|sample| super::canvas_view::crosses_panel(sample.pos, pos, occupied))
        {
            self.connected = false;
        }
        // Ignore subpixel travel relative to the last retained point, not
        // the last raw event. Actual motion accumulates, but jitter cannot
        // exhaust the fading trail's fixed sample budget.
        if self.connected
            && self
                .samples
                .back()
                .is_some_and(|sample| sample.pos.distance_sq(pos) < 0.25)
        {
            return;
        }
        self.samples.push_back(Sample {
            pos,
            time,
            connect: self.connected,
        });
        self.connected = true;
        while self.samples.len() > MAX_SAMPLES {
            self.samples.pop_front();
        }
    }

    /// Glow and core strokes are painted directly over cached canvas content.
    pub(super) fn paint(&self, ui: &egui::Ui, screen: Rect) {
        let now = ui.input(|input| input.time);
        let painter = ui.painter().with_clip_rect(screen);
        let mut last: Option<Sample> = None;
        for sample in &self.samples {
            let alpha = (1. - ((now - sample.time) / FADE_SECONDS).clamp(0., 1.)) as f32;
            if alpha <= 0. {
                continue;
            }
            if sample.connect
                && let Some(previous) = last
            {
                let points = [previous.pos, sample.pos];
                painter.line_segment(points, Stroke::new(12., RED.gamma_multiply(alpha * 0.13)));
                painter.line_segment(points, Stroke::new(7., RED.gamma_multiply(alpha * 0.35)));
                painter.line_segment(points, Stroke::new(3., RED.gamma_multiply(alpha)));
            }
            // Round sample ends keep the trail smooth when pointer input is sparse.
            painter.circle_filled(sample.pos, 1.5, RED.gamma_multiply(alpha));
            last = Some(*sample);
        }
        if let Some(pos) = self.hover {
            painter.circle_filled(pos, 9., RED.gamma_multiply(0.18));
            painter.circle_filled(pos, 5., RED.gamma_multiply(0.45));
            painter.circle_filled(pos, 3., RED);
            painter.circle_filled(pos, 1.4, Color32::from_rgb(255, 220, 220));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Sub-pixel jitter must not evict meaningful trail points before they fade.
    #[test]
    fn subpixel_jitter_preserves_meaningful_trail() {
        let mut laser = LaserTrail::default();
        let start = Pos2::new(100., 100.);
        laser.sample(start, 0., &[]);
        for i in 1..=1200 {
            laser.sample(
                start + egui::Vec2::new(i as f32 * 0.01, 0.),
                i as f64 * 0.0005,
                &[],
            );
        }
        assert_eq!(laser.samples.front().unwrap().pos, start);
        assert!(
            laser.samples.len() < 100,
            "{} near-identical samples",
            laser.samples.len()
        );
        assert!(
            laser
                .samples
                .back()
                .unwrap()
                .pos
                .distance(start + egui::Vec2::new(12., 0.))
                <= 0.5
        );
    }

    #[test]
    fn laser_trail_fades_and_breaks_between_gestures() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let mut laser = LaserTrail::default();
        let a = Pos2::new(100., 100.);
        let b = Pos2::new(200., 100.);
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |time, events, enabled| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    // The panel is outside the original trail but on the new fast sweep.
                    laser.interact(
                        ui,
                        screen,
                        &[Rect::from_min_max(
                            Pos2::new(290., 90.),
                            Pos2::new(350., 110.),
                        )],
                        enabled,
                    );
                    laser.paint(ui, screen);
                },
            );
            out.textures_delta.clear();
            (
                laser.samples.len(),
                laser.samples.back().is_some_and(|s| s.connect),
            )
        };
        assert_eq!(
            frame(0., vec![egui::Event::PointerMoved(a)], true),
            (0, false)
        );
        assert_eq!(frame(0.1, vec![click(a, true)], true), (1, false));
        assert_eq!(
            frame(0.2, vec![egui::Event::PointerMoved(b)], true),
            (2, true)
        );
        assert_eq!(frame(0.3, vec![click(b, false)], true), (2, true));
        assert_eq!(frame(0.4, vec![click(a, true)], true), (3, false));
        assert_eq!(frame(1.5, vec![click(a, false)], true), (0, false));
        let start = Pos2::new(270., 100.);
        let end = Pos2::new(370., 100.);
        assert_eq!(frame(1.6, vec![click(start, true)], true), (1, false));
        assert_eq!(
            frame(1.7, vec![egui::Event::PointerMoved(end)], true),
            (2, false)
        );
    }
}
