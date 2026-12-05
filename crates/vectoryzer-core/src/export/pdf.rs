use std::fmt::Write as _;
use std::io::Write as _;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::color::Vec2;
use crate::config::{DrawStyle, VectorizeConfig};
use crate::document::VectorDocument;
use crate::fit::Segment;

pub fn export_pdf(doc: &VectorDocument, config: &VectorizeConfig) -> Vec<u8> {
    let w = doc.width as f64;
    let h = doc.height as f64;
    let mut stream = String::with_capacity(doc.chains.len() * 80 + 256);

    let map_pt = |p: Vec2| -> (f64, f64) { (p.x, h - p.y) };

    match config.draw_style {
        DrawStyle::FillShapes => {
            if config.gap_filler.enabled && config.gap_filler.stroke_width > 0.0 {
                let _ = writeln!(stream, "1 J 1 j {:.3} w", config.gap_filler.stroke_width);
                for chain in &doc.chains {
                    if chain.right_region > 0 && chain.left_region > 0 && !chain.segments.is_empty() {
                        let c = doc.regions[(chain.right_region - 1) as usize].color;
                        let _ = writeln!(
                            stream,
                            "{:.4} {:.4} {:.4} RG",
                            c.r as f64 / 255.0,
                            c.g as f64 / 255.0,
                            c.b as f64 / 255.0
                        );
                        write_segments_pdf(&chain.segments, false, &map_pt, &mut stream);
                        stream.push_str("S\n");
                    }
                }
            }

            for region in &doc.regions {
                let _ = writeln!(
                    stream,
                    "{:.4} {:.4} {:.4} rg",
                    region.color.r as f64 / 255.0,
                    region.color.g as f64 / 255.0,
                    region.color.b as f64 / 255.0
                );
                let outer = doc.expand_loop_segments(&region.outer);
                if outer.is_empty() {
                    continue;
                }
                write_segments_pdf(&outer, true, &map_pt, &mut stream);
                for hole in &region.holes {
                    let hsegs = doc.expand_loop_segments(hole);
                    if !hsegs.is_empty() {
                        write_segments_pdf(&hsegs, true, &map_pt, &mut stream);
                    }
                }
                stream.push_str("f*\n");
            }
        }
        DrawStyle::StrokeOutlines => {
            stream.push_str("1 J 1 j 1 w\n");
            for region in &doc.regions {
                let _ = writeln!(
                    stream,
                    "{:.4} {:.4} {:.4} RG",
                    region.color.r as f64 / 255.0,
                    region.color.g as f64 / 255.0,
                    region.color.b as f64 / 255.0
                );
                write_segments_pdf(&doc.expand_loop_segments(&region.outer), true, &map_pt, &mut stream);
                for hole in &region.holes {
                    write_segments_pdf(&doc.expand_loop_segments(hole), true, &map_pt, &mut stream);
                }
                stream.push_str("S\n");
            }
        }
        DrawStyle::StrokeEdges => {
            stream.push_str("1 J 1 j 1 w\n");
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
                        stream,
                        "{:.4} {:.4} {:.4} RG",
                        c.r as f64 / 255.0,
                        c.g as f64 / 255.0,
                        c.b as f64 / 255.0
                    );
                } else {
                    stream.push_str("0 0 0 RG\n");
                }
                write_segments_pdf(&chain.segments, chain.is_closed, &map_pt, &mut stream);
                stream.push_str("S\n");
            }
        }
    }

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = encoder.write_all(stream.as_bytes());
    let compressed = encoder.finish().unwrap_or_else(|_| stream.into_bytes());

    let mut pdf = Vec::with_capacity(compressed.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = vec![0usize; 5];

    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets[2] = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets[3] = pdf.len();
    let page_obj = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Contents 4 0 R /Resources << >> >>\nendobj\n"
    );
    pdf.extend_from_slice(page_obj.as_bytes());

    offsets[4] = pdf.len();
    let stream_header = format!(
        "4 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
        compressed.len()
    );
    pdf.extend_from_slice(stream_header.as_bytes());
    pdf.extend_from_slice(&compressed);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    let xref_pos = pdf.len();
    pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for off in &offsets[1..=4] {
        let line = format!("{off:010} 00000 n \n");
        pdf.extend_from_slice(line.as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
    );
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}

fn write_segments_pdf(
    segments: &[Segment],
    closed: bool,
    map_pt: &impl Fn(Vec2) -> (f64, f64),
    out: &mut String,
) {
    if segments.is_empty() {
        return;
    }
    let (sx, sy) = map_pt(segments[0].start_point());
    let _ = writeln!(out, "{sx:.3} {sy:.3} m");
    for seg in segments {
        match *seg {
            Segment::Line { p1, .. } => {
                let (x, y) = map_pt(p1);
                let _ = writeln!(out, "{x:.3} {y:.3} l");
            }
            Segment::Quad { .. } | Segment::Cubic { .. } | Segment::Arc { .. } => {
                for (_, c1, c2, p3) in seg.to_cubics() {
                    let (x1, y1) = map_pt(c1);
                    let (x2, y2) = map_pt(c2);
                    let (x3, y3) = map_pt(p3);
                    let _ = writeln!(out, "{x1:.3} {y1:.3} {x2:.3} {y2:.3} {x3:.3} {y3:.3} c");
                }
            }
        }
    }
    if closed {
        out.push_str("h\n");
    }
}
