//! 品牌图标：在运行时用 SDF + 字形栅格化绘制，托盘图标可动态叠加数字角标。

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

const BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSansSC-Bold-subset.ttf");

// 品牌色：深玉绿底 + 暖纸色字 + 朱砂角标。
const BG_TOP: [f32; 3] = [
    0x2f as f32 / 255.0,
    0x6c as f32 / 255.0,
    0x5d as f32 / 255.0,
];
const BG_BOTTOM: [f32; 3] = [
    0x1c as f32 / 255.0,
    0x45 as f32 / 255.0,
    0x3b as f32 / 255.0,
];
const PAPER: [f32; 3] = [
    0xf7 as f32 / 255.0,
    0xf3 as f32 / 255.0,
    0xec as f32 / 255.0,
];
const ACCENT: [f32; 3] = [
    0xe6 as f32 / 255.0,
    0x58 as f32 / 255.0,
    0x2f as f32 / 255.0,
];

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![[0.0; 4]; w * h],
        }
    }

    fn blend(&mut self, x: usize, y: usize, rgb: [f32; 3], a: f32) {
        if a <= 0.0 || x >= self.w || y >= self.h {
            return;
        }
        let p = &mut self.px[y * self.w + x];
        let out_a = a + p[3] * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for i in 0..3 {
            p[i] = (rgb[i] * a + p[i] * p[3] * (1.0 - a)) / out_a;
        }
        p[3] = out_a;
    }

    fn rounded_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, shade: bool) {
        for y in 0..self.h {
            for x in 0..self.w {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = sd_round_rect(
                    cx,
                    cy,
                    (x0 + x1) / 2.0,
                    (y0 + y1) / 2.0,
                    (x1 - x0) / 2.0,
                    (y1 - y0) / 2.0,
                    r,
                );
                let a = (0.5 - d).clamp(0.0, 1.0);
                let t = ((cy - y0) / (y1 - y0)).clamp(0.0, 1.0);
                let rgb = if shade {
                    [
                        BG_TOP[0] + (BG_BOTTOM[0] - BG_TOP[0]) * t,
                        BG_TOP[1] + (BG_BOTTOM[1] - BG_TOP[1]) * t,
                        BG_TOP[2] + (BG_BOTTOM[2] - BG_TOP[2]) * t,
                    ]
                } else {
                    PAPER
                };
                self.blend(x, y, rgb, a);
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, rgb: [f32; 3]) {
        let (x0, x1) = (
            (cx - r - 2.0).max(0.0) as usize,
            ((cx + r + 2.0) as usize).min(self.w),
        );
        let (y0, y1) = (
            (cy - r - 2.0).max(0.0) as usize,
            ((cy + r + 2.0) as usize).min(self.h),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                self.blend(x, y, rgb, (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    /// 在中心 (cx, cy) 居中绘制文字，字高约为 `px_height`。
    fn text_centered(&mut self, text: &str, cx: f32, cy: f32, px_height: f32, rgb: [f32; 3]) {
        let Ok(font) = FontRef::try_from_slice(BOLD) else {
            return;
        };
        let scale = PxScale::from(px_height);
        let scaled = font.as_scaled(scale);
        let mut glyphs = Vec::new();
        let mut x = 0.0f32;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            let g = id.with_scale_and_position(scale, point(x, 0.0));
            x += scaled.h_advance(id);
            glyphs.push(g);
        }
        // 用实际轮廓包围盒居中，避免字形基线偏移。
        let (mut minx, mut miny, mut maxx, mut maxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let outlined: Vec<_> = glyphs
            .iter()
            .filter_map(|g| font.outline_glyph(g.clone()))
            .collect();
        for o in &outlined {
            let b = o.px_bounds();
            minx = minx.min(b.min.x);
            miny = miny.min(b.min.y);
            maxx = maxx.max(b.max.x);
            maxy = maxy.max(b.max.y);
        }
        if outlined.is_empty() {
            return;
        }
        let (ox, oy) = (cx - (minx + maxx) / 2.0, cy - (miny + maxy) / 2.0);
        for o in &outlined {
            let b = o.px_bounds();
            o.draw(|gx, gy, cov| {
                let px = (b.min.x + gx as f32 + ox).round();
                let py = (b.min.y + gy as f32 + oy).round();
                if px >= 0.0 && py >= 0.0 {
                    self.blend(px as usize, py as usize, rgb, cov);
                }
            });
        }
    }

    fn into_rgba(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for p in self.px {
            out.push((p[0].clamp(0.0, 1.0) * 255.0).round() as u8);
            out.push((p[1].clamp(0.0, 1.0) * 255.0).round() as u8);
            out.push((p[2].clamp(0.0, 1.0) * 255.0).round() as u8);
            out.push((p[3].clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        out
    }
}

fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

/// 渲染 `size`×`size` 的 RGBA 图标。`badge` 为今天未完成的流程任务数，0 不显示角标。
pub fn render(size: u32, badge: usize) -> Vec<u8> {
    let s = size as f32;
    let mut c = Canvas::new(size as usize, size as usize);
    let pad = s * 0.04;
    c.rounded_rect(pad, pad, s - pad, s - pad, s * 0.22, true);
    // 有角标时主字略微左上偏移，给角标留位。
    let (gx, gy, gh) = if badge > 0 {
        (s * 0.46, s * 0.46, s * 0.58)
    } else {
        (s * 0.5, s * 0.5, s * 0.64)
    };
    c.text_centered("流", gx, gy, gh, PAPER);
    if badge > 0 {
        let label = if badge > 9 {
            "9+".to_string()
        } else {
            badge.to_string()
        };
        let r = if badge > 9 { s * 0.30 } else { s * 0.27 };
        let (bx, by) = (s - r - s * 0.01, s - r - s * 0.01);
        c.circle(bx, by, r + s * 0.035, [1.0, 1.0, 1.0]);
        c.circle(bx, by, r, ACCENT);
        let th = if badge > 9 { r * 1.05 } else { r * 1.25 };
        c.text_centered(&label, bx, by, th, [1.0, 1.0, 1.0]);
    }
    c.into_rgba()
}

pub fn egui_icon(size: u32) -> eframe::egui::IconData {
    eframe::egui::IconData {
        rgba: render(size, 0),
        width: size,
        height: size,
    }
}
