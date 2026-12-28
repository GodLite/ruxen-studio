//! Paint-only editor motion. Keep the existing egui/Studio layout, hitboxes,
//! keyboard focus and the global instant menu/panel style intact.

use crate::ui_motion_model::Motion;
use egui::{Color32, Context, Id, Rect, Response, Stroke, StrokeKind, Ui};
use rustudio_core::mech::{EDITOR_MOTION_HOVER_S, EDITOR_MOTION_PRESS_S, EDITOR_MOTION_SWITCH_S};
use rustudio_engine::theme;

fn enabled(ctx: &Context) -> bool {
    // Read the user preference once per viewport pass, not once per widget.
    let id = Id::new("editor-motion-option").with(ctx.viewport_id());
    let pass = ctx.cumulative_pass_nr();
    if let Some((old, enabled)) = ctx.data(|d| d.get_temp::<(u64, bool)>(id)) {
        if old == pass {
            return enabled;
        }
    }
    let enabled = rustudio_core::rustudio_settings::editor_ui_motion();
    ctx.data_mut(|d| d.insert_temp(id, (pass, enabled)));
    enabled
}

fn request_transition_frame(ctx: &Context) {
    // Match the backend's predicted refresh where possible, with a positive
    // delay so egui schedules one frame rather than two settling frames.
    let dt = ctx.input(|i| i.predicted_dt);
    let delay = if dt.is_finite() {
        dt.clamp(1.0 / 240.0, 1.0 / 30.0)
    } else {
        1.0 / 60.0
    };
    ctx.request_repaint_after_secs(delay);
}

#[derive(Clone, Copy)]
struct FeedbackState {
    hover: Motion<1>,
    press: Motion<1>,
    last_pass: u64,
}

#[derive(Clone, Copy)]
pub(crate) struct Feedback {
    pub(crate) hover: f32,
    pub(crate) press: f32,
}

pub(crate) fn feedback(
    response: &Response,
    salt: impl std::hash::Hash + std::fmt::Debug,
    usable: bool,
) -> Feedback {
    let ctx = &response.ctx;
    let id = response
        .id
        .with(("editor-motion-feedback", ctx.viewport_id(), salt));
    let hovered = usable && response.hovered();
    let down = usable && response.is_pointer_button_down_on();
    let hover_target = if hovered || down { 1.0 } else { 0.0 };
    let press_target = if down { 1.0 } else { 0.0 };
    let previous = ctx.data(|d| d.get_temp::<FeedbackState>(id));
    // The common idle path does not allocate/insert state or schedule a frame.
    if previous.is_none() && hover_target == 0.0 && press_target == 0.0 {
        return Feedback {
            hover: 0.0,
            press: 0.0,
        };
    }
    if !usable || !enabled(ctx) {
        if previous.is_some() {
            ctx.data_mut(|d| d.remove::<FeedbackState>(id));
        }
        return Feedback {
            hover: hover_target,
            press: press_target,
        };
    }
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    // A hidden/reopened popup or a different ribbon body must not replay old
    // pointer paint. Only consecutive visible passes keep their transition.
    let mut state = previous
        .filter(|s| pass.saturating_sub(s.last_pass) <= 1)
        .unwrap_or(FeedbackState {
            hover: Motion::at([0.0]),
            press: Motion::at([0.0]),
            last_pass: pass,
        });
    let (hover, hover_busy) = state
        .hover
        .retarget(now, [hover_target], EDITOR_MOTION_HOVER_S);
    // A press is acknowledged immediately; only its release eases.
    let (press, press_busy) = state.press.retarget(
        now,
        [press_target],
        if down { 0.0 } else { EDITOR_MOTION_PRESS_S },
    );
    let busy = hover_busy || press_busy;
    if !busy && hover_target == 0.0 && press_target == 0.0 {
        if previous.is_some() {
            ctx.data_mut(|d| d.remove::<FeedbackState>(id));
        }
    } else {
        state.last_pass = pass;
        ctx.data_mut(|d| d.insert_temp(id, state));
    }
    if busy {
        request_transition_frame(ctx);
    }
    Feedback {
        hover: hover[0],
        press: press[0],
    }
}

impl Feedback {
    pub(crate) fn fill(self) -> Color32 {
        theme::hover_bg()
            .lerp_to_gamma(theme::accent(), self.press * 0.12)
            .gamma_multiply(self.hover.max(self.press))
    }

    pub(crate) fn press_edge(self, ui: &Ui, rect: Rect, radius: f32) {
        if self.press > 0.0 {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme::accent().gamma_multiply(self.press * 0.48)),
                StrokeKind::Inside,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Marker {
    key: Id,
    target: [f32; 4],
    motion: Motion<4>,
}

fn coords(r: Rect) -> [f32; 4] {
    [r.min.x, r.min.y, r.max.x, r.max.y]
}

/// The moving accent is decorative; the selected tab fill and text are already
/// in their final positions. During resizing the marker follows instantly.
pub(crate) fn ribbon_marker(ui: &Ui, slot: Id, target: Option<(Id, Rect)>) {
    let ctx = ui.ctx();
    let id = slot.with(("editor-ribbon-marker", ctx.viewport_id()));
    let previous = ctx.data(|d| d.get_temp::<Marker>(id));
    let Some((key, rect)) =
        target.filter(|(_, r)| r.is_finite() && r.width() > 8.0 && r.height() > 5.0)
    else {
        if previous.is_some() {
            ctx.data_mut(|d| d.remove::<Marker>(id));
        }
        return;
    };
    let inset = (rect.width() * 0.18).min(12.0);
    let target = coords(Rect::from_min_max(
        egui::pos2(rect.left() + inset, rect.bottom() - 3.0),
        egui::pos2(rect.right() - inset, rect.bottom() - 1.0),
    ));
    let now = ctx.input(|i| i.time);
    let animate = enabled(ctx);
    let mut marker = previous.unwrap_or(Marker {
        key,
        target,
        motion: Motion::at(target),
    });
    let changed_tab = key != marker.key;
    let resized = !changed_tab && target != marker.target;
    let duration = if animate && !resized {
        EDITOR_MOTION_SWITCH_S
    } else {
        0.0
    };
    let (value, busy) = marker.motion.retarget(now, target, duration);
    marker.key = key;
    marker.target = target;
    // At rest this is a single cached read and a fixed 2px paint shape.
    if previous != Some(marker) {
        ctx.data_mut(|d| d.insert_temp(id, marker));
    }
    if busy {
        request_transition_frame(ctx);
    }
    ui.painter().rect_filled(
        Rect::from_min_max(
            egui::pos2(value[0], value[1]),
            egui::pos2(value[2], value[3]),
        ),
        1.0,
        theme::accent().gamma_multiply(0.9),
    );
}

/// Dock tabs already own their immediate active/hover fills. Add a short
/// arrival sweep in the existing painted rect, after egui_dock selected it.
/// The hook never changes the dock tree, strip layout, drag or click handling.
pub(crate) fn dock_button_cue(response: &Response) {
    let ctx = &response.ctx;
    let id = response.id.with(("editor-dock-cue", ctx.viewport_id()));
    let click = response.clicked()
        || (response.has_focus()
            && ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)));
    let previous = ctx.data(|d| d.get_temp::<Motion<1>>(id));
    if !click && previous.is_none() {
        return;
    }
    if !enabled(ctx) || response.dragged() {
        if previous.is_some() {
            ctx.data_mut(|d| d.remove::<Motion<1>>(id));
        }
        return;
    }
    let now = ctx.input(|i| i.time);
    let mut motion = if click {
        Motion::at([0.0])
    } else {
        previous.unwrap_or_else(|| Motion::at([1.0]))
    };
    let (sample, busy) = motion.retarget(now, [1.0], EDITOR_MOTION_SWITCH_S);
    if busy {
        ctx.data_mut(|d| d.insert_temp(id, motion));
    } else if previous.is_some() {
        ctx.data_mut(|d| d.remove::<Motion<1>>(id));
    }
    let progress = sample[0];
    if !busy {
        return;
    }
    request_transition_frame(ctx);
    let rect = response.rect.intersect(response.interact_rect);
    if !rect.is_positive() || rect.width() < 16.0 {
        return;
    }
    let line_w = (rect.width() - 12.0) * (0.25 + 0.75 * progress);
    let line = Rect::from_center_size(
        egui::pos2(rect.center().x, rect.bottom() - 1.5),
        egui::vec2(line_w, 2.0),
    );
    ctx.layer_painter(response.layer_id)
        .with_clip_rect(rect)
        .rect_filled(line, 1.0, theme::accent().gamma_multiply(1.0 - progress));
}
