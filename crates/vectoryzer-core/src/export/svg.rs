use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::color::Vec2;
use crate::config::{DrawStyle, GroupBy, StackingMode, VectorizeConfig};
use crate::document::{VectorDocument, VectorRegion};
use crate::fit::Segment;
use crate::graph::{ChainDir, HalfChainRef};
use crate::primitives::GeometricPrimitive;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct SvgExportOptions {
    pub precision: u8,
    pub native_primitives: bool,
    pub include_xml_header: bool,
}

impl Default for SvgExportOptions {
    fn default() -> Self {
        Self {
            precision: 2,
            native_primitives: true,
            include_xml_header: true,
        }
    }
}

pub fn render_svg(doc: &VectorDocument, config: &VectorizeConfig) -> String {
    let opts = SvgExportOptions {
        precision: config.coord_precision,
        native_primitives: config.fit_primitives,
        include_xml_header: true,
    };
    render_svg_with_options(doc, config, opts)
}

pub fn render_svg_with_options(
    doc: &VectorDocument,
    config: &VectorizeConfig,
    opts: SvgExportOptions,
) -> String {
    let prec = opts.precision.min(5) as usize;
    let mut svg = String::with_capacity(doc.chains.len() * 64 + 512);

    if opts.include_xml_header {
        svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    }
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">",
        doc.width, doc.height, doc.width, doc.height
    );

    match config.draw_style {
        DrawStyle::FillShapes => render_fill_shapes(doc, config, opts, prec, &mut svg),
        DrawStyle::StrokeOutlines => render_stroke_outlines(doc, prec, &mut svg),
        DrawStyle::StrokeEdges => render_stroke_edges(doc, prec, &mut svg),
    }

    svg.push_str("</svg>\n");
    svg
}

fn render_fill_shapes(
    doc: &VectorDocument,
    config: &VectorizeConfig,
    opts: SvgExportOptions,
    prec: usize,
    svg: &mut String,
) {
    // Under-drawn gap filler ONLY on internal shared boundaries (right_region > 0 && left_region > 0)
    // so outer silhouette against transparency is never bloated.
    if config.gap_filler.enabled && config.gap_filler.stroke_width > 0.0 {
        let sw = fmt_num(config.gap_filler.stroke_width as f64, prec);
        let _ = writeln!(
            svg,
            "  <g id=\"gap-filler\" fill=\"none\" stroke-width=\"{sw}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">"
        );
        for chain in &doc.chains {
            if chain.right_region > 0 && chain.left_region > 0 && !chain.segments.is_empty() {
                let hex = &doc.regions[(chain.right_region - 1) as usize].hex;
                let d = segments_to_path_d(&chain.segments, false, prec);
                let _ = writeln!(svg, "    <path d=\"{d}\" stroke=\"{hex}\"/>");
            }
        }
        svg.push_str("  </g>\n");
    }

    let ordered_regions = ordered_region_indices(doc, config.stacking_mode);

    match config.group_by {
        GroupBy::Color => {
            let mut by_palette: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for r_idx in ordered_regions {
                by_palette
                    .entry(doc.regions[r_idx].palette_index)
                    .or_default()
                    .push(r_idx);
            }
            for (p_idx, r_indices) in by_palette {
                let hex = &doc.regions[r_indices[0]].hex;
                let _ = writeln!(svg, "  <g id=\"color-{p_idx}\" fill=\"{hex}\">");
                for r_idx in r_indices {
                    emit_region_fill(doc, &doc.regions[r_idx], config.stacking_mode, opts, prec, false, "    ", svg);
                }
                svg.push_str("  </g>\n");
            }
        }
        GroupBy::Layer => {
            let mut by_depth: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for r_idx in ordered_regions {
                by_depth
                    .entry(doc.regions[r_idx].containment_depth)
                    .or_default()
                    .push(r_idx);
            }
            for (depth, r_indices) in by_depth {
                let _ = writeln!(svg, "  <g id=\"layer-{depth}\">");
                for r_idx in r_indices {
                    emit_region_fill(doc, &doc.regions[r_idx], config.stacking_mode, opts, prec, true, "    ", svg);
                }
                svg.push_str("  </g>\n");
            }
        }
        GroupBy::None => {
            for r_idx in ordered_regions {
                emit_region_fill(doc, &doc.regions[r_idx], config.stacking_mode, opts, prec, true, "  ", svg);
            }
        }
    }
}

fn ordered_region_indices(doc: &VectorDocument, stacking: StackingMode) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..doc.regions.len()).collect();
    if stacking == StackingMode::Stacked {
        indices.sort_by_key(|&i| (doc.regions[i].containment_depth, doc.regions[i].id));
    }
    indices
}

#[allow(clippy::too_many_arguments)]
fn emit_region_fill(
    doc: &VectorDocument,
    region: &VectorRegion,
    stacking: StackingMode,
    opts: SvgExportOptions,
    prec: usize,
    include_fill: bool,
    indent: &str,
    svg: &mut String,
) {
    let visible_holes: Vec<&Vec<HalfChainRef>> = match stacking {
        StackingMode::Cutout => region.holes.iter().collect(),
        StackingMode::Stacked => region
            .holes
            .iter()
            .filter(|h| hole_borders_transparent(doc, h))
            .collect(),
    };

    let fill_attr = if include_fill {
        format!(" fill=\"{}\"", region.hex)
    } else {
        String::new()
    };

    // Emit native <circle>, <ellipse>, or <rect> when region has no holes and 1 primitive chain
    if opts.native_primitives && visible_holes.is_empty() && region.outer.len() == 1 {
        let hc = region.outer[0];
        if let Some(prim) = &doc.chains[hc.chain_id].primitive {
            match *prim {
                GeometricPrimitive::Circle { center, radius, .. } => {
                    let _ = writeln!(
                        svg,
                        "{indent}<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{fill_attr}/>",
                        fmt_num(center.x, prec),
                        fmt_num(center.y, prec),
                        fmt_num(radius, prec),
                    );
                    return;
                }
                GeometricPrimitive::Ellipse {
                    center,
                    rx,
                    ry,
                    rotation_deg,
                    ..
                } => {
                    let tf = if rotation_deg.abs() > 0.05 {
                        format!(
                            " transform=\"rotate({} {} {})\"",
                            fmt_num(rotation_deg, prec),
                            fmt_num(center.x, prec),
                            fmt_num(center.y, prec)
                        )
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        svg,
                        "{indent}<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"{tf}{fill_attr}/>",
                        fmt_num(center.x, prec),
                        fmt_num(center.y, prec),
                        fmt_num(rx, prec),
                        fmt_num(ry, prec),
                    );
                    return;
                }
                GeometricPrimitive::RoundedRect {
                    center,
                    width,
                    height,
                    rotation_deg,
                    corner_radius,
                    ..
                } => {
                    let x = center.x - width * 0.5;
                    let y = center.y - height * 0.5;
                    let r_attr = if corner_radius >= 0.5 {
                        format!(" rx=\"{}\" ry=\"{}\"", fmt_num(corner_radius, prec), fmt_num(corner_radius, prec))
                    } else {
                        String::new()
                    };
                    let tf = if rotation_deg.abs() > 0.05 {
                        format!(
                            " transform=\"rotate({} {} {})\"",
                            fmt_num(rotation_deg, prec),
                            fmt_num(center.x, prec),
                            fmt_num(center.y, prec)
                        )
                    } else {
                        String::new()
                    };
                    let _ = writeln!(
                        svg,
                        "{indent}<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{r_attr}{tf}{fill_attr}/>",
                        fmt_num(x, prec),
                        fmt_num(y, prec),
                        fmt_num(width, prec),
                        fmt_num(height, prec),
                    );
                    return;
                }
            }
        }
    }

    let mut d = String::new();
    let outer_segs = doc.expand_loop_segments(&region.outer);
    if outer_segs.is_empty() {
        return;
    }
    d.push_str(&segments_to_path_d(&outer_segs, true, prec));

    for hole in &visible_holes {
        let hole_segs = doc.expand_loop_segments(hole);
        if !hole_segs.is_empty() {
            d.push(' ');
            d.push_str(&segments_to_path_d(&hole_segs, true, prec));
        }
    }

    let rule_attr = if !visible_holes.is_empty() {
        " fill-rule=\"evenodd\""
    } else {
        ""
    };
    let _ = writeln!(svg, "{indent}<path d=\"{d}\"{fill_attr}{rule_attr}/>");
}

#[inline]
fn hole_borders_transparent(doc: &VectorDocument, hole: &[HalfChainRef]) -> bool {
    hole.iter().any(|hc| {
        let ch = &doc.chains[hc.chain_id];
        match hc.dir {
            ChainDir::Forward => ch.left_region == 0,
            ChainDir::Reverse => ch.right_region == 0,
        }
    })
}

fn render_stroke_outlines(doc: &VectorDocument, prec: usize, svg: &mut String) {
    svg.push_str("  <g fill=\"none\" stroke-width=\"1\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for region in &doc.regions {
        let mut d = segments_to_path_d(&doc.expand_loop_segments(&region.outer), true, prec);
        for hole in &region.holes {
            d.push(' ');
            d.push_str(&segments_to_path_d(&doc.expand_loop_segments(hole), true, prec));
        }
        let _ = writeln!(svg, "    <path d=\"{d}\" stroke=\"{}\"/>", region.hex);
    }
    svg.push_str("  </g>\n");
}

fn render_stroke_edges(doc: &VectorDocument, prec: usize, svg: &mut String) {
    svg.push_str("  <g fill=\"none\" stroke-width=\"1\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for chain in &doc.chains {
        if chain.segments.is_empty() {
            continue;
        }
        let color_rid = if chain.right_region > 0 {
            chain.right_region
        } else {
            chain.left_region
        };
        let hex = if color_rid > 0 {
            doc.regions[(color_rid - 1) as usize].hex.as_str()
        } else {
            "#000000"
        };
        let d = segments_to_path_d(&chain.segments, chain.is_closed, prec);
        let _ = writeln!(svg, "    <path d=\"{d}\" stroke=\"{hex}\"/>");
    }
    svg.push_str("  </g>\n");
}

/// Renders an interactive Vector Graph wireframe inspection SVG showing shared chains & junctions.
pub fn render_wireframe_svg(doc: &VectorDocument, prec: u8) -> String {
    let prec = prec.min(4) as usize;
    let mut svg = String::with_capacity(doc.chains.len() * 64 + 512);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">",
        doc.width, doc.height, doc.width, doc.height
    );

    // Subtle filled backdrop at low opacity so edges stand out
    svg.push_str("  <g opacity=\"0.22\">\n");
    for region in &doc.regions {
        let mut d = segments_to_path_d(&doc.expand_loop_segments(&region.outer), true, prec);
        for hole in &region.holes {
            d.push(' ');
            d.push_str(&segments_to_path_d(&doc.expand_loop_segments(hole), true, prec));
        }
        let _ = writeln!(
            svg,
            "    <path d=\"{d}\" fill=\"{}\" fill-rule=\"evenodd\"/>",
            region.hex
        );
    }
    svg.push_str("  </g>\n");

    let stroke_w = ((doc.width.max(doc.height) as f64) * 0.0028).clamp(0.45, 2.2);
    let sw = fmt_num(stroke_w, 2);

    // Unique shared chains
    let _ = writeln!(
        svg,
        "  <g id=\"chains\" fill=\"none\" stroke-width=\"{sw}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">"
    );
    for chain in &doc.chains {
        if chain.segments.is_empty() {
            continue;
        }
        let stroke = if chain.primitive.is_some() {
            "#34d399"
        } else if chain.right_region > 0 && chain.left_region > 0 {
            "#38bdf8"
        } else {
            "#f472b6"
        };
        let d = segments_to_path_d(&chain.segments, chain.is_closed, prec);
        let _ = writeln!(svg, "    <path d=\"{d}\" stroke=\"{stroke}\"/>");
    }
    svg.push_str("  </g>\n");

    // Pinned junctions
    let jr = fmt_num((stroke_w * 1.65).clamp(0.8, 3.6), 2);
    svg.push_str("  <g id=\"junctions\" fill=\"#fbbf24\" stroke=\"#0f172a\" stroke-width=\"0.3\">\n");
    for j in &doc.junctions {
        let _ = writeln!(
            svg,
            "    <circle cx=\"{}\" cy=\"{}\" r=\"{jr}\"/>",
            fmt_num(j.x, prec),
            fmt_num(j.y, prec)
        );
    }
    svg.push_str("  </g>\n</svg>\n");
    svg
}

pub fn segments_to_path_d(segments: &[Segment], closed: bool, prec: usize) -> String {
    if segments.is_empty() {
        return String::new();
    }
    let mut d = String::with_capacity(segments.len() * 28);
    let first = segments[0].start_point();
    let _ = write!(d, "M {} {}", fmt_num(first.x, prec), fmt_num(first.y, prec));

    for seg in segments {
        match *seg {
            Segment::Line { p1, .. } => {
                let _ = write!(d, " L {} {}", fmt_num(p1.x, prec), fmt_num(p1.y, prec));
            }
            Segment::Quad { c, p1, .. } => {
                let _ = write!(
                    d,
                    " Q {} {} {} {}",
                    fmt_num(c.x, prec),
                    fmt_num(c.y, prec),
                    fmt_num(p1.x, prec),
                    fmt_num(p1.y, prec)
                );
            }
            Segment::Cubic { c1, c2, p3, .. } => {
                let _ = write!(
                    d,
                    " C {} {} {} {} {} {}",
                    fmt_num(c1.x, prec),
                    fmt_num(c1.y, prec),
                    fmt_num(c2.x, prec),
                    fmt_num(c2.y, prec),
                    fmt_num(p3.x, prec),
                    fmt_num(p3.y, prec)
                );
            }
            Segment::Arc {
                end,
                rx,
                ry,
                x_rot_deg,
                large_arc,
                sweep,
                ..
            } => {
                let _ = write!(
                    d,
                    " A {} {} {} {} {} {} {}",
                    fmt_num(rx, prec),
                    fmt_num(ry, prec),
                    fmt_num(x_rot_deg, prec),
                    if large_arc { 1 } else { 0 },
                    if sweep { 1 } else { 0 },
                    fmt_num(end.x, prec),
                    fmt_num(end.y, prec)
                );
            }
        }
    }

    if closed {
        d.push_str(" Z");
    }
    d
}

#[inline]
pub fn fmt_num(v: f64, prec: usize) -> String {
    let val = if v.abs() < 1e-6 { 0.0 } else { v };
    let mut s = format!("{val:.prec$}");
    if prec > 0 && s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

#[allow(dead_code)]
fn _unused_vec2_marker(_: Vec2) {}
