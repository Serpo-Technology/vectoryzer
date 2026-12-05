use std::fmt::Write as _;

use crate::color::Vec2;
use crate::config::{DrawStyle, VectorizeConfig};
use crate::document::VectorDocument;
use crate::fit::Segment;

pub fn export_eps(doc: &VectorDocument, config: &VectorizeConfig) -> String {
    let w = doc.width;
    let h = doc.height;
    let h_f = h as f64;
    let mut eps = String::with_capacity(doc.chains.len() * 80 + 512);

    let _ = writeln!(eps, "%!PS-Adobe-3.0 EPSF-3.0");
    let _ = writeln!(eps, "%%Creator: Vectoryzer");
    let _ = writeln!(eps, "%%BoundingBox: 0 0 {w} {h}");
    let _ = writeln!(eps, "%%HiResBoundingBox: 0.00 0.00 {w}.00 {h}.00");
    let _ = writeln!(eps, "%%EndComments");

    let map_pt = |p: Vec2| -> (f64, f64) { (p.x, h_f - p.y) };

    match config.draw_style {
        DrawStyle::FillShapes => {
            if config.gap_filler.enabled && config.gap_filler.stroke_width > 0.0 {
                let _ = writeln!(
                    eps,
                    "1 setlinecap 1 setlinejoin {:.3} setlinewidth",
                    config.gap_filler.stroke_width
                );
                for chain in &doc.chains {
                    if chain.right_region > 0 && chain.left_region > 0 && !chain.segments.is_empty() {
                        let c = doc.regions[(chain.right_region - 1) as usize].color;
                        let _ = writeln!(
                            eps,
                            "{:.4} {:.4} {:.4} setrgbcolor",
                            c.r as f64 / 255.0,
                            c.g as f64 / 255.0,
                            c.b as f64 / 255.0
                        );
                        eps.push_str("newpath\n");
                        write_segments_eps(&chain.segments, false, &map_pt, &mut eps);
                        eps.push_str("stroke\n");
                    }
                }
            }

            for region in &doc.regions {
                let _ = writeln!(
                    eps,
                    "{:.4} {:.4} {:.4} setrgbcolor",
                    region.color.r as f64 / 255.0,
                    region.color.g as f64 / 255.0,
                    region.color.b as f64 / 255.0
                );
                let outer = doc.expand_loop_segments(&region.outer);
                if outer.is_empty() {
                    continue;
                }
                eps.push_str("newpath\n");
                write_segments_eps(&outer, true, &map_pt, &mut eps);
                for hole in &region.holes {
                    let hsegs = doc.expand_loop_segments(hole);
                    if !hsegs.is_empty() {
                        write_segments_eps(&hsegs, true, &map_pt, &mut eps);
                    }
                }
                eps.push_str("eofill\n");
            }
        }
        DrawStyle::StrokeOutlines => {
            eps.push_str("1 setlinecap 1 setlinejoin 1 setlinewidth\n");
            for region in &doc.regions {
                let _ = writeln!(
                    eps,
                    "{:.4} {:.4} {:.4} setrgbcolor",
                    region.color.r as f64 / 255.0,
                    region.color.g as f64 / 255.0,
                    region.color.b as f64 / 255.0
                );
                eps.push_str("newpath\n");
                write_segments_eps(&doc.expand_loop_segments(&region.outer), true, &map_pt, &mut eps);
                for hole in &region.holes {
                    write_segments_eps(&doc.expand_loop_segments(hole), true, &map_pt, &mut eps);
                }
                eps.push_str("stroke\n");
            }
        }
        DrawStyle::StrokeEdges => {
            eps.push_str("1 setlinecap 1 setlinejoin 1 setlinewidth\n");
            for chain in &doc.chains {
                if chain.segments.is_empty() {
                    continue;
                }
                let rid = if chain.right_region > 0 {
                    chain.right_region
                } else {
                    chain.left_region
                };
                if rid > 0 {
                    let c = doc.regions[(rid - 1) as usize].color;
                    let _ = writeln!(
                        eps,
                        "{:.4} {:.4} {:.4} setrgbcolor",
                        c.r as f64 / 255.0,
                        c.g as f64 / 255.0,
                        c.b as f64 / 255.0
                    );
                } else {
                    eps.push_str("0 0 0 setrgbcolor\n");
                }
                eps.push_str("newpath\n");
                write_segments_eps(&chain.segments, chain.is_closed, &map_pt, &mut eps);
                eps.push_str("stroke\n");
            }
        }
    }

    eps.push_str("showpage\n%%EOF\n");
    eps
}

fn write_segments_eps(
    segments: &[Segment],
    closed: bool,
    map_pt: &impl Fn(Vec2) -> (f64, f64),
    out: &mut String,
) {
    if segments.is_empty() {
        return;
    }
    let (sx, sy) = map_pt(segments[0].start_point());
    let _ = writeln!(out, "{sx:.3} {sy:.3} moveto");
    for seg in segments {
        match *seg {
            Segment::Line { p1, .. } => {
                let (x, y) = map_pt(p1);
                let _ = writeln!(out, "{x:.3} {y:.3} lineto");
            }
            Segment::Quad { .. } | Segment::Cubic { .. } | Segment::Arc { .. } => {
                for (_, c1, c2, p3) in seg.to_cubics() {
                    let (x1, y1) = map_pt(c1);
                    let (x2, y2) = map_pt(c2);
                    let (x3, y3) = map_pt(p3);
                    let _ = writeln!(
                        out,
                        "{x1:.3} {y1:.3} {x2:.3} {y2:.3} {x3:.3} {y3:.3} curveto"
                    );
                }
            }
        }
    }
    if closed {
        out.push_str("closepath\n");
    }
}
