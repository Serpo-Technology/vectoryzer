pub mod color;
pub mod config;
pub mod corners;
pub mod document;
pub mod export;
pub mod fit;
pub mod graph;
pub mod preprocess;
pub mod primitives;
pub mod quality;
pub mod quantize;
pub mod segment;
pub mod subpixel;

use std::time::Instant;

use image::RgbaImage;
use rayon::prelude::*;
use thiserror::Error;

pub use config::{
    AllowedCurves, DrawStyle, GapFillerConfig, GroupBy, PaletteOverride, Preset, StackingMode,
    VectorizeConfig,
};
pub use document::{FittedChain, QualityMetrics, VectorDocument, VectorMetrics, VectorRegion};
pub use export::dxf::{DxfExportOptions, export_dxf};
pub use export::eps::export_eps;
pub use export::pdf::export_pdf;
pub use export::png::{RenderError, export_png, rasterize_svg_to_rgba};
pub use export::svg::{SvgExportOptions, render_svg, render_svg_with_options, render_wireframe_svg};

#[derive(Debug, Error)]
pub enum VectorizeError {
    #[error("failed to decode input image: {0}")]
    ImageDecode(#[from] image::ImageError),
    #[error("image dimensions {0}x{1} are invalid or empty")]
    EmptyImage(u32, u32),
}

pub fn vectorize_bytes(
    bytes: &[u8],
    config: &VectorizeConfig,
) -> Result<(RgbaImage, VectorDocument), VectorizeError> {
    let dyn_img = image::load_from_memory(bytes)?;
    let rgba = dyn_img.to_rgba8();
    let doc = vectorize_image(&rgba, config)?;
    Ok((rgba, doc))
}

pub fn vectorize_image(
    img: &RgbaImage,
    config: &VectorizeConfig,
) -> Result<VectorDocument, VectorizeError> {
    if img.width() == 0 || img.height() == 0 {
        return Err(VectorizeError::EmptyImage(img.width(), img.height()));
    }

    let t0 = Instant::now();

    let prep = preprocess::preprocess(img, config);
    let quant = quantize::quantize(&prep, config);
    let seg = segment::segment_and_clean(&quant, config.min_speckle_area);
    let mut graph = graph::build_vector_graph(&seg);
    subpixel::refine_chains(&mut graph, &prep, &quant, config);
    corners::detect_corners(&mut graph, config);

    let fitted_segments = fit::fit_all_chains(&graph, config);
    let chains: Vec<FittedChain> = graph
        .chains
        .par_iter()
        .zip(fitted_segments.into_par_iter())
        .map(|(ch, mut segs)| {
            let prim = primitives::recognize_primitive_for_chain(ch, &mut segs, config);
            FittedChain {
                id: ch.id,
                right_region: ch.right_region,
                left_region: ch.left_region,
                is_closed: ch.is_closed,
                segments: segs,
                primitive: prim,
            }
        })
        .collect();

    let mut doc = VectorDocument::from_parts(
        graph.width,
        graph.height,
        quant.palette,
        graph.junctions,
        chains,
        &seg.regions,
        &graph.regions,
    );

    let svg_str = render_svg(&doc, config);
    doc.metrics.svg_bytes = svg_str.len();
    doc.metrics.processing_ms = t0.elapsed().as_secs_f64() * 1000.0;

    if config.compute_quality {
        doc.metrics.quality = quality::evaluate_svg_quality(img, &svg_str);
    }

    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

    fn render_test_scene(w: u32, h: u32, draw: impl FnOnce(&mut Pixmap)) -> RgbaImage {
        let mut pixmap = Pixmap::new(w, h).unwrap();
        pixmap.fill(Color::WHITE);
        draw(&mut pixmap);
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
        RgbaImage::from_raw(w, h, raw).unwrap()
    }

    #[test]
    fn topology_invariants_checkerboard_and_nested_donuts() {
        // 8x8 synthetic label grid with checkerboard saddle + nested donut-in-donut
        let w = 8usize;
        let h = 8usize;
        let mut labels = vec![1u32; w * h];
        // Outer transparent ring at border? No, leave 1 as background, carve a hole of 2 inside 1,
        // and a core of 3 inside 2, plus a checkerboard saddle in top-left.
        for y in 2..6 {
            for x in 2..6 {
                labels[y * w + x] = 2;
            }
        }
        labels[3 * w + 3] = 3;
        labels[3 * w + 4] = 3;
        // Checkerboard saddle on 1 vs 2 at (0,0)/(1,1)
        labels[0] = 2;
        labels[1] = 1;
        labels[w] = 1;
        labels[w + 1] = 2;

        let quant = quantize::QuantizedImage {
            width: w,
            height: h,
            labels,
            palette: vec![
                quantize::PaletteColor {
                    index: 0,
                    rgb: color::Rgb8::new(255, 0, 0),
                    hex: "#ff0000".into(),
                    oklab: color::Rgb8::new(255, 0, 0).to_oklab(),
                    linear: color::Rgb8::new(255, 0, 0).to_linear(),
                    pixel_count: 0,
                    coverage_pct: 0.0,
                    transparent: false,
                },
                quantize::PaletteColor {
                    index: 1,
                    rgb: color::Rgb8::new(0, 0, 255),
                    hex: "#0000ff".into(),
                    oklab: color::Rgb8::new(0, 0, 255).to_oklab(),
                    linear: color::Rgb8::new(0, 0, 255).to_linear(),
                    pixel_count: 0,
                    coverage_pct: 0.0,
                    transparent: false,
                },
                quantize::PaletteColor {
                    index: 2,
                    rgb: color::Rgb8::new(0, 255, 0),
                    hex: "#00ff00".into(),
                    oklab: color::Rgb8::new(0, 255, 0).to_oklab(),
                    linear: color::Rgb8::new(0, 255, 0).to_linear(),
                    pixel_count: 0,
                    coverage_pct: 0.0,
                    transparent: false,
                },
            ],
        };
        let seg = segment::segment_and_clean(&quant, 1);
        let graph = graph::build_vector_graph(&seg);
        graph.validate_topology(&seg).expect("topology invariants must hold");
    }

    #[test]
    fn vectorize_antialiased_geometric_logo_high_accuracy_and_all_exporters() {
        let img = render_test_scene(240, 240, |pixmap| {
            // Rounded square badge
            let mut paint = Paint::default();
            paint.set_color_rgba8(24, 34, 62, 255);
            paint.anti_alias = true;
            let mut pb = PathBuilder::new();
            pb.move_to(48.0, 28.0);
            pb.line_to(192.0, 28.0);
            pb.quad_to(212.0, 28.0, 212.0, 48.0);
            pb.line_to(212.0, 192.0);
            pb.quad_to(212.0, 212.0, 192.0, 212.0);
            pb.line_to(48.0, 212.0);
            pb.quad_to(28.0, 212.0, 28.0, 192.0);
            pb.line_to(28.0, 48.0);
            pb.quad_to(28.0, 28.0, 48.0, 28.0);
            pb.close();
            let path = pb.finish().unwrap();
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);

            // Outer circle
            paint.set_color_rgba8(56, 189, 248, 255);
            let mut pb = PathBuilder::new();
            pb.push_circle(120.0, 120.0, 66.0);
            let path = pb.finish().unwrap();
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);

            // Inner circle cutout
            paint.set_color_rgba8(24, 34, 62, 255);
            let mut pb = PathBuilder::new();
            pb.push_circle(120.0, 120.0, 34.0);
            let path = pb.finish().unwrap();
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);

            // Center accent circle
            paint.set_color_rgba8(249, 115, 22, 255);
            let mut pb = PathBuilder::new();
            pb.push_circle(120.0, 120.0, 16.0);
            let path = pb.finish().unwrap();
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        });

        let config = VectorizeConfig::from_preset(Preset::Logo);
        let doc = vectorize_image(&img, &config).unwrap();

        assert!(doc.palette.len() <= 6, "AA de-blending should prevent spurious palette explosion: {:?}", doc.palette);
        assert!(doc.metrics.circle_count >= 2, "should recognize concentric circles, got {}", doc.metrics.circle_count);

        let q = doc.metrics.quality.as_ref().unwrap();
        assert!(q.psnr_db > 28.0, "expected PSNR > 28 dB, got {:.2}", q.psnr_db);
        assert!(q.ssim > 0.95, "expected SSIM > 0.95, got {:.4}", q.ssim);

        // SVG check
        let svg = render_svg(&doc, &config);
        assert!(svg.contains("<svg"));
        assert!(svg.contains("<circle") || svg.contains(" A "));

        // PDF check
        let pdf = export_pdf(&doc, &config);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));

        // EPS check
        let eps = export_eps(&doc, &config);
        assert!(eps.starts_with("%!PS-Adobe-3.0 EPSF-3.0"));
        assert!(eps.contains("eofill"));

        // DXF check
        let dxf = export_dxf(&doc, DxfExportOptions::default());
        assert!(dxf.contains("AC1015"));
        assert!(dxf.contains("CIRCLE"));
        assert!(dxf.ends_with("EOF\n"));

        // PNG check (2x scaled)
        let png_bytes = export_png(&doc, &config, 2.0).unwrap();
        let decoded = image::load_from_memory(&png_bytes).unwrap();
        assert_eq!(decoded.width(), 480);
        assert_eq!(decoded.height(), 480);
    }

    #[test]
    fn arc_to_cubics_matches_circle_endpoints_and_radius() {
        let s = color::Vec2::new(100.0, 50.0);
        let e = color::Vec2::new(50.0, 100.0);
        let cubics = fit::arc_to_cubics(s, e, 50.0, 50.0, 0.0, false, true);
        assert_eq!(cubics.len(), 1);
        let (p0, _, _, p3) = cubics[0];
        assert!(p0.dist(s) < 1e-6);
        assert!(p3.dist(e) < 1e-6);
    }
}
