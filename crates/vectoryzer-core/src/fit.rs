use std::f64::consts::{PI, TAU};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::color::Vec2;
use crate::config::VectorizeConfig;
use crate::graph::{EdgeChain, VectorGraph};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Segment {
    Line {
        p0: Vec2,
        p1: Vec2,
    },
    Quad {
        p0: Vec2,
        c: Vec2,
        p1: Vec2,
    },
    Cubic {
        p0: Vec2,
        c1: Vec2,
        c2: Vec2,
        p3: Vec2,
    },
    Arc {
        start: Vec2,
        end: Vec2,
        rx: f64,
        ry: f64,
        x_rot_deg: f64,
        large_arc: bool,
        sweep: bool,
    },
}

impl Segment {
    pub fn start_point(&self) -> Vec2 {
        match *self {
            Self::Line { p0, .. } => p0,
            Self::Quad { p0, .. } => p0,
            Self::Cubic { p0, .. } => p0,
            Self::Arc { start, .. } => start,
        }
    }

    pub fn end_point(&self) -> Vec2 {
        match *self {
            Self::Line { p1, .. } => p1,
            Self::Quad { p1, .. } => p1,
            Self::Cubic { p3, .. } => p3,
            Self::Arc { end, .. } => end,
        }
    }

    pub fn reverse(&self) -> Self {
        match *self {
            Self::Line { p0, p1 } => Self::Line { p0: p1, p1: p0 },
            Self::Quad { p0, c, p1 } => Self::Quad { p0: p1, c, p1: p0 },
            Self::Cubic { p0, c1, c2, p3 } => Self::Cubic {
                p0: p3,
                c1: c2,
                c2: c1,
                p3: p0,
            },
            Self::Arc {
                start,
                end,
                rx,
                ry,
                x_rot_deg,
                large_arc,
                sweep,
            } => Self::Arc {
                start: end,
                end: start,
                rx,
                ry,
                x_rot_deg,
                large_arc,
                sweep: !sweep,
            },
        }
    }

    /// Converts any segment to one or more exact (or ≤90° arc-approximated) cubic Béziers.
    pub fn to_cubics(&self) -> Vec<(Vec2, Vec2, Vec2, Vec2)> {
        match *self {
            Self::Line { p0, p1 } => vec![(p0, p0.lerp(p1, 1.0 / 3.0), p0.lerp(p1, 2.0 / 3.0), p1)],
            Self::Quad { p0, c, p1 } => {
                let c1 = p0.add(c.sub(p0).scale(2.0 / 3.0));
                let c2 = p1.add(c.sub(p1).scale(2.0 / 3.0));
                vec![(p0, c1, c2, p1)]
            }
            Self::Cubic { p0, c1, c2, p3 } => vec![(p0, c1, c2, p3)],
            Self::Arc {
                start,
                end,
                rx,
                ry,
                x_rot_deg,
                large_arc,
                sweep,
            } => arc_to_cubics(start, end, rx, ry, x_rot_deg, large_arc, sweep),
        }
    }
}

/// Converts an SVG elliptical arc to exact ≤90° cubic Bézier segments using the W3C SVG
/// endpoint-to-center parameterization.
pub fn arc_to_cubics(
    start: Vec2,
    end: Vec2,
    mut rx: f64,
    mut ry: f64,
    x_rot_deg: f64,
    large_arc: bool,
    sweep: bool,
) -> Vec<(Vec2, Vec2, Vec2, Vec2)> {
    if start.dist_sq(end) < 1e-12 {
        return Vec::new();
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-9 || ry < 1e-9 {
        return vec![(start, start.lerp(end, 1.0 / 3.0), start.lerp(end, 2.0 / 3.0), end)];
    }

    let phi = x_rot_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();

    let dx2 = (start.x - end.x) * 0.5;
    let dy2 = (start.y - end.y) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let rx_sq = rx * rx;
    let ry_sq = ry * ry;
    let x1p_sq = x1p * x1p;
    let y1p_sq = y1p * y1p;

    let lambda = x1p_sq / rx_sq + y1p_sq / ry_sq;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let num = (rx2 * ry2 - rx2 * y1p_sq - ry2 * x1p_sq).max(0.0);
    let den = rx2 * y1p_sq + ry2 * x1p_sq;
    let coef = if den > 1e-18 {
        let sign = if large_arc == sweep { -1.0 } else { 1.0 };
        sign * (num / den).sqrt()
    } else {
        0.0
    };

    let cxp = coef * (rx * y1p) / ry;
    let cyp = coef * -(ry * x1p) / rx;

    let cx = cos_phi * cxp - sin_phi * cyp + (start.x + end.x) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (start.y + end.y) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = uy.atan2(ux);
    let mut dtheta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let n_segs = (dtheta.abs() / (PI * 0.5)).ceil().max(1.0) as usize;
    let step = dtheta / n_segs as f64;
    let alpha = (4.0 / 3.0) * (step * 0.25).tan();

    let map_pt = |theta: f64| -> Vec2 {
        let (st, ct) = theta.sin_cos();
        let ex = rx * ct;
        let ey = ry * st;
        Vec2::new(
            cx + cos_phi * ex - sin_phi * ey,
            cy + sin_phi * ex + cos_phi * ey,
        )
    };
    let map_deriv = |theta: f64| -> Vec2 {
        let (st, ct) = theta.sin_cos();
        let dx = -rx * st;
        let dy = ry * ct;
        Vec2::new(cos_phi * dx - sin_phi * dy, sin_phi * dx + cos_phi * dy)
    };

    let mut out = Vec::with_capacity(n_segs);
    for i in 0..n_segs {
        let t0 = theta1 + i as f64 * step;
        let t1 = if i + 1 == n_segs {
            theta1 + dtheta
        } else {
            theta1 + (i + 1) as f64 * step
        };
        let p0 = if i == 0 { start } else { map_pt(t0) };
        let p3 = if i + 1 == n_segs { end } else { map_pt(t1) };
        let d0 = map_deriv(t0);
        let d1 = map_deriv(t1);
        let c1 = p0.add(d0.scale(alpha));
        let c2 = p3.sub(d1.scale(alpha));
        out.push((p0, c1, c2, p3));
    }
    out
}

pub fn fit_all_chains(graph: &VectorGraph, config: &VectorizeConfig) -> Vec<Vec<Segment>> {
    graph
        .chains
        .par_iter()
        .map(|chain| fit_chain(chain, config))
        .collect()
}

pub fn fit_chain(chain: &EdgeChain, config: &VectorizeConfig) -> Vec<Segment> {
    let pts = &chain.points;
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    if n == 2 {
        return vec![make_line_segment(pts[0], pts[1], config)];
    }

    let tol = (config.curve_tolerance as f64).max(0.15);
    let mut segments = Vec::new();

    if chain.is_closed {
        let m = n - 1;
        if chain.corner_indices.is_empty() {
            // Smooth closed loop: split at two opposite extrema for clean open sub-chains
            let split = find_extrema_split(&pts[..m]);
            let mut sub1 = Vec::with_capacity(split + 1);
            sub1.extend_from_slice(&pts[0..=split]);
            let mut sub2 = Vec::with_capacity(m - split + 1);
            sub2.extend_from_slice(&pts[split..m]);
            sub2.push(pts[0]);

            fit_subchain(&sub1, config, tol, &mut segments);
            fit_subchain(&sub2, config, tol, &mut segments);
        } else {
            let corners = &chain.corner_indices;
            for k in 0..corners.len() {
                let start = corners[k];
                let end = corners[(k + 1) % corners.len()];
                let mut sub = Vec::new();
                if start < end {
                    sub.extend_from_slice(&pts[start..=end]);
                } else {
                    sub.extend_from_slice(&pts[start..m]);
                    sub.extend_from_slice(&pts[0..=end]);
                }
                fit_subchain(&sub, config, tol, &mut segments);
            }
        }
    } else {
        let mut corners = chain.corner_indices.clone();
        if corners.first().copied() != Some(0) {
            corners.insert(0, 0);
        }
        if corners.last().copied() != Some(n - 1) {
            corners.push(n - 1);
        }
        for w in corners.windows(2) {
            let s = w[0];
            let e = w[1];
            if e > s {
                fit_subchain(&pts[s..=e], config, tol, &mut segments);
            }
        }
    }

    segments
}

fn find_extrema_split(pts: &[Vec2]) -> usize {
    let p0 = pts[0];
    let mut best_i = pts.len() / 2;
    let mut best_d2 = -1.0;
    for (i, &p) in pts.iter().enumerate().skip(1) {
        let d2 = p.dist_sq(p0);
        if d2 > best_d2 {
            best_d2 = d2;
            best_i = i;
        }
    }
    best_i.clamp(1, pts.len().saturating_sub(2).max(1))
}

#[inline]
fn make_line_segment(p0: Vec2, p1: Vec2, config: &VectorizeConfig) -> Segment {
    if config.allowed_curves.lines {
        Segment::Line { p0, p1 }
    } else if config.allowed_curves.cubic {
        Segment::Cubic {
            p0,
            c1: p0.lerp(p1, 1.0 / 3.0),
            c2: p0.lerp(p1, 2.0 / 3.0),
            p3: p1,
        }
    } else if config.allowed_curves.quadratic {
        Segment::Quad {
            p0,
            c: p0.lerp(p1, 0.5),
            p1,
        }
    } else {
        Segment::Line { p0, p1 }
    }
}

fn fit_subchain(pts: &[Vec2], config: &VectorizeConfig, tol: f64, out: &mut Vec<Segment>) {
    let m = pts.len();
    if m < 2 {
        return;
    }
    if m == 2 {
        out.push(make_line_segment(pts[0], pts[1], config));
        return;
    }

    // 1. Straight line check
    if config.allowed_curves.lines && max_line_deviation(pts) <= tol * 0.65 {
        out.push(Segment::Line {
            p0: pts[0],
            p1: pts[m - 1],
        });
        return;
    }

    // 2. Circular arc check
    if config.allowed_curves.circular_arcs && m >= 5 {
        if let Some(arc) = try_fit_circular_arc(pts, tol * 0.85) {
            out.push(arc);
            return;
        }
    }

    // 3. Quadratic / Cubic Bézier fit
    if config.allowed_curves.cubic {
        let t_hat1 = left_tangent(pts);
        let t_hat2 = right_tangent(pts);
        fit_cubic_recursive(pts, t_hat1, t_hat2, tol * tol, out, 0);
        return;
    }

    if config.allowed_curves.quadratic {
        fit_quad_recursive(pts, tol * tol, out, 0);
        return;
    }

    // Line-only fallback (Douglas-Peucker simplification)
    douglas_peucker(pts, tol * 0.75, out);
}

pub fn max_line_deviation(pts: &[Vec2]) -> f64 {
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let ab = b.sub(a);
    let len = ab.len();
    if len < 1e-9 {
        return pts.iter().map(|p| p.dist(a)).fold(0.0, f64::max);
    }
    let inv = 1.0 / len;
    let mut max_d = 0.0f64;
    for &p in &pts[1..pts.len() - 1] {
        let ap = p.sub(a);
        let proj = ap.dot(ab) * inv;
        let d = if proj < 0.0 {
            ap.len()
        } else if proj > len {
            p.dist(b)
        } else {
            (ab.cross(ap) * inv).abs()
        };
        if d > max_d {
            max_d = d;
        }
    }
    max_d
}

/// Algebraic circle fit (centered Kåsa / Pratt style) followed by perpendicular-bisector
/// projection so the arc passes EXACTLY through `pts[0]` and `pts[pts.len()-1]`.
pub fn fit_algebraic_circle(pts: &[Vec2]) -> Option<(Vec2, f64)> {
    let n = pts.len() as f64;
    if pts.len() < 4 {
        return None;
    }
    let mut mx = 0.0;
    let mut my = 0.0;
    for p in pts {
        mx += p.x;
        my += p.y;
    }
    mx /= n;
    my /= n;

    let mut suu = 0.0;
    let mut suv = 0.0;
    let mut svv = 0.0;
    let mut suuu = 0.0;
    let mut svvv = 0.0;
    let mut suvv = 0.0;
    let mut svuu = 0.0;

    for p in pts {
        let u = p.x - mx;
        let v = p.y - my;
        let uu = u * u;
        let vv = v * v;
        suu += uu;
        svv += vv;
        suv += u * v;
        suuu += uu * u;
        svvv += vv * v;
        suvv += u * vv;
        svuu += v * uu;
    }

    let det = suu * svv - suv * suv;
    if det.abs() < 1e-10 {
        return None;
    }
    let rhs1 = 0.5 * (suuu + suvv);
    let rhs2 = 0.5 * (svvv + svuu);
    let uc = (rhs1 * svv - rhs2 * suv) / det;
    let vc = (suu * rhs2 - suv * rhs1) / det;

    let cx = mx + uc;
    let cy = my + vc;
    let mut r_sum = 0.0;
    let center = Vec2::new(cx, cy);
    for p in pts {
        r_sum += p.dist(center);
    }
    let r = r_sum / n;
    if !r.is_finite() || !cx.is_finite() || !cy.is_finite() {
        return None;
    }
    Some((center, r))
}

fn try_fit_circular_arc(pts: &[Vec2], tol: f64) -> Option<Segment> {
    let m = pts.len();
    let p0 = pts[0];
    let p1 = pts[m - 1];
    let chord = p1.sub(p0);
    let chord_len = chord.len();
    if chord_len < 3.0 {
        return None;
    }

    let (raw_c, _) = fit_algebraic_circle(pts)?;

    // Project raw_c onto perpendicular bisector of p0..p1 so endpoints match identically
    let mid = p0.lerp(p1, 0.5);
    let perp = Vec2::new(-chord.y / chord_len, chord.x / chord_len);
    let s = raw_c.sub(mid).dot(perp);
    let c = mid.add(perp.scale(s));
    let r = c.dist(p0);

    if !r.is_finite() || r < 2.0 || r > 2000.0 || r > chord_len * 18.0 {
        return None;
    }

    // Check radial error & monotonic angle progression
    let mut total_sweep = 0.0;
    let mut pos_count = 0usize;
    let mut neg_count = 0usize;
    for i in 0..m {
        let err = (pts[i].dist(c) - r).abs();
        if err > tol {
            return None;
        }
        if i + 1 < m {
            let va = pts[i].sub(c);
            let vb = pts[i + 1].sub(c);
            let dtheta = va.cross(vb).atan2(va.dot(vb));
            if dtheta > 0.005 {
                pos_count += 1;
            } else if dtheta < -0.005 {
                neg_count += 1;
            }
            total_sweep += dtheta;
        }
    }

    if pos_count > 1 && neg_count > 1 {
        return None;
    }
    let abs_sweep = total_sweep.abs();
    if !(0.22..=(TAU - 0.05)).contains(&abs_sweep) {
        return None;
    }

    Some(Segment::Arc {
        start: p0,
        end: p1,
        rx: r,
        ry: r,
        x_rot_deg: 0.0,
        large_arc: abs_sweep > PI,
        sweep: total_sweep > 0.0,
    })
}

fn left_tangent(pts: &[Vec2]) -> Vec2 {
    let k = (pts.len() - 1).min(2);
    let d = pts[k].sub(pts[0]);
    if d.len_sq() > 1e-12 {
        d.normalized()
    } else {
        pts[1].sub(pts[0]).normalized()
    }
}

fn right_tangent(pts: &[Vec2]) -> Vec2 {
    let n = pts.len();
    let k = (n - 1).min(2);
    let d = pts[n - 1 - k].sub(pts[n - 1]);
    if d.len_sq() > 1e-12 {
        d.normalized()
    } else {
        pts[n - 2].sub(pts[n - 1]).normalized()
    }
}

fn chord_length_parameterize(pts: &[Vec2]) -> Vec<f64> {
    let n = pts.len();
    let mut u = Vec::with_capacity(n);
    u.push(0.0);
    for i in 1..n {
        let prev = u[i - 1];
        u.push(prev + pts[i].dist(pts[i - 1]));
    }
    let total = *u.last().unwrap();
    if total > 1e-12 {
        for v in &mut u {
            *v /= total;
        }
        u[n - 1] = 1.0;
    }
    u
}

#[inline]
fn eval_cubic(p0: Vec2, c1: Vec2, c2: Vec2, p3: Vec2, t: f64) -> Vec2 {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let b0 = uu * u;
    let b1 = 3.0 * uu * t;
    let b2 = 3.0 * u * tt;
    let b3 = tt * t;
    Vec2::new(
        b0 * p0.x + b1 * c1.x + b2 * c2.x + b3 * p3.x,
        b0 * p0.y + b1 * c1.y + b2 * c2.y + b3 * p3.y,
    )
}

#[inline]
fn eval_cubic_d1(p0: Vec2, c1: Vec2, c2: Vec2, p3: Vec2, t: f64) -> Vec2 {
    let u = 1.0 - t;
    let q0 = c1.sub(p0).scale(3.0 * u * u);
    let q1 = c2.sub(c1).scale(6.0 * u * t);
    let q2 = p3.sub(c2).scale(3.0 * t * t);
    q0.add(q1).add(q2)
}

#[inline]
fn eval_cubic_d2(p0: Vec2, c1: Vec2, c2: Vec2, p3: Vec2, t: f64) -> Vec2 {
    let u = 1.0 - t;
    let r0 = c2.sub(c1.scale(2.0)).add(p0).scale(6.0 * u);
    let r1 = p3.sub(c2.scale(2.0)).add(c1).scale(6.0 * t);
    r0.add(r1)
}

fn generate_bezier(pts: &[Vec2], u: &[f64], t_hat1: Vec2, t_hat2: Vec2) -> Segment {
    let n = pts.len();
    let p0 = pts[0];
    let p3 = pts[n - 1];
    let chord = p0.dist(p3);

    let mut c = [[0.0f64; 2]; 2];
    let mut x = [0.0f64; 2];

    for i in 0..n {
        let t = u[i];
        let omt = 1.0 - t;
        let b0 = omt * omt * omt;
        let b1 = 3.0 * omt * omt * t;
        let b2 = 3.0 * omt * t * t;
        let b3 = t * t * t;

        let a1 = t_hat1.scale(b1);
        let a2 = t_hat2.scale(b2);

        c[0][0] += a1.dot(a1);
        c[0][1] += a1.dot(a2);
        c[1][0] = c[0][1];
        c[1][1] += a2.dot(a2);

        let tmp = pts[i].sub(p0.scale(b0 + b1)).sub(p3.scale(b2 + b3));
        x[0] += a1.dot(tmp);
        x[1] += a2.dot(tmp);
    }

    let det_c0_c1 = c[0][0] * c[1][1] - c[1][0] * c[0][1];
    let (mut alpha_l, mut alpha_r) = if det_c0_c1.abs() > 1e-12 {
        let det_c0_x = c[0][0] * x[1] - c[1][0] * x[0];
        let det_x_c1 = x[0] * c[1][1] - x[1] * c[0][1];
        (det_x_c1 / det_c0_c1, det_c0_x / det_c0_c1)
    } else {
        (0.0, 0.0)
    };

    let min_alpha = 1e-6 * chord;
    let max_alpha = 2.5 * chord;
    if !alpha_l.is_finite()
        || !alpha_r.is_finite()
        || alpha_l < min_alpha
        || alpha_r < min_alpha
        || alpha_l > max_alpha
        || alpha_r > max_alpha
    {
        let fallback = (chord / 3.0).max(1e-4);
        alpha_l = fallback;
        alpha_r = fallback;
    }

    Segment::Cubic {
        p0,
        c1: p0.add(t_hat1.scale(alpha_l)),
        c2: p3.add(t_hat2.scale(alpha_r)),
        p3,
    }
}

fn compute_max_error(pts: &[Vec2], seg: &Segment, u: &[f64]) -> (f64, usize) {
    let Segment::Cubic { p0, c1, c2, p3 } = *seg else {
        return (0.0, pts.len() / 2);
    };
    let mut max_d2 = 0.0;
    let mut split = pts.len() / 2;
    for i in 1..(pts.len() - 1) {
        let q = eval_cubic(p0, c1, c2, p3, u[i]);
        let d2 = q.dist_sq(pts[i]);
        if d2 >= max_d2 {
            max_d2 = d2;
            split = i;
        }
    }
    (max_d2, split)
}

fn reparameterize(pts: &[Vec2], u: &mut [f64], seg: &Segment) {
    let Segment::Cubic { p0, c1, c2, p3 } = *seg else {
        return;
    };
    for i in 1..(pts.len() - 1) {
        let t = u[i];
        let q = eval_cubic(p0, c1, c2, p3, t);
        let d1 = eval_cubic_d1(p0, c1, c2, p3, t);
        let d2 = eval_cubic_d2(p0, c1, c2, p3, t);
        let diff = q.sub(pts[i]);
        let num = diff.dot(d1);
        let den = d1.dot(d1) + diff.dot(d2);
        if den.abs() > 1e-12 {
            let next_t = (t - num / den).clamp(0.0, 1.0);
            u[i] = next_t;
        }
    }
}

fn fit_cubic_recursive(
    pts: &[Vec2],
    t_hat1: Vec2,
    t_hat2: Vec2,
    tol_sq: f64,
    out: &mut Vec<Segment>,
    depth: usize,
) {
    let n = pts.len();
    if n == 2 {
        let dist = pts[0].dist(pts[1]) / 3.0;
        out.push(Segment::Cubic {
            p0: pts[0],
            c1: pts[0].add(t_hat1.scale(dist)),
            c2: pts[1].add(t_hat2.scale(dist)),
            p3: pts[1],
        });
        return;
    }

    let mut u = chord_length_parameterize(pts);
    let mut bez = generate_bezier(pts, &u, t_hat1, t_hat2);
    let (mut max_err_sq, mut split_idx) = compute_max_error(pts, &bez, &u);

    if max_err_sq <= tol_sq {
        out.push(bez);
        return;
    }

    if max_err_sq < tol_sq * 9.0 {
        for _ in 0..4 {
            reparameterize(pts, &mut u, &bez);
            bez = generate_bezier(pts, &u, t_hat1, t_hat2);
            let (err2, sp) = compute_max_error(pts, &bez, &u);
            max_err_sq = err2;
            split_idx = sp;
            if max_err_sq <= tol_sq {
                out.push(bez);
                return;
            }
        }
    }

    if n <= 3 || depth >= 14 {
        out.push(bez);
        return;
    }

    let split = split_idx.clamp(1, n - 2);
    let t_center = {
        let v = pts[split - 1].sub(pts[split + 1]);
        if v.len_sq() > 1e-12 {
            v.normalized()
        } else {
            pts[split - 1].sub(pts[split]).normalized()
        }
    };

    fit_cubic_recursive(&pts[..=split], t_hat1, t_center, tol_sq, out, depth + 1);
    fit_cubic_recursive(
        &pts[split..],
        t_center.scale(-1.0),
        t_hat2,
        tol_sq,
        out,
        depth + 1,
    );
}

fn fit_quad_recursive(pts: &[Vec2], tol_sq: f64, out: &mut Vec<Segment>, depth: usize) {
    let n = pts.len();
    if n <= 2 {
        out.push(Segment::Quad {
            p0: pts[0],
            c: pts[0].lerp(pts[n - 1], 0.5),
            p1: pts[n - 1],
        });
        return;
    }

    let p0 = pts[0];
    let p1 = pts[n - 1];
    let u = chord_length_parameterize(pts);
    let mut num = Vec2::new(0.0, 0.0);
    let mut den = 0.0;
    for i in 1..(n - 1) {
        let t = u[i];
        let omt = 1.0 - t;
        let w = 2.0 * omt * t;
        let rem = pts[i].sub(p0.scale(omt * omt)).sub(p1.scale(t * t));
        num = num.add(rem.scale(w));
        den += w * w;
    }
    let c = if den > 1e-12 {
        num.scale(1.0 / den)
    } else {
        p0.lerp(p1, 0.5)
    };

    let mut max_d2 = 0.0;
    let mut split = n / 2;
    for i in 1..(n - 1) {
        let t = u[i];
        let omt = 1.0 - t;
        let q = p0
            .scale(omt * omt)
            .add(c.scale(2.0 * omt * t))
            .add(p1.scale(t * t));
        let d2 = q.dist_sq(pts[i]);
        if d2 > max_d2 {
            max_d2 = d2;
            split = i;
        }
    }

    if max_d2 <= tol_sq || n <= 3 || depth >= 14 {
        out.push(Segment::Quad { p0, c, p1 });
    } else {
        let sp = split.clamp(1, n - 2);
        fit_quad_recursive(&pts[..=sp], tol_sq, out, depth + 1);
        fit_quad_recursive(&pts[sp..], tol_sq, out, depth + 1);
    }
}

fn douglas_peucker(pts: &[Vec2], tol: f64, out: &mut Vec<Segment>) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    if n == 2 {
        out.push(Segment::Line {
            p0: pts[0],
            p1: pts[1],
        });
        return;
    }
    let a = pts[0];
    let b = pts[n - 1];
    let ab = b.sub(a);
    let len = ab.len();

    let mut max_d = -1.0;
    let mut split = 0usize;
    for (i, &p) in pts.iter().enumerate().take(n - 1).skip(1) {
        let d = if len < 1e-9 {
            p.dist(a)
        } else {
            (ab.cross(p.sub(a)) / len).abs()
        };
        if d > max_d {
            max_d = d;
            split = i;
        }
    }

    if max_d <= tol {
        out.push(Segment::Line { p0: a, p1: b });
    } else {
        douglas_peucker(&pts[..=split], tol, out);
        douglas_peucker(&pts[split..], tol, out);
    }
}
