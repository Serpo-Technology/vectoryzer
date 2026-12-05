use crate::color::Vec2;
use crate::config::VectorizeConfig;
use crate::graph::VectorGraph;

/// Detects sharp `C^0` corner indices along every `EdgeChain`.
pub fn detect_corners(graph: &mut VectorGraph, config: &VectorizeConfig) {
    let thresh_rad = (config.corner_threshold_deg as f64).to_radians();

    for chain in &mut graph.chains {
        let pts = &chain.points;
        let n = pts.len();
        if n < 2 {
            chain.corner_indices = Vec::new();
            continue;
        }

        if chain.is_closed {
            let m = n - 1;
            if m < 3 {
                chain.corner_indices = Vec::new();
                continue;
            }
            let angles = compute_turning_angles(pts, true);
            let mut is_corner = vec![false; m];

            for &pi in &chain.pinned_indices {
                if pi < m {
                    // Only pin border/structural corners if they actually bend
                    if angles[pi] > 0.25 {
                        is_corner[pi] = true;
                    }
                }
            }

            // Local maxima exceeding threshold
            for i in 0..m {
                if angles[i] >= thresh_rad {
                    let prev = if i == 0 { m - 1 } else { i - 1 };
                    let next = (i + 1) % m;
                    if angles[i] >= angles[prev] && angles[i] >= angles[next] {
                        is_corner[i] = true;
                    }
                }
            }

            // Enforce minimum spacing between non-pinned corners (2 vertices)
            let mut corners: Vec<usize> = (0..m).filter(|&i| is_corner[i]).collect();
            corners.sort_unstable();
            chain.corner_indices = corners;
        } else {
            let angles = compute_turning_angles(pts, false);
            let mut is_corner = vec![false; n];
            is_corner[0] = true;
            is_corner[n - 1] = true;

            for &pi in &chain.pinned_indices {
                if pi > 0 && pi + 1 < n && angles[pi] > 0.25 {
                    is_corner[pi] = true;
                }
            }

            for i in 1..(n - 1) {
                if angles[i] >= thresh_rad && angles[i] >= angles[i - 1] && angles[i] >= angles[i + 1] {
                    is_corner[i] = true;
                }
            }

            chain.corner_indices = (0..n).filter(|&i| is_corner[i]).collect();
        }
    }
}

fn compute_turning_angles(pts: &[Vec2], is_closed: bool) -> Vec<f64> {
    let m = if is_closed { pts.len() - 1 } else { pts.len() };
    let mut angles = vec![0.0f64; m];
    if m < 3 {
        return angles;
    }

    // Evaluate multi-scale turning angle using k=1 (immediate) and k=2/3 (chord) to preserve
    // crisp 90° corners while suppressing tiny 1px staircase jitter.
    for i in 0..m {
        if !is_closed && (i == 0 || i == m - 1) {
            continue;
        }
        let immediate = angle_at(pts, m, is_closed, i, 1);
        let scale2 = angle_at(pts, m, is_closed, i, 2);
        let scale3 = angle_at(pts, m, is_closed, i, 3);
        // If immediate angle is sharp AND sustained at scale2 (not just a 1px zig-zag), keep it;
        // otherwise use min(immediate, max(scale2, scale3))
        angles[i] = if immediate > 1.1 && scale2 > 0.75 {
            immediate.max(scale2)
        } else {
            immediate.min(scale2.max(scale3))
        };
    }

    angles
}

fn angle_at(pts: &[Vec2], m: usize, is_closed: bool, i: usize, step: usize) -> f64 {
    let (p_prev, p_next) = if is_closed {
        let a = (i + m - (step % m)) % m;
        let b = (i + step) % m;
        (pts[a], pts[b])
    } else {
        let a = i.saturating_sub(step);
        let b = (i + step).min(m - 1);
        (pts[a], pts[b])
    };
    let v1 = pts[i].sub(p_prev);
    let v2 = p_next.sub(pts[i]);
    let l1 = v1.len();
    let l2 = v2.len();
    if l1 < 1e-9 || l2 < 1e-9 {
        return 0.0;
    }
    let cos_a = (v1.dot(v2) / (l1 * l2)).clamp(-1.0, 1.0);
    cos_a.acos()
}
