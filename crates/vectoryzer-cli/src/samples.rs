use std::io::Cursor;

use image::{ImageBuffer, Rgba, RgbaImage};
use serde::Serialize;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use vectoryzer_core::Preset;

#[derive(Debug, Clone, Serialize)]
pub struct SampleInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub width: u32,
    pub height: u32,
    pub recommended_preset: Preset,
}

pub fn list_samples() -> Vec<SampleInfo> {
    vec![
        SampleInfo {
            id: "geometric-logo",
            name: "Geometric Emblem",
            description: "Concentric rings, rounded badge, sharp 4-point star & AA edges",
            width: 360,
            height: 360,
            recommended_preset: Preset::Logo,
        },
        SampleInfo {
            id: "botanical-badge",
            name: "Botanical Crest",
            description: "Smooth organic cubic Bézier leaves, petals & curved ribbon",
            width: 400,
            height: 360,
            recommended_preset: Preset::Illustration,
        },
        SampleInfo {
            id: "typography-icon",
            name: "Monogram Mark",
            description: "Crisp geometric V monogram inside hexagon with sharp cutouts",
            width: 360,
            height: 360,
            recommended_preset: Preset::Logo,
        },
        SampleInfo {
            id: "sunset-landscape",
            name: "Sunset Poster",
            description: "Multi-band sky, sun disc, layered mountain ridges & water",
            width: 480,
            height: 320,
            recommended_preset: Preset::Illustration,
        },
    ]
}

pub fn render_sample_rgba(id: &str) -> Option<RgbaImage> {
    match id {
        "geometric-logo" => Some(render_geometric_logo()),
        "botanical-badge" => Some(render_botanical_badge()),
        "typography-icon" => Some(render_typography_icon()),
        "sunset-landscape" => Some(render_sunset_landscape()),
        _ => None,
    }
}

pub fn render_sample_png(id: &str) -> Option<Vec<u8>> {
    let img = render_sample_rgba(id)?;
    let mut bytes = Vec::new();
    let mut cursor = Cursor::new(&mut bytes);
    img.write_to(&mut cursor, image::ImageFormat::Png).ok()?;
    Some(bytes)
}

fn pixmap_to_rgba(pixmap: &Pixmap) -> RgbaImage {
    let w = pixmap.width();
    let h = pixmap.height();
    let mut raw = Vec::with_capacity((w * h * 4) as usize);
    for px in pixmap.pixels() {
        let a = px.alpha();
        if a == 0 {
            raw.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            raw.extend_from_slice(&[px.red(), px.green(), px.blue(), 255]);
        } else {
            let af = a as f32 / 255.0;
            raw.extend_from_slice(&[
                (px.red() as f32 / af).round().clamp(0.0, 255.0) as u8,
                (px.green() as f32 / af).round().clamp(0.0, 255.0) as u8,
                (px.blue() as f32 / af).round().clamp(0.0, 255.0) as u8,
                a,
            ]);
        }
    }
    ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(w, h, raw).unwrap()
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish().unwrap()
}

fn render_geometric_logo() -> RgbaImage {
    let mut pixmap = Pixmap::new(360, 360).unwrap();
    pixmap.fill(Color::TRANSPARENT);

    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    // Outer rounded square badge
    paint.set_color_rgba8(15, 23, 42, 255);
    let badge = rounded_rect_path(28.0, 28.0, 304.0, 304.0, 56.0);
    pixmap.fill_path(&badge, &paint, FillRule::Winding, Transform::identity(), None);

    // Outer cyan ring
    paint.set_color_rgba8(56, 189, 248, 255);
    let mut pb = PathBuilder::new();
    pb.push_circle(180.0, 180.0, 114.0);
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Inner dark ring cutout
    paint.set_color_rgba8(15, 23, 42, 255);
    let mut pb = PathBuilder::new();
    pb.push_circle(180.0, 180.0, 78.0);
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // 4-point sharp star
    paint.set_color_rgba8(249, 115, 22, 255);
    let mut pb = PathBuilder::new();
    let cx = 180.0;
    let cy = 180.0;
    let outer = 68.0;
    let inner = 24.0;
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let rad = if i % 2 == 0 { outer } else { inner };
        let px = cx + rad * ang.cos();
        let py = cy + rad * ang.sin();
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Core jewel circle
    paint.set_color_rgba8(250, 204, 21, 255);
    let mut pb = PathBuilder::new();
    pb.push_circle(180.0, 180.0, 18.0);
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    pixmap_to_rgba(&pixmap)
}

fn render_botanical_badge() -> RgbaImage {
    let mut pixmap = Pixmap::new(400, 360).unwrap();
    pixmap.fill(Color::from_rgba8(248, 250, 252, 255));

    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    // Warm cream crest circle
    paint.set_color_rgba8(24, 58, 55, 255);
    let mut pb = PathBuilder::new();
    pb.push_circle(200.0, 175.0, 138.0);
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    paint.set_color_rgba8(244, 241, 222, 255);
    let mut pb = PathBuilder::new();
    pb.push_circle(200.0, 175.0, 122.0);
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Two symmetric curved leaves
    paint.set_color_rgba8(42, 157, 143, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(200.0, 255.0);
    pb.cubic_to(130.0, 235.0, 105.0, 155.0, 150.0, 110.0);
    pb.cubic_to(185.0, 135.0, 200.0, 195.0, 200.0, 255.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    paint.set_color_rgba8(38, 122, 114, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(200.0, 255.0);
    pb.cubic_to(270.0, 235.0, 295.0, 155.0, 250.0, 110.0);
    pb.cubic_to(215.0, 135.0, 200.0, 195.0, 200.0, 255.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Center blossom petal
    paint.set_color_rgba8(231, 111, 81, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(200.0, 210.0);
    pb.cubic_to(158.0, 165.0, 162.0, 102.0, 200.0, 74.0);
    pb.cubic_to(238.0, 102.0, 242.0, 165.0, 200.0, 210.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Curved banner ribbon at bottom
    paint.set_color_rgba8(233, 196, 106, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(72.0, 265.0);
    pb.cubic_to(150.0, 238.0, 250.0, 238.0, 328.0, 265.0);
    pb.line_to(314.0, 306.0);
    pb.cubic_to(245.0, 282.0, 155.0, 282.0, 86.0, 306.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    pixmap_to_rgba(&pixmap)
}

fn render_typography_icon() -> RgbaImage {
    let mut pixmap = Pixmap::new(360, 360).unwrap();
    pixmap.fill(Color::TRANSPARENT);

    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    // Hexagon frame
    paint.set_color_rgba8(99, 102, 241, 255);
    let mut pb = PathBuilder::new();
    for i in 0..6 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_2;
        let x = 180.0 + 148.0 * ang.cos();
        let y = 180.0 + 148.0 * ang.sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Inner hexagon cutout
    paint.set_color_rgba8(17, 24, 39, 255);
    let mut pb = PathBuilder::new();
    for i in 0..6 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_2;
        let x = 180.0 + 118.0 * ang.cos();
        let y = 180.0 + 118.0 * ang.sin();
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Bold geometric V monogram
    paint.set_color_rgba8(248, 250, 252, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(110.0, 118.0);
    pb.line_to(148.0, 118.0);
    pb.line_to(180.0, 206.0);
    pb.line_to(212.0, 118.0);
    pb.line_to(250.0, 118.0);
    pb.line_to(196.0, 256.0);
    pb.line_to(164.0, 256.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Accent bar
    paint.set_color_rgba8(16, 185, 129, 255);
    let stroke = Stroke {
        width: 12.0,
        ..Stroke::default()
    };
    let mut pb = PathBuilder::new();
    pb.move_to(138.0, 272.0);
    pb.line_to(222.0, 272.0);
    pixmap.stroke_path(&pb.finish().unwrap(), &paint, &stroke, Transform::identity(), None);

    pixmap_to_rgba(&pixmap)
}

fn render_sunset_landscape() -> RgbaImage {
    let mut pixmap = Pixmap::new(480, 320).unwrap();
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };

    // Sky color bands
    let sky_bands: &[(f32, f32, [u8; 3])] = &[
        (0.0, 64.0, [30, 27, 75]),
        (64.0, 64.0, [88, 28, 135]),
        (128.0, 52.0, [190, 24, 93]),
        (180.0, 50.0, [249, 115, 22]),
    ];
    for &(y, h, rgb) in sky_bands {
        paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
        let mut pb = PathBuilder::new();
        pb.push_rect(tiny_skia::Rect::from_xywh(0.0, y, 480.0, h).unwrap());
        pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);
    }

    // Setting sun
    paint.set_color_rgba8(253, 224, 71, 255);
    let mut pb = PathBuilder::new();
    pb.push_circle(240.0, 178.0, 52.0);
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Distant mountain range
    paint.set_color_rgba8(76, 29, 149, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 230.0);
    pb.line_to(0.0, 185.0);
    pb.line_to(82.0, 142.0);
    pb.line_to(165.0, 182.0);
    pb.line_to(255.0, 136.0);
    pb.line_to(355.0, 180.0);
    pb.line_to(430.0, 148.0);
    pb.line_to(480.0, 176.0);
    pb.line_to(480.0, 230.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Foreground mountain silhouette
    paint.set_color_rgba8(30, 27, 75, 255);
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 230.0);
    pb.line_to(0.0, 202.0);
    pb.line_to(125.0, 165.0);
    pb.line_to(220.0, 212.0);
    pb.line_to(338.0, 160.0);
    pb.line_to(480.0, 206.0);
    pb.line_to(480.0, 230.0);
    pb.close();
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Water lake
    paint.set_color_rgba8(15, 23, 42, 255);
    let mut pb = PathBuilder::new();
    pb.push_rect(tiny_skia::Rect::from_xywh(0.0, 230.0, 480.0, 90.0).unwrap());
    pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);

    // Sun reflection bands on water
    paint.set_color_rgba8(251, 146, 60, 255);
    for &(y, w, h) in &[(242.0, 92.0, 7.0), (258.0, 68.0, 6.0), (274.0, 44.0, 5.0)] {
        let mut pb = PathBuilder::new();
        pb.push_rect(tiny_skia::Rect::from_xywh(240.0 - w * 0.5, y, w, h).unwrap());
        pixmap.fill_path(&pb.finish().unwrap(), &paint, FillRule::Winding, Transform::identity(), None);
    }

    pixmap_to_rgba(&pixmap)
}
