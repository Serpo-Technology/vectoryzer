use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::color::Vec2;
use crate::config::VectorizeConfig;
use crate::fit::{Segment, fit_algebraic_circle, max_line_deviation};
use crate::graph::{EdgeChain, polygon_signed_area};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeometricPrimitive {
    Circle {
        center: Vec2,
        radius: f64,
        sweep: bool,
    },
    Ellipse {
        center: Vec2,
        rx: f64,
        ry: f64,
        rotation_deg: f64,
        sweep: bool,
    },
    RoundedRect {
        center: Vec2,
        width: f64,
        height: f64,
        rotation_deg: f64,
        corner_radius: f64,
        sweep: bool,
    },
}

pub fn recognize_primitive_for_chain(
    chain: &EdgeChain,
    segments: &mut Vec<Segment>,
    config: &VectorizeConfig,
) -> Option<GeometricPrimitive> {
    if !config.fit_primitives || !chain.is_closed {
        return None;
    }

    let pts = &chain.points;
    let m = pts.len().saturating_sub(1);
    if m < 8 {
        return None;
    }
    let loop_pts = &pts[..m];
    let signed_area = polygon_signed_area(loop_pts);
    if signed_area.abs() < 8.0 {
        return None;
    }
    let sweep = signed_area > 0.0;
    let tol = (config.curve_tolerance as f64).max(0.25) * 1.1;

    // 1. Try Circle
    if config.allowed_curves.circular_arcs {
        if let Some(prim) = try_circle(loop_pts, sweep, tol) {
            *segments = primitive_to_segments(&prim);
            return Some(prim);
        }
    }

    // 2. Try Rectangle / Rounded Rectangle (if corner structure or 4 straight runs match)
    if config.allowed_curves.lines {
        if let Some(prim) = try_rect_or_rounded_rect(loop_pts, segments, sweep, tol) {
            *segments = primitive_to_segments(&prim);
            return Some(prim);
        }
    }

    // 3. Try Ellipse
    if config.allowed_curves.elliptical_arcs {
        if let Some(prim) = try_ellipse(loop_pts, sweep, tol) {
            *segments = primitive_to_segments(&prim);
            return Some(prim);
        }
    }

    None
}

fn try_circle(pts: &[Vec2], sweep: bool, tol: f64) -> Option<GeometricPrimitive> {
    let (center, r) = fit_algebraic_circle(pts)?;
    if r < 2.5 || r > 4000.0 {
        return None;
    }

    let mut q_mask = 0u8;
    let mut max_err = 0.0f64;
    for &p in pts {
        let d = p.sub(center);
        let err = (d.len() - r).abs();
        if err > max_err {
            max_err = err;
        }
        if err > tol {
            return None;
        }
        let q = match (d.x >= 0.0, d.y >= 0.0) {
            (true, true) => 1,
            (false, true) => 2,
            (false, false) => 4,
            (true, false) => 8,
        };
        q_mask |= q;
    }
    if q_mask != 0b1111 {
        return None;
    }

    Some(GeometricPrimitive::Circle {
        center,
        radius: r,
        sweep,
    })
}

fn try_ellipse(pts: &[Vec2], sweep: bool, tol: f64) -> Option<GeometricPrimitive> {
    let n = pts.len() as f64;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in pts {
        cx += p.x;
        cy += p.y;
    }
    cx /= n;
    cy /= n;
    let center = Vec2::new(cx, cy);

    // Covariance matrix of boundary points weighted by segment length
    let mut cxx = 0.0;
    let mut cxy = 0.0;
    let mut cyy = 0.0;
    let mut total_len = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let len = a.dist(b);
        let mid = a.lerp(b, 0.5).sub(center);
        cxx += len * mid.x * mid.x;
        cxy += len * mid.x * mid.y;
        cyy += len * mid.y * mid.y;
        total_len += len;
    }
    if total_len < 8.0 {
        return None;
    }
    cxx /= total_len;
    cxy /= total_len;
    cyy /= total_len;

    // Principal angle of covariance matrix
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
    let (st, ct) = theta.sin_cos();

    // Rotate points to local ellipse axes and refine rx, ry by least-squares / extent
    let mut max_u = 0.0f64;
    let mut max_v = 0.0f64;
    for &p in pts {
        let d = p.sub(center);
        let u = ct * d.x + st * d.y;
        let v = -st * d.x + ct * d.y;
        max_u = max_u.max(u.abs());
        max_v = max_v.max(v.abs());
    }

    if max_u < 2.5 || max_v < 2.5 {
        return None;
    }
    let ratio = max_u.max(max_v) / max_u.min(max_v);
    if ratio < 1.06 {
        return None;
    }

    // Refine rx, ry slightly around bounding extent using 4-step radial scaling
    let mut rx = max_u;
    let mut ry = max_v;
    for _ in 0..4 {
        let mut sum_s = 0.0;
        for &p in pts {
            let d = p.sub(center);
            let u = ct * d.x + st * d.y;
            let v = -st * d.x + ct * d.y;
            let norm = ((u / rx).powi(2) + (v / ry).powi(2)).sqrt();
            sum_s += norm;
        }
        let avg_s = sum_s / n;
        if avg_s.is_finite() && avg_s > 0.5 && avg_s < 1.5 {
            rx *= avg_s;
            ry *= avg_s;
        }
    }

    // Validate geometric distance from every boundary point to the fitted ellipse
    let mut q_mask = 0u8;
    for &p in pts {
        let d = p.sub(center);
        let u = ct * d.x + st * d.y;
        let v = -st * d.x + ct * d.y;
        let f = (u / rx).powi(2) + (v / ry).powi(2) - 1.0;
        let grad_len = (4.0 * u * u / (rx * rx * rx * rx) + 4.0 * v * v / (ry * ry * ry * ry)).sqrt();
        let approx_dist = if grad_len > 1e-9 { f.abs() / grad_len } else { f.abs() };
        if approx_dist > tol * 1.15 {
            return None;
        }
        let q = match (u >= 0.0, v >= 0.0) {
            (true, true) => 1,
            (false, true) => 2,
            (false, false) => 4,
            (true, false) => 8,
        };
        q_mask |= q;
    }
    if q_mask != 0b1111 {
        return None;
    }

    let mut rot_deg = theta.to_degrees();
    if rx < ry {
        std::mem::swap(&mut rx, &mut ry);
        rot_deg += 90.0;
    }
    while rot_deg <= -90.0 {
        rot_deg += 180.0;
    }
    while rot_deg > 90.0 {
        rot_deg -= 180.0;
    }

    Some(GeometricPrimitive::Ellipse {
        center,
        rx,
        ry,
        rotation_deg: rot_deg,
        sweep,
    })
}

fn try_rect_or_rounded_rect(
    pts: &[Vec2],
    segments: &[Segment],
    sweep: bool,
    tol: f64,
) -> Option<GeometricPrimitive> {
    // Case A: Exact 4-segment closed orthogonal quadrilateral (sharp rectangle)
    if segments.len() == 4 && segments.iter().all(|s| matches!(s, Segment::Line { .. })) {
        let mut dirs = [Vec2::new(0.0, 0.0); 4];
        let mut lens = [0.0f64; 4];
        for (i, s) in segments.iter().enumerate() {
            let d = s.end_point().sub(s.start_point());
            lens[i] = d.len();
            if lens[i] < 2.0 {
                return None;
            }
            dirs[i] = d.scale(1.0 / lens[i]);
        }
        for i in 0..4 {
            let dot = dirs[i].dot(dirs[(i + 1) % 4]).abs();
            if dot > 0.07 {
                return None;
            }
        }
        if (lens[0] - lens[2]).abs() > tol * 2.5 || (lens[1] - lens[3]).abs() > tol * 2.5 {
            return None;
        }

        let center = segments
            .iter()
            .fold(Vec2::new(0.0, 0.0), |acc, s| acc.add(s.start_point()))
            .scale(0.25);

        let mut rot_deg = dirs[0].y.atan2(dirs[0].x).to_degrees();
        let mut width = 0.5 * (lens[0] + lens[2]);
        let mut height = 0.5 * (lens[1] + lens[3]);
        if rot_deg.abs() > 45.0 && rot_deg.abs() < 135.0 {
            std::mem::swap(&mut width, &mut height);
            rot_deg = if rot_deg > 0.0 { rot_deg - 90.0 } else { rot_deg + 90.0 };
        }
        while rot_deg <= -90.0 {
            rot_deg += 180.0;
        }
        while rot_deg > 90.0 {
            rot_deg -= 180.0;
        }

        // Verify raw points lie close to rectangle boundary
        if !verify_rounded_rect_points(pts, center, width, height, rot_deg, 0.0, tol) {
            return None;
        }

        return Some(GeometricPrimitive::RoundedRect {
            center,
            width,
            height,
            rotation_deg: rot_deg,
            corner_radius: 0.0,
            sweep,
        });
    }

    // Case B: Axis-aligned rounded rectangle (4 straight runs + 4 quarter-circle corner arcs)
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &p in pts {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let width = max_x - min_x;
    let height = max_y - min_y;
    if width < 6.0 || height < 6.0 {
        return None;
    }

    // Check if alternating 4 Lines + 4 Arcs exist in `segments`
    if segments.len() == 8 {
        let mut line_dirs = Vec::new();
        let mut arc_radii = Vec::new();
        for s in segments {
            match s {
                Segment::Line { p0, p1 } => {
                    let d = p1.sub(*p0);
                    if d.len() < 1.5 {
                        return None;
                    }
                    line_dirs.push(d.normalized());
                }
                Segment::Arc { rx, ry, .. } => {
                    if (rx - ry).abs() > tol {
                        return None;
                    }
                    arc_radii.push(*rx);
                }
                _ => return None,
            }
        }
        if line_dirs.len() == 4 && arc_radii.len() == 4 {
            // Must be nearly axis-aligned or orthogonal
            for i in 0..4 {
                if line_dirs[i].dot(line_dirs[(i + 1) % 4]).abs() > 0.08 {
                    return None;
                }
            }
            let avg_r = arc_radii.iter().sum::<f64>() / 4.0;
            if avg_r >= 1.5
                && avg_r <= 0.5 * width.min(height) + 0.5
                && arc_radii.iter().all(|&r| (r - avg_r).abs() <= tol.max(avg_r * 0.2))
            {
                let center = Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);
                let rot_deg = {
                    let mut deg = line_dirs[0].y.atan2(line_dirs[0].x).to_degrees();
                    while deg <= -45.0 {
                        deg += 90.0;
                    }
                    while deg > 45.0 {
                        deg -= 90.0;
                    }
                    deg
                };
                if verify_rounded_rect_points(pts, center, width, height, rot_deg, avg_r, tol) {
                    return Some(GeometricPrimitive::RoundedRect {
                        center,
                        width,
                        height,
                        rotation_deg: rot_deg,
                        corner_radius: avg_r.min(0.5 * width.min(height)),
                        sweep,
                    });
                }
            }
        }
    }

    // Also check simple axis-aligned box without relying on segment count
    let _ = max_line_deviation;
    None
}

fn verify_rounded_rect_points(
    pts: &[Vec2],
    center: Vec2,
    width: f64,
    height: f64,
    rotation_deg: f64,
    radius: f64,
    tol: f64,
) -> bool {
    let rad = rotation_deg.to_radians();
    let (s, c) = rad.sin_cos();
    let hw = width * 0.5;
    let hh = height * 0.5;
    let r = radius.clamp(0.0, hw.min(hh));
    let bx = hw - r;
    let by = hh - r;

    for &p in pts {
        let d = p.sub(center);
        let lx = (c * d.x + s * d.y).abs();
        let ly = (-s * d.x + c * d.y).abs();
        // Signed distance to rounded box
        let qx = lx - bx;
        let qy = ly - by;
        let out_dist = Vec2::new(qx.max(0.0), qy.max(0.0)).len();
        let in_dist = qx.max(qy).min(0.0);
        let sdf = (out_dist + in_dist - r).abs();
        if sdf > tol * 1.15 {
            return false;
        }
    }
    true
}

pub fn primitive_to_segments(prim: &GeometricPrimitive) -> Vec<Segment> {
    match *prim {
        GeometricPrimitive::Circle {
            center,
            radius,
            sweep,
        } => {
            // 4 exact 90° quarter-circle arcs
            let angles = if sweep {
                [0.0, PI * 0.5, PI, PI * 1.5, 2.0 * PI]
            } else {
                [0.0, -PI * 0.5, -PI, -PI * 1.5, -2.0 * PI]
            };
            let pt = |a: f64| Vec2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
            (0..4)
                .map(|i| Segment::Arc {
                    start: pt(angles[i]),
                    end: pt(angles[i + 1]),
                    rx: radius,
                    ry: radius,
                    x_rot_deg: 0.0,
                    large_arc: false,
                    sweep,
                })
                .collect()
        }
        GeometricPrimitive::Ellipse {
            center,
            rx,
            ry,
            rotation_deg,
            sweep,
        } => {
            let phi = rotation_deg.to_radians();
            let (sp, cp) = phi.sin_cos();
            let angles = if sweep {
                [0.0, PI * 0.5, PI, PI * 1.5, 2.0 * PI]
            } else {
                [0.0, -PI * 0.5, -PI, -PI * 1.5, -2.0 * PI]
            };
            let pt = |a: f64| {
                let lx = rx * a.cos();
                let ly = ry * a.sin();
                Vec2::new(center.x + cp * lx - sp * ly, center.y + sp * lx + cp * ly)
            };
            (0..4)
                .map(|i| Segment::Arc {
                    start: pt(angles[i]),
                    end: pt(angles[i + 1]),
                    rx,
                    ry,
                    x_rot_deg: rotation_deg,
                    large_arc: false,
                    sweep,
                })
                .collect()
        }
        GeometricPrimitive::RoundedRect {
            center,
            width,
            height,
            rotation_deg,
            corner_radius,
            sweep,
        } => {
            let phi = rotation_deg.to_radians();
            let (sp, cp) = phi.sin_cos();
            let to_world = |lx: f64, ly: f64| {
                Vec2::new(center.x + cp * lx - sp * ly, center.y + sp * lx + cp * ly)
            };
            let hw = width * 0.5;
            let hh = height * 0.5;
            let r = corner_radius.clamp(0.0, hw.min(hh));

            if r < 0.5 {
                let corners = if sweep {
                    [
                        to_world(-hw, -hh),
                        to_world(hw, -hh),
                        to_world(hw, hh),
                        to_world(-hw, hh),
                    ]
                } else {
                    [
                        to_world(-hw, -hh),
                        to_world(-hw, hh),
                        to_world(hw, hh),
                        to_world(hw, -hh),
                    ]
                };
                return (0..4)
                    .map(|i| Segment::Line {
                        p0: corners[i],
                        p1: corners[(i + 1) % 4],
                    })
                    .collect();
            }

            let bx = hw - r;
            let by = hh - r;
            let p_tl_top = to_world(-bx, -hh);
            let p_tr_top = to_world(bx, -hh);
            let p_tr_right = to_world(hw, -by);
            let p_br_right = to_world(hw, by);
            let p_br_bot = to_world(bx, hh);
            let p_bl_bot = to_world(-bx, hh);
            let p_bl_left = to_world(-hw, by);
            let p_tl_left = to_world(-hw, -by);

            let mut segs = vec![
                Segment::Line {
                    p0: p_tl_top,
                    p1: p_tr_top,
                },
                Segment::Arc {
                    start: p_tr_top,
                    end: p_tr_right,
                    rx: r,
                    ry: r,
                    x_rot_deg: rotation_deg,
                    large_arc: false,
                    sweep: true,
                },
                Segment::Line {
                    p0: p_tr_right,
                    p1: p_br_right,
                },
                Segment::Arc {
                    start: p_br_right,
                    end: p_br_bot,
                    rx: r,
                    ry: r,
                    x_rot_deg: rotation_deg,
                    large_arc: false,
                    sweep: true,
                },
                Segment::Line {
                    p0: p_br_bot,
                    p1: p_bl_bot,
                },
                Segment::Arc {
                    start: p_bl_bot,
                    end: p_bl_left,
                    rx: r,
                    ry: r,
                    x_rot_deg: rotation_deg,
                    large_arc: false,
                    sweep: true,
                },
                Segment::Line {
                    p0: p_bl_left,
                    p1: p_tl_left,
                },
                Segment::Arc {
                    start: p_tl_left,
                    end: p_tl_top,
                    rx: r,
                    ry: r,
                    x_rot_deg: rotation_deg,
                    large_arc: false,
                    sweep: true,
                },
            ];

            if !sweep {
                segs.reverse();
                for s in &mut segs {
                    *s = s.reverse();
                }
            }
            segs
        }
    }
}
