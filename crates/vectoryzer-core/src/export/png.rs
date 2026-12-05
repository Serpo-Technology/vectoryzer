use image::{ImageBuffer, Rgba, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use thiserror::Error;

use crate::config::VectorizeConfig;
use crate::document::VectorDocument;
use crate::export::svg::render_svg;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("failed to parse SVG for rasterization: {0}")]
    SvgParse(String),
    #[error("invalid target dimensions {0}x{1}")]
    InvalidDimensions(u32, u32),
    #[error("failed to encode PNG: {0}")]
    PngEncode(String),
}

pub fn rasterize_svg_to_rgba(
    svg_str: &str,
    target_width: u32,
    target_height: u32,
) -> Result<RgbaImage, RenderError> {
    if target_width == 0 || target_height == 0 {
        return Err(RenderError::InvalidDimensions(target_width, target_height));
    }

    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg_str, &opt)
        .map_err(|e| RenderError::SvgParse(e.to_string()))?;

    let mut pixmap = Pixmap::new(target_width, target_height)
        .ok_or(RenderError::InvalidDimensions(target_width, target_height))?;

    let size = tree.size();
    let sx = target_width as f32 / size.width().max(1.0);
    let sy = target_height as f64 as f32 / size.height().max(1.0);
    let transform = Transform::from_scale(sx, sy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // tiny_skia stores premultiplied RGBA; convert back to straight RGBA for accurate comparison/PNG
    let mut out = Vec::with_capacity((target_width * target_height * 4) as usize);
    for px in pixmap.pixels() {
        let a = px.alpha();
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(&[px.red(), px.green(), px.blue(), 255]);
        } else {
            let af = a as f32 / 255.0;
            let r = (px.red() as f32 / af).round().clamp(0.0, 255.0) as u8;
            let g = (px.green() as f32 / af).round().clamp(0.0, 255.0) as u8;
            let b = (px.blue() as f32 / af).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[r, g, b, a]);
        }
    }

    ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(target_width, target_height, out)
        .ok_or(RenderError::InvalidDimensions(target_width, target_height))
}

pub fn export_png(
    doc: &VectorDocument,
    config: &VectorizeConfig,
    scale: f32,
) -> Result<Vec<u8>, RenderError> {
    let scale = scale.clamp(0.25, 16.0);
    let tw = ((doc.width as f32) * scale).round().max(1.0) as u32;
    let th = ((doc.height as f32) * scale).round().max(1.0) as u32;
    let svg = render_svg(doc, config);
    let rgba = rasterize_svg_to_rgba(&svg, tw, th)?;

    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    rgba.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| RenderError::PngEncode(e.to_string()))?;
    Ok(bytes)
}
