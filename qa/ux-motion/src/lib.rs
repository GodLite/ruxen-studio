//! Isolated QA for the real production motion helper and official vendored
//! egui. Only the settings getter and the three original palette/timing
//! tokens are mocked; no copied animation or event implementation.

extern crate self as rustudio_addons;
extern crate self as rustudio_core;
extern crate self as rustudio_engine;
pub mod chrome {
    #[derive(Copy, Clone)]
    pub enum Role {
        Caption,
        Hover,
        Selection,
    }
}
pub mod editor_chrome {
    pub fn has(_: super::chrome::Role) -> bool {
        false
    }
    pub fn paint(_: &egui::Painter, _: egui::Rect, _: super::chrome::Role) -> bool {
        false
    }
}

pub mod mech {
    pub const EDITOR_MOTION_SWITCH_S: f64 = 0.16;
    pub const EDITOR_MOTION_HOVER_S: f64 = 0.10;
    pub const EDITOR_MOTION_PRESS_S: f64 = 0.12;
}
pub mod rustudio_settings {
    use std::cell::Cell;
    thread_local! { static MOTION: Cell<bool> = const { Cell::new(true) }; }
    pub fn editor_ui_motion() -> bool {
        MOTION.get()
    }
    pub fn set_for_test(value: bool) {
        MOTION.set(value);
    }
}
pub mod theme {
    use egui::Color32;
    pub fn accent() -> Color32 {
        Color32::from_rgb(51, 95, 255)
    }
    pub fn hover_bg() -> Color32 {
        Color32::from_rgb(44, 45, 51)
    }
    pub fn active_tab() -> Color32 {
        Color32::from_rgb(51, 52, 58)
    }
    pub fn text() -> Color32 {
        Color32::from_rgb(247, 247, 248)
    }
}

#[cfg(test)]
#[path = "../../../src/ui_motion.rs"]
mod ui_motion;
#[cfg(test)]
#[path = "../../../src/ui_motion_model.rs"]
mod ui_motion_model;

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{
        Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Sense, Shape, Vec2,
        ViewportId,
    };
    use std::time::{Duration, Instant};

    const HIT: Rect = Rect::from_min_max(Pos2::new(34.0, 40.0), Pos2::new(120.0, 66.0));
    const TAB_A: Rect = Rect::from_min_max(Pos2::new(150.0, 40.0), Pos2::new(220.0, 64.0));
    const TAB_B: Rect = Rect::from_min_max(Pos2::new(240.0, 40.0), Pos2::new(326.0, 64.0));
    const SCREEN: Rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(600.0, 160.0));

    struct Frame {
        marker: Option<Rect>,
        hit: Rect,
        hover: f32,
        press: f32,
        clicked: bool,
        dock_cue: bool,
        previous_motion_requests: usize,
        repaint_delay: Duration,
    }

    fn frame(ctx: &Context, time: f64, target: Option<(Id, Rect)>, events: Vec<Event>) -> Frame {
        let mut f = Frame {
            marker: None,
            hit: Rect::NOTHING,
            hover: 0.0,
            press: 0.0,
            clicked: false,
            dock_cue: false,
            previous_motion_requests: 0,
            repaint_delay: Duration::MAX,
        };
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(SCREEN),
                time: Some(time),
                predicted_dt: 1.0 / 60.0,
                events,
                ..Default::default()
            },
            |ui| {
                f.previous_motion_requests = ctx
                    .repaint_causes()
                    .iter()
                    .filter(|c| c.file.ends_with("ui_motion.rs"))
                    .count();
                let response = ui.interact(HIT, Id::new("actual-hit"), Sense::click_and_drag());
                f.hit = response.rect;
                f.clicked = response.clicked();
                let feedback = ui_motion::feedback(&response, "actual-button", true);
                f.hover = feedback.hover;
                f.press = feedback.press;
                if feedback.hover > 0.0 || feedback.press > 0.0 {
                    ui.painter().rect_filled(HIT, 4.0, feedback.fill());
                }
                feedback.press_edge(ui, HIT, 4.0);
                ui_motion::ribbon_marker(ui, Id::new("actual-ribbon"), target);
                ui_motion::dock_button_cue(&response);
            },
        );
        let accent = theme::accent().gamma_multiply(0.9);
        f.marker = out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Rect(r) if r.fill == accent => Some(r.rect),
            _ => None,
        });
        f.dock_cue = out.shapes.iter().any(|s| {
            matches!(&s.shape, Shape::Rect(r)
            if r.fill == theme::accent() && r.rect.height() == 2.0 && HIT.contains(r.rect.center()))
        });
        f.repaint_delay = out.viewport_output[&ViewportId::ROOT].repaint_delay;
        out.textures_delta.clear(); // geometry-only test; no GPU texture upload
        f
    }

    fn a() -> Option<(Id, Rect)> {
        Some((Id::new("A"), TAB_A))
    }
    fn b() -> Option<(Id, Rect)> {
        Some((Id::new("B"), TAB_B))
    }
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.01, "{a} vs {b}");
    }

    #[test]
    fn actual_egui_marker_moves_and_resize_snaps_without_moving_hitbox() {
        rustudio_settings::set_for_test(true);
        let ctx = Context::default();
        for i in 0..3 {
            let frame = frame(&ctx, i as f64 / 60.0, a(), vec![]);
            near(frame.marker.unwrap().center().x, TAB_A.center().x);
            assert_eq!(frame.hit, HIT);
        }
        let start = frame(&ctx, 1.0, b(), vec![]);
        near(start.marker.unwrap().center().x, TAB_A.center().x);
        let half = frame(&ctx, 1.08, b(), vec![]);
        near(
            half.marker.unwrap().center().x,
            (TAB_A.center().x + TAB_B.center().x) * 0.5,
        );
        assert!(half.previous_motion_requests > 0);
        let done = frame(&ctx, 1.17, b(), vec![]);
        near(done.marker.unwrap().center().x, TAB_B.center().x);
        assert_eq!(done.hit, HIT);
        let idle = frame(&ctx, 1.19, b(), vec![]);
        assert_eq!(idle.previous_motion_requests, 0);
        let new_b = TAB_B.translate(Vec2::new(37.0, 0.0));
        let resized = frame(&ctx, 1.20, Some((Id::new("B"), new_b)), vec![]);
        near(resized.marker.unwrap().center().x, new_b.center().x);
        let idle_after_resize = frame(&ctx, 1.22, Some((Id::new("B"), new_b)), vec![]);
        assert_eq!(idle_after_resize.previous_motion_requests, 0);
    }

    #[test]
    fn real_pointer_press_is_immediate_release_eases_and_idle_requests_zero() {
        rustudio_settings::set_for_test(true);
        let ctx = Context::default();
        let pointer = HIT.center();
        for i in 0..3 {
            let _ = frame(&ctx, i as f64 / 60.0, a(), vec![]);
        }
        let _ = frame(&ctx, 0.1, a(), vec![Event::PointerMoved(pointer)]);
        let hover = frame(&ctx, 0.16, a(), vec![]);
        assert!(
            hover.hover > 0.0 && hover.hover < 1.0,
            "hover={}",
            hover.hover
        );
        let pressed = frame(
            &ctx,
            0.2,
            a(),
            vec![Event::PointerButton {
                pos: pointer,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(pressed.press, 1.0);
        assert_eq!(pressed.hit, HIT);
        let released = frame(
            &ctx,
            0.24,
            a(),
            vec![Event::PointerButton {
                pos: pointer,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(released.clicked, "actual egui click not delivered");
        assert!(
            released.dock_cue,
            "actual clicked dock tab must paint a bounded arrival cue"
        );
        assert_eq!(released.press, 1.0);
        let easing = frame(&ctx, 0.30, a(), vec![]);
        assert!(easing.press > 0.0 && easing.press < 1.0);
        let _ = frame(&ctx, 0.43, a(), vec![Event::PointerGone]);
        // Egui may report the prior hit on the leave event itself. Let its
        // actual next-pass hover state retarget, then allow the full 100 ms.
        let _ = frame(&ctx, 0.57, a(), vec![]);
        let _ = frame(&ctx, 0.70, a(), vec![]);
        let idle = frame(&ctx, 0.72, a(), vec![]);
        assert_eq!(idle.hover, 0.0);
        assert_eq!(idle.press, 0.0);
        assert!(!idle.dock_cue);
        assert_eq!(idle.previous_motion_requests, 0);
    }

    #[test]
    fn reduced_motion_is_instant_and_invisible_marker_is_forgotten() {
        rustudio_settings::set_for_test(false);
        let ctx = Context::default();
        let _ = frame(&ctx, 0.0, a(), vec![]);
        let switched = frame(&ctx, 0.1, b(), vec![]);
        near(switched.marker.unwrap().center().x, TAB_B.center().x);
        let idle = frame(&ctx, 0.12, b(), vec![]);
        assert_eq!(idle.previous_motion_requests, 0);
        let hidden = frame(&ctx, 0.2, None, vec![]);
        assert!(hidden.marker.is_none());
        rustudio_settings::set_for_test(true);
        let reopened = frame(&ctx, 0.3, a(), vec![]);
        near(reopened.marker.unwrap().center().x, TAB_A.center().x);
        let after = frame(&ctx, 0.32, a(), vec![]);
        assert_eq!(after.previous_motion_requests, 0);
        let moving = frame(&ctx, 0.40, b(), vec![]);
        near(moving.marker.unwrap().center().x, TAB_A.center().x);
        rustudio_settings::set_for_test(false);
        let interrupted = frame(&ctx, 0.44, b(), vec![]);
        near(interrupted.marker.unwrap().center().x, TAB_B.center().x);
        let settled = frame(&ctx, 0.46, b(), vec![]);
        assert_eq!(settled.previous_motion_requests, 0);
    }

    #[test]
    fn idle_actual_context_wakes_none_over_1000_control_frames() {
        rustudio_settings::set_for_test(true);
        let ctx = Context::default();
        for i in 0..4 {
            let _ = frame(&ctx, i as f64 / 60.0, a(), vec![]);
        }
        let start = Instant::now();
        let mut new_motion_requests = 0;
        let mut total_idle_delay = 0;
        for i in 0..1000 {
            let f = frame(&ctx, 0.2 + i as f64 / 60.0, a(), vec![]);
            new_motion_requests += f.previous_motion_requests;
            total_idle_delay += (f.repaint_delay == Duration::MAX) as usize;
        }
        println!(
            "actual vendor egui: 1000 idle control frames; own requests={new_motion_requests}; backend idle-delay={total_idle_delay}/1000; total CPU wall={:?}",
            start.elapsed()
        );
        assert_eq!(new_motion_requests, 0);
        assert_eq!(total_idle_delay, 1000);
    }
}

#[cfg(test)]
mod fixture;

#[cfg(test)]
mod ribbon_fixture;
