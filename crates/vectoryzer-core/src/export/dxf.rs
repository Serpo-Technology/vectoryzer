use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::color::{Rgb8, Vec2};
use crate::document::VectorDocument;
use crate::fit::Segment;
use crate::primitives::GeometricPrimitive;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct DxfExportOptions {
    pub deduplicate_shared_edges: bool,
    pub flatten_to_polylines: bool,
    pub polyline_step_px: f64,
}

impl Default for DxfExportOptions {
    fn default() -> Self {
        Self {
            deduplicate_shared_edges: true,
            flatten_to_polylines: false,
            polyline_step_px: 0.5,
        }
    }
}

pub fn export_dxf(doc: &VectorDocument, opts: DxfExportOptions) -> String {
    let w = doc.width as f64;
    let h = doc.height as f64;
    let mut dxf = String::with_capacity(doc.chains.len() * 128 + 2048);

    // HEADER
    let _ = writeln!(
        dxf,
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n9\n$EXTMIN\n10\n0.0\n20\n0.0\n30\n0.0\n9\n$EXTMAX\n10\n{w:.4}\n20\n{h:.4}\n30\n0.0\n0\nENDSEC"
    );

    // TABLES (LAYER table)
    dxf.push_str("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n");
    let _ = writeln!(dxf, "{}", doc.palette.len() + 1);
    dxf.push_str("0\nLAYER\n2\n0\n70\n0\n62\n7\n6\nCONTINUOUS\n");
    for p in &doc.palette {
        let true_color = ((p.rgb.r as u32) << 16) | ((p.rgb.g as u32) << 8) | (p.rgb.b as u32);
        let aci = rgb_to_aci(p.rgb);
        let _ = writeln!(
            dxf,
            "0\nLAYER\n2\nCOLOR_{}\n70\n0\n62\n{aci}\n420\n{true_color}\n6\nCONTINUOUS",
            p.index
        );
    }
    dxf.push_str("0\nENDTAB\n0\nENDSEC\n");

    // ENTITIES
    dxf.push_str("0\nSECTION\n2\nENTITIES\n");

    if opts.deduplicate_shared_edges {
        for chain in &doc.chains {
            if chain.segments.is_empty() {
                continue;
            }
            let rid = if chain.right_region > 0 {
                chain.right_region
            } else {
                chain.left_region
            };
            let layer = if rid > 0 {
                format!("COLOR_{}", doc.regions[(rid - 1) as usize].palette_index)
            } else {
                "0".to_string()
            };

            if !opts.flatten_to_polylines {
                if let Some(GeometricPrimitive::Circle { center, radius, .. }) = &chain.primitive {
                    let cy = h - center.y;
                    let _ = writeln!(
                        dxf,
                        "0\nCIRCLE\n8\n{layer}\n10\n{:.4}\n20\n{cy:.4}\n30\n0.0\n40\n{radius:.4}",
                        center.x
                    );
                    continue;
                }
            }

            emit_segments_dxf(&chain.segments, chain.is_closed, &layer, h, opts, &mut dxf);
        }
    } else {
        for region in &doc.regions {
            let layer = format!("COLOR_{}", region.palette_index);
            let outer = doc.expand_loop_segments(&region.outer);
            emit_segments_dxf(&outer, true, &layer, h, opts, &mut dxf);
            for hole in &region.holes {
                let hsegs = doc.expand_loop_segments(hole);
                emit_segments_dxf(&hsegs, true, &layer, h, opts, &mut dxf);
            }
        }
    }

    dxf.push_str("0\nENDSEC\n0\nEOF\n");
    dxf
}

fn emit_segments_dxf(
    segments: &[Segment],
    closed: bool,
    layer: &str,
    h: f64,
    opts: DxfExportOptions,
    dxf: &mut String,
) {
    if segments.is_empty() {
        return;
    }

    if opts.flatten_to_polylines {
        let mut pts: Vec<Vec2> = Vec::new();
        for seg in segments {
            match *seg {
                Segment::Line { p0, .. } => pts.push(p0),
                _ => {
                    for (p0, c1, c2, p3) in seg.to_cubics() {
                        let est_len = p0.dist(c1) + c1.dist(c2) + c2.dist(p3);
                        let steps = ((est_len / opts.polyline_step_px.max(0.2)).ceil() as usize).clamp(2, 64);
                        for k in 0..steps {
                            let t = k as f64 / steps as f64;
                            let omt = 1.0 - t;
                            let q = p0
                                .scale(omt * omt * omt)
                                .add(c1.scale(3.0 * omt * omt * t))
                                .add(c2.scale(3.0 * omt * t * t))
                                .add(p3.scale(t * t * t));
                            pts.push(q);
                        }
                    }
                }
            }
        }
        if !closed {
            pts.push(segments.last().unwrap().end_point());
        }
        let _ = writeln!(
            dxf,
            "0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n{}",
            pts.len(),
            if closed { 1 } else { 0 }
        );
        for p in pts {
            let _ = writeln!(dxf, "10\n{:.4}\n20\n{:.4}", p.x, h - p.y);
        }
        return;
    }

    for seg in segments {
        match *seg {
            Segment::Line { p0, p1 } => {
                let _ = writeln!(
                    dxf,
                    "0\nLINE\n8\n{layer}\n10\n{:.4}\n20\n{:.4}\n30\n0.0\n11\n{:.4}\n21\n{:.4}\n31\n0.0",
                    p0.x,
                    h - p0.y,
                    p1.x,
                    h - p1.y
                );
            }
            Segment::Arc {
                start,
                end,
                rx,
                ry,
                large_arc,
                sweep,
                ..
            } if (rx - ry).abs() < 1e-4 => {
                if let Some((cx, cy, r, a0_deg, a1_deg)) =
                    circular_arc_dxf_params(start, end, rx, large_arc, sweep, h)
                {
                    let _ = writeln!(
                        dxf,
                        "0\nARC\n8\n{layer}\n10\n{cx:.4}\n20\n{cy:.4}\n30\n0.0\n40\n{r:.4}\n50\n{a0_deg:.4}\n51\n{a1_deg:.4}"
                    );
                } else {
                    emit_cubic_splines_dxf(seg, layer, h, dxf);
                }
            }
            _ => emit_cubic_splines_dxf(seg, layer, h, dxf),
        }
    }
}

fn emit_cubic_splines_dxf(seg: &Segment, layer: &str, h: f64, dxf: &mut String) {
    for (p0, c1, c2, p3) in seg.to_cubics() {
        let _ = writeln!(
            dxf,
            "0\nSPLINE\n8\n{layer}\n70\n8\n71\n3\n72\n8\n73\n4\n74\n0\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1"
        );
        for p in [p0, c1, c2, p3] {
            let _ = writeln!(dxf, "10\n{:.4}\n20\n{:.4}\n30\n0.0", p.x, h - p.y);
        }
    }
}

fn circular_arc_dxf_params(
    start: Vec2,
    end: Vec2,
    r: f64,
    large_arc: bool,
    sweep: bool,
    h: f64,
) -> Option<(f64, f64, f64, f64, f64)> {
    let d = end.sub(start);
    let chord = d.len();
    if chord < 1e-6 || r < 1e-6 {
        return None;
    }
    let rad = r.max(chord * 0.5);
    let mid = start.lerp(end, 0.5);
    let h_sq = (rad * rad - 0.25 * chord * chord).max(0.0);
    let offset = h_sq.sqrt();
    let perp = Vec2::new(-d.y / chord, d.x / chord);
    // In screen coords (+y down), sweep=true is CW in standard math, i.e., +perp when large_arc=false
    let sign = if large_arc != sweep { 1.0 } else { -1.0 };
    let center = mid.add(perp.scale(sign * offset));

    // Convert to Y-up coordinates
    let cy = h - center.y;
    let s_ang = ((h - start.y) - cy).atan2(start.x - center.x).to_degrees().rem_euclid(360.0);
    let e_ang = ((h - end.y) - cy).atan2(end.x - center.x).to_degrees().rem_euclid(360.0);

    // In Y-up coords, screen `sweep=true` (CW visually) runs clockwise from s_ang to e_ang,
    // which in DXF CCW convention means start_angle = e_ang, end_angle = s_ang!
    if sweep {
        Some((center.x, cy, rad, e_ang, s_ang))
    } else {
        Some((center.x, cy, rad, s_ang, e_ang))
    }
}

fn rgb_to_aci(c: Rgb8) -> u16 {
    let luma = 0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32;
    if c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) < 25 {
        if luma > 210.0 {
            return 7;
        }
        if luma > 120.0 {
            return 9;
        }
        return 8;
    }
    if c.r >= c.g && c.r >= c.b {
        if c.g > 160 && c.b < 90 { 2 } else if c.b > 160 { 6 } else { 1 }
    } else if c.g >= c.r && c.g >= c.b {
        if c.b > 160 { 4 } else { 3 }
    } else if c.r > 150 {
        6
    } else {
        5
    }
}
