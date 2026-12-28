use super::*;
use egui::{
    Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Sense, Shape, Vec2,
};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RibbonTab {
    Home,
    Model,
    Ui,
}
impl RibbonTab {
    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Model => "Model",
            Self::Ui => "UI",
        }
    }
}
fn tab_rect_key(t: RibbonTab) -> &'static str {
    t.label()
}

struct CustomTab {
    id: String,
    name: String,
}
#[derive(Default)]
struct Space {
    picks: Vec<(RibbonTab, RibbonTab)>,
}
impl Space {
    fn pick_tab(&mut self, old: RibbonTab, new: RibbonTab) {
        self.picks.push((old, new));
    }
}
struct UiState {
    tab: RibbonTab,
    active_custom_tab: Option<usize>,
    custom_tabs: Vec<CustomTab>,
    space: Space,
}
struct Editor {
    ui: UiState,
    ui_rects: HashMap<&'static str, Rect>,
}
impl Editor {
    fn new() -> Self {
        Self {
            ui: UiState {
                tab: RibbonTab::Home,
                active_custom_tab: None,
                custom_tabs: vec![CustomTab {
                    id: "custom-test".into(),
                    name: "Custom".into(),
                }],
                space: Space::default(),
            },
            ui_rects: HashMap::new(),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/actual_ribbon_strip.rs"));

fn tab_rect(i: usize) -> Rect {
    Rect::from_min_size(
        Pos2::new(20.0 + i as f32 * 64.0, 20.0),
        Vec2::new(60.0, 24.0),
    )
}
fn frame(
    ctx: &Context,
    ed: &mut Editor,
    time: f64,
    events: Vec<Event>,
    clip: Option<Rect>,
) -> Vec<Rect> {
    let mut out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400., 100.))),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| {
            if let Some(c) = clip {
                ui.set_clip_rect(c);
            }
            let (_, marker, removed) = ed.paint_ribbon_tab_strip(
                ui,
                20.,
                20.,
                24.,
                vec![
                    (RibbonTab::Home, 60.),
                    (RibbonTab::Model, 60.),
                    (RibbonTab::Ui, 60.),
                ],
                vec![60.],
                clip,
            );
            assert!(removed.is_none());
            ui_motion::ribbon_marker(
                ui,
                Id::new("test-strip"),
                marker.filter(|(_, r)| clip.is_none_or(|c| r.intersect(c).width() > 8.0)),
            );
        },
    );
    out.textures_delta.clear(); // geometry-only test
    out.shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            Shape::Rect(r) if r.fill == theme::active_tab() => Some(r.rect),
            _ => None,
        })
        .collect()
}
fn click_event(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn actual_ribbon_click_has_one_immediate_selection_in_both_directions() {
    rustudio_settings::set_for_test(true);
    let ctx = Context::default();
    let mut ed = Editor::new();
    assert_eq!(frame(&ctx, &mut ed, 0., vec![], None), vec![tab_rect(0)]);
    let _ = frame(&ctx, &mut ed, 0.02, vec![], None);
    let p = tab_rect(2).center();
    let _ = frame(
        &ctx,
        &mut ed,
        0.10,
        vec![Event::PointerMoved(p), click_event(p, true)],
        None,
    );
    assert_eq!(
        frame(&ctx, &mut ed, 0.12, vec![click_event(p, false)], None),
        vec![tab_rect(2)]
    );
    assert_eq!(ed.ui.tab, RibbonTab::Ui);
    assert_eq!(ed.ui.space.picks, vec![(RibbonTab::Home, RibbonTab::Ui)]);
    let p = tab_rect(0).center();
    let _ = frame(
        &ctx,
        &mut ed,
        0.20,
        vec![Event::PointerMoved(p), click_event(p, true)],
        None,
    );
    assert_eq!(
        frame(&ctx, &mut ed, 0.22, vec![click_event(p, false)], None),
        vec![tab_rect(0)]
    );
    assert_eq!(ed.ui.space.picks.len(), 2);
    let p = tab_rect(3).center();
    let _ = frame(
        &ctx,
        &mut ed,
        0.31,
        vec![Event::PointerMoved(p), click_event(p, true)],
        None,
    );
    assert_eq!(
        frame(&ctx, &mut ed, 0.33, vec![click_event(p, false)], None),
        vec![tab_rect(3)]
    );
    assert_eq!(ed.ui.active_custom_tab, Some(0));
    assert_eq!(ed.ui.space.picks.len(), 2);
}

#[test]
fn exact_strip_respects_narrow_clipped_hit_rect() {
    rustudio_settings::set_for_test(true);
    let ctx = Context::default();
    let mut ed = Editor::new();
    let clip = Rect::from_min_max(Pos2::new(20., 20.), Pos2::new(178., 44.));
    let _ = frame(&ctx, &mut ed, 0., vec![], Some(clip));
    assert_eq!(ed.ui_rects["UI"], tab_rect(2).intersect(clip));
    let p = Pos2::new(190., 32.);
    let _ = frame(
        &ctx,
        &mut ed,
        0.10,
        vec![Event::PointerMoved(p), click_event(p, true)],
        Some(clip),
    );
    let _ = frame(&ctx, &mut ed, 0.12, vec![click_event(p, false)], Some(clip));
    assert_eq!(ed.ui.tab, RibbonTab::Home);
    let p = Pos2::new(166., 32.);
    let _ = frame(
        &ctx,
        &mut ed,
        0.21,
        vec![Event::PointerMoved(p), click_event(p, true)],
        Some(clip),
    );
    let active = frame(&ctx, &mut ed, 0.23, vec![click_event(p, false)], Some(clip));
    assert_eq!(ed.ui.tab, RibbonTab::Ui);
    assert_eq!(active, vec![tab_rect(2)]);
    assert_eq!(ed.ui_rects["UI"], tab_rect(2).intersect(clip));
}
