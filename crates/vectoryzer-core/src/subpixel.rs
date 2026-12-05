use crate::color::{LinearRgb, Vec2};
use crate::config::VectorizeConfig;
use crate::graph::{EdgeChain, VectorGraph};
use crate::preprocess::PreprocessedImage;
use crate::quantize::QuantizedImage;

/// Refines every `EdgeChain` ONCE in place (preserving shared boundaries with zero gaps).
pub fn refine_chains(
    graph: &mut VectorGraph,
    prep: &PreprocessedImage,
    quant: &QuantizedImage,
    config: &VectorizeConfig,
) {
    let w = graph.width as f64;
    let h = graph.height as f64;

    for chain in &mut graph.chains {
        let n = chain.raw_points.len();
        if n < 2 {
            continue;
        }

        let mut pinned = vec![false; n];

        // Pin endpoints on open chains (junctions)
        if !chain.is_closed {
            pinned[0] = true;
            pinned[n - 1] = true;
        }

        // Pin image-border vertices and detect structural 90° corners
        for i in 0..n {
            let p = chain.raw_points[i];
            if is_on_border(p, w, h) {
                pinned[i] = true;
            }
        }

        // Pin structural 90° corners where axis-aligned runs of >= 3 grid steps meet orthogonally
        pin_structural_corners(&chain.raw_points, chain.is_closed, &mut pinned);

        let mut pts = chain.raw_points.clone();

        // Step 1: Sub-pixel AA boundary positioning
        if config.subpixel_refinement && n >= 3 {
            apply_subpixel_aa_shift(chain, &mut pts, &pinned, prep, quant, config);
        }

        // Step 2: Taubin shrink-free fairing (lambda | mu) with bounded displacement
        if config.smooth_iterations > 0 && n >= 4 {
            taubin_smooth(
                &mut pts,
                &chain.raw_points,
                &pinned,
                chain.is_closed,
                config.smooth_iterations,
                w,
                h,
            );
        }

        if chain.is_closed {
            pts[n - 1] = pts[0];
        }

        chain.points = pts;
        chain.pinned_indices = pinned
            .iter()
            .enumerate()
            .filter_map(|(i, &is_p)| if is_p { Some(i) } else { None })
            .collect();
    }
}

#[inline]
fn is_on_border(p: Vec2, w: f64, h: f64) -> bool {
    p.x <= 1e-6 || (p.x - w).abs() <= 1e-6 || p.y <= 1e-6 || (p.y - h).abs() <= 1e-6
}

fn pin_structural_corners(raw: &[Vec2], is_closed: bool, pinned: &mut [bool]) {
    let n = raw.len();
    if n < 4 {
        return;
    }

    // Count collinear grid steps before and after vertex i
    let seg_count = n - 1;
    let dirs: Vec<(i8, i8)> = (0..seg_count)
        .map(|i| {
            let d = raw[i + 1].sub(raw[i]);
            (d.x.round() as i8, d.y.round() as i8)
        })
        .collect();

    let count_run = |start_seg: usize, step_back: bool| -> usize {
        let target = dirs[start_seg];
        let mut len = 1usize;
        let mut cur = start_seg;
        for _ in 0..seg_count {
            let next = if step_back {
                if cur == 0 {
                    if is_closed { seg_count - 1 } else { break }
                } else {
                    cur - 1
                }
            } else if cur + 1 >= seg_count {
                if is_closed { 0 } else { break }
            } else {
                cur + 1
            };
            if dirs[next] == target {
                len += 1;
                cur = next;
            } else {
                break;
            }
            if len >= 8 {
                break;
            }
        }
        len
    };

    let start_i = if is_closed { 0 } else { 1 };
    let end_i = if is_closed { n - 1 } else { n - 1 };

    for i in start_i..end_i {
        let prev_seg = if i == 0 { seg_count - 1 } else { i - 1 };
        let next_seg = i;
        let d_prev = dirs[prev_seg];
        let d_next = dirs[next_seg];
        if d_prev != d_next {
            let run_before = count_run(prev_seg, true);
            let run_after = count_run(next_seg, false);
            // Only pin true straight edges meeting at 90 degrees (e.g., >= 3px runs on both sides)
            if run_before >= 3 && run_after >= 3 {
                pinned[i] = true;
            }
        }
    }
    if is_closed {
        pinned[n - 1] = pinned[0];
    }
}

fn apply_subpixel_aa_shift(
    chain: &EdgeChain,
    pts: &mut [Vec2],
    pinned: &[bool],
    prep: &PreprocessedImage,
    quant: &QuantizedImage,
    config: &VectorizeConfig,
) {
    let n = pts.len();
    let w = prep.width as isize;
    let h = prep.height as isize;

    let mut shifts = vec![Vec2::new(0.0, 0.0); n];

    // Inspect the 2 pixels adjacent to the midpoint of each grid crack step and accumulate
    // sub-pixel edge offsets onto unpinned vertices.
    let seg_count = n - 1;
    let mut vert_sum = vec![0.0f64; n];
    let mut vert_cnt = vec![0.0f64; n];

    for i in 0..seg_count {
        let a = chain.raw_points[i];
        let b = chain.raw_points[i + 1];
        let d = b.sub(a);
        // Right-hand normal pointing into right_region
        let nr = Vec2::new(-d.y, d.x);

        // Pixel on RIGHT side of a -> b: center is mid + 0.5 * nr
        let mid = a.lerp(b, 0.5);
        let pr = mid.add(nr.scale(0.5));
        let pl = mid.sub(nr.scale(0.5));

        let rx = pr.x.floor() as isize;
        let ry = pr.y.floor() as isize;
        let lx = pl.x.floor() as isize;
        let ly = pl.y.floor() as isize;

        if rx < 0 || rx >= w || ry < 0 || ry >= h || lx < 0 || lx >= w || ly < 0 || ly >= h {
            continue;
        }
        let r_idx = ry as usize * prep.width + rx as usize;
        let l_idx = ly as usize * prep.width + lx as usize;

        let r_lbl = quant.labels[r_idx];
        let l_lbl = quant.labels[l_idx];
        if r_lbl == l_lbl {
            continue;
        }

        // Compute fractional boundary position along L -> R using linear RGB or alpha
        let offset = if r_lbl == 0 || l_lbl == 0 {
            let ar = prep.alpha[r_idx] as f64 / 255.0;
            let al = prep.alpha[l_idx] as f64 / 255.0;
            let thr = config.alpha_threshold as f64 / 255.0;
            if (ar - al).abs() > 0.05 {
                // Shift edge toward the side with less coverage
                let t = ((thr - al) / (ar - al)).clamp(0.0, 1.0);
                // t = 0.5 means right on pixel crack; t > 0.5 moves toward R (+nr), t < 0.5 toward L (-nr)
                (t - 0.5) * 0.85
            } else {
                0.0
            }
        } else {
            let cr = quant.palette[(r_lbl - 1) as usize].linear;
            let cl = quant.palette[(l_lbl - 1) as usize].linear;
            let diff = cr.sub(cl);
            let denom = diff.dot(diff);
            if denom < 1e-5 {
                0.0
            } else {
                let pr_t = project_t(prep.linear[r_idx], cl, diff, denom);
                let pl_t = project_t(prep.linear[l_idx], cl, diff, denom);
                // Ideal boundary at t = 0.5 between pl_t and pr_t
                let avg_t = 0.5 * (pr_t + pl_t);
                (0.5 - avg_t) as f64 * 0.8
            }
        };

        let clamped = offset.clamp(-0.42, 0.42);
        // Apply along nr for vertices i and i+1
        shifts[i] = shifts[i].add(nr.scale(clamped));
        shifts[i + 1] = shifts[i + 1].add(nr.scale(clamped));
        vert_sum[i] += 1.0;
        vert_sum[i + 1] += 1.0;
        vert_cnt[i] += 1.0;
        vert_cnt[i + 1] += 1.0;
    }

    for i in 0..n {
        if !pinned[i] && vert_cnt[i] > 0.0 {
            let avg_shift = shifts[i].scale(1.0 / vert_cnt[i]);
            let len = avg_shift.len();
            let final_shift = if len > 0.45 {
                avg_shift.scale(0.45 / len)
            } else {
                avg_shift
            };
            pts[i] = pts[i].add(final_shift);
        }
    }
    if chain.is_closed {
        pts[n - 1] = pts[0];
    }
}

#[inline]
fn project_t(p: LinearRgb, cl: LinearRgb, diff: LinearRgb, denom: f32) -> f32 {
    (p.sub(cl).dot(diff) / denom).clamp(0.0, 1.0)
}

fn taubin_smooth(
    pts: &mut [Vec2],
    raw: &[Vec2],
    pinned: &[bool],
    is_closed: bool,
    iterations: usize,
    w: f64,
    h: f64,
) {
    let n = pts.len();
    let m = if is_closed { n - 1 } else { n };
    if m < 3 {
        return;
    }

    let lambda = 0.50;
    let mu = -0.53;
    let mut scratch = pts.to_vec();

    for _ in 0..iterations {
        taubin_pass(pts, &mut scratch, raw, pinned, is_closed, m, lambda, w, h);
        taubin_pass(&scratch, pts, raw, pinned, is_closed, m, mu, w, h);
    }

    if is_closed {
        pts[n - 1] = pts[0];
    }
}

#[allow(clippy::too_many_arguments)]
fn taubin_pass(
    src: &[Vec2],
    dst: &mut [Vec2],
    raw: &[Vec2],
    pinned: &[bool],
    is_closed: bool,
    m: usize,
    factor: f64,
    w: f64,
    h: f64,
) {
    for i in 0..m {
        if pinned[i] || (!is_closed && (i == 0 || i == m - 1)) {
            dst[i] = src[i];
            continue;
        }
        let prev = if i == 0 { m - 1 } else { i - 1 };
        let next = if i + 1 == m { 0 } else { i + 1 };
        let avg = src[prev].add(src[next]).scale(0.5);
        let cand = src[i].add(avg.sub(src[i]).scale(factor));

        // Clamp total displacement from raw pixel grid coordinate to <= 0.65px
        let delta = cand.sub(raw[i]);
        let dlen = delta.len();
        let clamped = if dlen > 0.65 {
            raw[i].add(delta.scale(0.65 / dlen))
        } else {
            cand
        };
        dst[i] = Vec2::new(clamped.x.clamp(0.0, w), clamped.y.clamp(0.0, h));
    }
    if is_closed {
        dst[m] = dst[0];
    }
}
