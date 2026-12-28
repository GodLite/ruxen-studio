//! Optional component replay. The real egui tessellator and font atlas produce
//! the geometry; the accompanying Python file only composites that geometry.
//! This is deliberately not a screenshot of the full Rustudio application.

use super::*;
use egui::epaint::{ColorImage, ImageData, Primitive};
use egui::{
    Align2, Color32, Context, Event, FontId, Id, Pos2, RawInput, Rect, Sense, Stroke, TextureId,
    Vec2,
};
use std::io::{BufWriter, Write};
use std::path::Path;

const WIDTH: usize = 760;
const HEIGHT: usize = 180;
const PANEL: Color32 = Color32::from_rgb(25, 26, 31);
const MENU: Color32 = Color32::from_rgb(18, 18, 21);
const DARK: Color32 = Color32::from_rgb(32, 34, 39);
const ACTIVE: Color32 = Color32::from_rgb(51, 52, 58);
const DIVIDER: Color32 = Color32::from_rgb(53, 55, 65);
const TEXT: Color32 = Color32::from_rgb(247, 247, 248);
const DIM: Color32 = Color32::from_rgb(165, 167, 174);

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
}

fn update_atlas(atlas: &mut Option<ColorImage>, out: &egui::FullOutput) {
    for (id, deltas) in &out.textures_delta.set {
        if *id != TextureId::Managed(0) {
            continue;
        }
        for delta in deltas {
            let ImageData::Color(image) = &delta.image;
            if let Some([x, y]) = delta.pos {
                let target = atlas
                    .as_mut()
                    .expect("patch needs a previous full font atlas");
                for row in 0..image.size[1] {
                    let from = row * image.size[0];
                    let to = (y + row) * target.size[0] + x;
                    target.pixels[to..to + image.size[0]]
                        .copy_from_slice(&image.pixels[from..from + image.size[0]]);
                }
            } else {
                *atlas = Some(image.as_ref().clone());
            }
        }
    }
}

fn save_mesh(path: &Path, ctx: &Context, atlas: &ColorImage, out: egui::FullOutput) {
    let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
    let mut file = BufWriter::new(std::fs::File::create(path).unwrap());
    fn u(w: &mut impl Write, value: usize) {
        w.write_all(&(value as u32).to_le_bytes()).unwrap();
    }
    fn f(w: &mut impl Write, value: f32) {
        w.write_all(&value.to_le_bytes()).unwrap();
    }
    file.write_all(b"UIM1").unwrap();
    u(&mut file, WIDTH);
    u(&mut file, HEIGHT);
    u(&mut file, atlas.size[0]);
    u(&mut file, atlas.size[1]);
    for px in &atlas.pixels {
        file.write_all(&px.to_array()).unwrap();
    }
    u(&mut file, meshes.len());
    for clipped in meshes {
        let Primitive::Mesh(mesh) = clipped.primitive else {
            panic!("unexpected callback in component fixture")
        };
        assert_eq!(mesh.texture_id, TextureId::Managed(0));
        for v in [
            clipped.clip_rect.min.x,
            clipped.clip_rect.min.y,
            clipped.clip_rect.max.x,
            clipped.clip_rect.max.y,
        ] {
            f(&mut file, v);
        }
        u(&mut file, mesh.vertices.len());
        u(&mut file, mesh.indices.len());
        for v in mesh.vertices {
            for x in [v.pos.x, v.pos.y, v.uv.x, v.uv.y] {
                f(&mut file, x);
            }
            file.write_all(&v.color.to_array()).unwrap();
        }
        for i in mesh.indices {
            u(&mut file, i as usize);
        }
    }
}

fn draw(
    ctx: &Context,
    atlas: &mut Option<ColorImage>,
    time: f64,
    selected: usize,
    patched: bool,
    pointer: Option<Pos2>,
    output: Option<&Path>,
) {
    let screen = rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    let events = pointer.map(Event::PointerMoved).into_iter().collect();
    let mut out = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            predicted_dt: 1.0 / 60.0,
            events,
            ..Default::default()
        },
        |ui| {
            ui.set_clip_rect(screen);
            let painter = ui.painter();
            painter.rect_filled(screen, 0.0, PANEL);
            painter.rect_filled(rect(0.0, 0.0, WIDTH as f32, 18.0), 0.0, MENU);
            painter.text(
                Pos2::new(12.0, 9.0),
                Align2::LEFT_CENTER,
                "File   Edit   View   Plugins   Test   Window   Help",
                FontId::proportional(11.0),
                TEXT,
            );
            painter.text(
                Pos2::new(WIDTH as f32 - 12.0, 9.0),
                Align2::RIGHT_CENTER,
                "Editor chrome · test fixture",
                FontId::proportional(10.0),
                DIM,
            );
            painter.rect_filled(rect(0.0, 19.0, WIDTH as f32, 27.0), 0.0, DARK);
            let names = ["Home", "Model", "Avatar", "UI", "Script", "Plugins"];
            let mut marker = None;
            for (i, name) in names.into_iter().enumerate() {
                let r = rect(127.0 + i as f32 * 72.0, 21.0, 68.0, 23.0);
                let id = Id::new(("tab", i));
                let response = ui.interact(r, id, Sense::click());
                if selected == i {
                    painter.rect_filled(r, 4.0, ACTIVE);
                    marker = Some((id, r));
                } else if patched {
                    let f = ui_motion::feedback(&response, name, true);
                    if f.hover > 0.0 || f.press > 0.0 {
                        painter.rect_filled(r, 4.0, f.fill());
                    }
                    f.press_edge(ui, r, 4.0);
                } else if response.hovered() {
                    painter.rect_filled(r, 4.0, theme::hover_bg());
                }
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(13.0),
                    if selected == i { TEXT } else { DIM },
                );
            }
            if patched {
                ui_motion::ribbon_marker(ui, Id::new("fixture-ribbon"), marker);
            }
            painter.hline(0.0..=WIDTH as f32, 47.0, Stroke::new(1.0, DIVIDER));
            for (i, (icon, label)) in [
                ("↖", "Select"),
                ("↔", "Move"),
                ("□", "Scale"),
                ("↻", "Rotate"),
                ("◇", "Part"),
                ("▤", "Explorer"),
                ("▦", "Properties"),
            ]
            .into_iter()
            .enumerate()
            {
                let r = rect(12.0 + i as f32 * 64.0, 53.0, 58.0, 45.0);
                let response = ui.interact(r, Id::new(("tool", i)), Sense::click());
                if patched {
                    let f = ui_motion::feedback(&response, label, true);
                    if f.hover > 0.0 || f.press > 0.0 {
                        painter.rect_filled(r, 4.0, f.fill());
                    }
                    f.press_edge(ui, r, 4.0);
                } else if response.hovered() {
                    painter.rect_filled(r, 4.0, theme::hover_bg());
                }
                painter.text(
                    Pos2::new(r.center().x, r.top() + 16.0),
                    Align2::CENTER_CENTER,
                    icon,
                    FontId::proportional(20.0),
                    TEXT,
                );
                painter.text(
                    Pos2::new(r.center().x, r.bottom() - 8.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(10.0),
                    TEXT,
                );
            }
            painter.rect_filled(rect(479.0, 53.0, 270.0, 111.0), 3.0, DARK);
            painter.rect_filled(rect(481.0, 54.0, 130.0, 22.0), 4.0, ACTIVE);
            painter.text(
                Pos2::new(545.0, 65.0),
                Align2::CENTER_CENTER,
                "Explorer",
                FontId::proportional(12.0),
                TEXT,
            );
            painter.text(
                Pos2::new(679.0, 65.0),
                Align2::CENTER_CENTER,
                "Properties",
                FontId::proportional(12.0),
                DIM,
            );
            painter.hline(481.0..=747.0, 77.0, Stroke::new(1.0, DIVIDER));
            for (i, t) in [
                "▸ Workspace",
                "▸ Lighting",
                "▸ ReplicatedStorage",
                "▸ ServerScriptService",
            ]
            .into_iter()
            .enumerate()
            {
                painter.text(
                    Pos2::new(492.0, 87.0 + i as f32 * 17.0),
                    Align2::LEFT_CENTER,
                    t,
                    FontId::proportional(11.0),
                    TEXT,
                );
            }
            // Fixed popup rows: the original positions and text never animate.
            painter.rect_filled(rect(12.0, 106.0, 443.0, 56.0), 4.0, DARK);
            for (i, (label, key)) in [("Insert Object", "Ctrl+I"), ("Duplicate", "Ctrl+D")]
                .into_iter()
                .enumerate()
            {
                let r = rect(16.0, 109.0 + i as f32 * 25.0, 435.0, 23.0);
                let response = ui.interact(r, Id::new(("menu", i)), Sense::click());
                if patched {
                    let f = ui_motion::feedback(&response, label, true);
                    if f.hover > 0.0 || f.press > 0.0 {
                        painter.rect_filled(r, 2.0, f.fill());
                    }
                    f.press_edge(ui, r, 2.0);
                } else if response.hovered() {
                    painter.rect_filled(r, 2.0, theme::hover_bg());
                }
                painter.text(
                    Pos2::new(r.left() + 11.0, r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(12.0),
                    TEXT,
                );
                painter.text(
                    Pos2::new(r.right() - 13.0, r.center().y),
                    Align2::RIGHT_CENTER,
                    key,
                    FontId::proportional(11.0),
                    DIM,
                );
            }
        },
    );
    update_atlas(atlas, &out);
    out.textures_delta.clear(); // atlas applied above
    if let Some(path) = output {
        save_mesh(path, ctx, atlas.as_ref().unwrap(), out);
    }
}

#[test]
#[ignore = "opt-in component preview export"]
fn render_motion_fixture() {
    rustudio_settings::set_for_test(true);
    let dir = std::env::var_os("UX_MOTION_QA_OUT").expect("set output directory");
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let ctx = Context::default();
    let mut atlas = None;
    draw(&ctx, &mut atlas, 0.0, 0, false, None, None);
    draw(
        &ctx,
        &mut atlas,
        0.02,
        0,
        false,
        None,
        Some(&dir.join("stock-controls.mesh")),
    );
    let ctx = Context::default();
    let mut atlas = None;
    draw(&ctx, &mut atlas, 0.0, 0, true, None, None);
    draw(
        &ctx,
        &mut atlas,
        0.02,
        0,
        true,
        None,
        Some(&dir.join("motion-rest.mesh")),
    );
    let p = Some(Pos2::new(252.0, 75.0));
    draw(
        &ctx,
        &mut atlas,
        0.1,
        3,
        true,
        p,
        Some(&dir.join("motion-0ms.mesh")),
    );
    draw(
        &ctx,
        &mut atlas,
        0.18,
        3,
        true,
        p,
        Some(&dir.join("motion-80ms.mesh")),
    );
    draw(
        &ctx,
        &mut atlas,
        0.28,
        3,
        true,
        p,
        Some(&dir.join("motion-180ms.mesh")),
    );
}
