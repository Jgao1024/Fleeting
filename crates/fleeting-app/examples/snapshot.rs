#![allow(clippy::needless_range_loop, clippy::chunks_exact_to_as_chunks)]
//! 离线渲染：不开窗口，直接把 egui 的网格用软件光栅化成 PNG，用来在无显示器环境验证界面。
//! 运行：`cargo run -p fleeting-app --example snapshot -- <输出目录>`

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, pos2, vec2, Color32, ImageData, Rect, TextureId};
use fleeting_app::events::Bus;
use fleeting_app::state::AppState;
use fleeting_app::theme::{self, Palette};
use fleeting_app::ui::card_windows::{show_card, CardKind, CardWin};
use fleeting_app::ui::main_window::{show_main, MainUi, Tab};
use fleeting_app::ui::toast::{self, show_toast};
use fleeting_core::{DayPhase, FlowDraft};
use fleeting_store::Store;

struct Tex {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

fn apply(textures: &mut HashMap<TextureId, Tex>, delta: &egui::TexturesDelta) {
    for (id, deltas) in &delta.set {
        for d in deltas {
            let ImageData::Color(img) = &d.image;
            let (w, h) = (img.resolution()[0], img.resolution()[1]);
            let conv: Vec<[f32; 4]> = img
                .pixels()
                .iter()
                .map(|c| {
                    let a = c.to_array();
                    [
                        a[0] as f32 / 255.0,
                        a[1] as f32 / 255.0,
                        a[2] as f32 / 255.0,
                        a[3] as f32 / 255.0,
                    ]
                })
                .collect();
            match d.pos {
                None => {
                    textures.insert(*id, Tex { w, h, px: conv });
                }
                Some([x0, y0]) => {
                    if let Some(t) = textures.get_mut(id) {
                        for y in 0..h {
                            for x in 0..w {
                                t.px[(y0 + y) * t.w + x0 + x] = conv[y * w + x];
                            }
                        }
                    }
                }
            }
        }
    }
}

fn sample(t: &Tex, u: f32, v: f32) -> [f32; 4] {
    let x = (u * t.w as f32 - 0.5).clamp(0.0, t.w as f32 - 1.0);
    let y = (v * t.h as f32 - 0.5).clamp(0.0, t.h as f32 - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(t.w - 1), (y0 + 1).min(t.h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let g = |xx: usize, yy: usize| t.px[yy * t.w + xx];
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = g(x0, y0)[i] * (1.0 - fx) + g(x1, y0)[i] * fx;
        let bot = g(x0, y1)[i] * (1.0 - fx) + g(x1, y1)[i] * fx;
        out[i] = top * (1.0 - fy) + bot * fy;
    }
    out
}

fn rasterize(
    prims: &[egui::ClippedPrimitive],
    textures: &HashMap<TextureId, Tex>,
    ppp: f32,
    w: usize,
    h: usize,
    bg: Color32,
) -> Vec<u8> {
    let mut buf: Vec<[f32; 4]> = vec![
        [
            bg.r() as f32 / 255.0,
            bg.g() as f32 / 255.0,
            bg.b() as f32 / 255.0,
            bg.a() as f32 / 255.0
        ];
        w * h
    ];
    for prim in prims {
        let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive else {
            continue;
        };
        let Some(tex) = textures.get(&mesh.texture_id) else {
            continue;
        };
        let clip = prim.clip_rect;
        let (cx0, cy0) = (
            (clip.min.x * ppp).floor().max(0.0) as usize,
            (clip.min.y * ppp).floor().max(0.0) as usize,
        );
        let (cx1, cy1) = (
            ((clip.max.x * ppp).ceil() as usize).min(w),
            ((clip.max.y * ppp).ceil() as usize).min(h),
        );
        for tri in mesh.indices.chunks_exact(3) {
            let v = [
                mesh.vertices[tri[0] as usize],
                mesh.vertices[tri[1] as usize],
                mesh.vertices[tri[2] as usize],
            ];
            let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * ppp, v.pos.y * ppp)).collect();
            let minx = p
                .iter()
                .map(|q| q.0)
                .fold(f32::MAX, f32::min)
                .floor()
                .max(cx0 as f32) as usize;
            let maxx = (p
                .iter()
                .map(|q| q.0)
                .fold(f32::MIN, f32::max)
                .ceil()
                .max(0.0) as usize)
                .min(cx1);
            let miny = p
                .iter()
                .map(|q| q.1)
                .fold(f32::MAX, f32::min)
                .floor()
                .max(cy0 as f32) as usize;
            let maxy = (p
                .iter()
                .map(|q| q.1)
                .fold(f32::MIN, f32::max)
                .ceil()
                .max(0.0) as usize)
                .min(cy1);
            let area =
                (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area.abs() < 1e-6 {
                continue;
            }
            for y in miny..maxy {
                for x in minx..maxx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
                    let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                        continue;
                    }
                    let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                    let vv = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                    let t = sample(tex, u, vv);
                    let col = |i: usize| {
                        let c = [v[0].color, v[1].color, v[2].color]
                            .map(|c| c.to_array()[i] as f32 / 255.0);
                        c[0] * w0 + c[1] * w1 + c[2] * w2
                    };
                    let src = [col(0) * t[0], col(1) * t[1], col(2) * t[2], col(3) * t[3]];
                    let dst = &mut buf[y * w + x];
                    for i in 0..4 {
                        dst[i] = src[i] + dst[i] * (1.0 - src[3]);
                    }
                }
            }
        }
    }
    buf.iter()
        .flat_map(|p| p.iter().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8))
        .collect()
}

static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn render(
    ctx: &egui::Context,
    textures: &mut HashMap<TextureId, Tex>,
    size: egui::Vec2,
    bg: Color32,
    mut f: impl FnMut(&mut egui::Ui),
) -> (Vec<u8>, usize, usize) {
    let ppp = 2.0;
    let mut last = None;
    for pass in 0..3 {
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size)),
            time: Some({
                let _ = pass;
                CLOCK.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as f64 * 0.5
            }),
            ..Default::default()
        };
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                native_pixels_per_point: Some(ppp),
                ..Default::default()
            },
        );
        let mut out = ctx.run_ui(raw, |ui| f(ui));
        apply(textures, &out.textures_delta);
        out.textures_delta.clear();
        last = Some(out);
        std::thread::sleep(std::time::Duration::from_millis(260));
    }
    let out = last.expect("至少渲染一遍");
    let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
    let (w, h) = ((size.x * ppp) as usize, (size.y * ppp) as usize);
    (rasterize(&prims, textures, ppp, w, h, bg), w, h)
}

fn save(dir: &std::path::Path, name: &str, data: &(Vec<u8>, usize, usize)) {
    let f = std::fs::File::create(dir.join(format!("{name}.png"))).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), data.1 as u32, data.2 as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("header")
        .write_image_data(&data.0)
        .expect("data");
}

fn main() {
    let dir: PathBuf = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| "/tmp/snap".into());
    let only = std::env::args().nth(2);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let (bus, _rx) = Bus::new();
    let mut state =
        AppState::new(Store::open_in_memory().expect("store"), bus, None).expect("state");
    state.seed_demo();
    state.settings.morning_brief = true;
    state.ensure_morning_brief();

    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::install_style(&ctx);
    let mut textures: HashMap<TextureId, Tex> = HashMap::new();

    let phases: Vec<DayPhase> = match only.as_deref() {
        Some("all") => DayPhase::ALL.to_vec(),
        _ => vec![DayPhase::Day],
    };
    for phase in phases {
        let pal = Palette::of(phase);
        theme::set_palette(pal);
        theme::apply_visuals(&ctx, &pal);
        let tag = match phase {
            DayPhase::Dawn => "dawn",
            DayPhase::Day => "day",
            DayPhase::Dusk => "dusk",
            DayPhase::Night => "night",
        };
        let size = vec2(1120.0, 700.0);
        let mut mu = MainUi::new("C:\\Users\\Jgao\\AppData\\Roaming\\Fleeting\\fleeting.db".into());
        let r = render(&ctx, &mut textures, size, pal.paper, |ui| {
            show_main(ui, &mut state, &mut mu);
        });
        save(&dir, &format!("{tag}-today"), &r);
        if phase != DayPhase::Day {
            continue;
        }
        mu.goto(Tab::All);
        save(
            &dir,
            "all",
            &render(&ctx, &mut textures, size, pal.paper, |ui| {
                show_main(ui, &mut state, &mut mu);
            }),
        );
        mu.goto(Tab::Flows);
        save(
            &dir,
            "flows",
            &render(&ctx, &mut textures, size, pal.paper, |ui| {
                show_main(ui, &mut state, &mut mu);
            }),
        );
        mu.goto(Tab::Today);
        mu.open_add();
        save(
            &dir,
            "add",
            &render(&ctx, &mut textures, size, pal.paper, |ui| {
                show_main(ui, &mut state, &mut mu);
            }),
        );
        mu.reset_to_today();
        let draft = FlowDraft::from_flow(&state.data.flows[0]);
        mu.open_flow_editor(draft);
        save(
            &dir,
            "flow-edit",
            &render(&ctx, &mut textures, size, pal.paper, |ui| {
                show_main(ui, &mut state, &mut mu);
            }),
        );
        mu.reset_to_today();
        mu.open_drawer();
        save(
            &dir,
            "settings",
            &render(&ctx, &mut textures, size, pal.paper, |ui| {
                show_main(ui, &mut state, &mut mu);
            }),
        );
        mu.reset_to_today();

        for (kind, name) in [(CardKind::Desktop, "desktop"), (CardKind::Tray, "tray")] {
            let mut win = CardWin::new(kind);
            win.content_h = 520.0;
            let sz = win.window_size() + vec2(0.0, 40.0);
            let bgc = Color32::from_rgb(0x4a, 0x70, 0x66);
            let r = render(&ctx, &mut textures, sz, bgc, |ui| {
                show_card(ui, &mut state, &mut win, 380.0);
            });
            save(&dir, name, &r);
        }
        if let Some(id) = state.data.active_tasks().first().map(|t| t.id) {
            state.advance(id);
        }
        let r = render(
            &ctx,
            &mut textures,
            toast::window_size(),
            Color32::from_rgb(0x4a, 0x70, 0x66),
            |ui| {
                show_toast(ui, &state);
            },
        );
        save(&dir, "toast", &r);
    }
    println!("已写入 {}", dir.display());
}
