use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::color::{LinearRgb, Oklab, Rgb8, delta_e_ok, delta_e_ok_sq};
use crate::config::VectorizeConfig;
use crate::preprocess::PreprocessedImage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaletteColor {
    pub index: usize,
    pub rgb: Rgb8,
    pub hex: String,
    #[serde(skip)]
    pub oklab: Oklab,
    #[serde(skip)]
    pub linear: LinearRgb,
    pub pixel_count: usize,
    pub coverage_pct: f32,
    pub transparent: bool,
}

#[derive(Debug, Clone)]
pub struct QuantizedImage {
    pub width: usize,
    pub height: usize,
    /// `0` = transparent, `1..=palette.len()` = palette index + 1.
    pub labels: Vec<u32>,
    pub palette: Vec<PaletteColor>,
}

#[derive(Clone, Copy)]
struct WeightedBin {
    count: f32,
    sum_lin: LinearRgb,
    mean_lin: LinearRgb,
    mean_ok: Oklab,
}

pub fn quantize(prep: &PreprocessedImage, config: &VectorizeConfig) -> QuantizedImage {
    let width = prep.width;
    let height = prep.height;
    let total = width * height;

    if total == 0 {
        return QuantizedImage {
            width,
            height,
            labels: Vec::new(),
            palette: Vec::new(),
        };
    }

    let alpha_thr = config.alpha_threshold;
    let mut is_opaque = vec![false; total];
    let mut opaque_count = 0usize;
    for i in 0..total {
        if prep.alpha[i] >= alpha_thr {
            is_opaque[i] = true;
            opaque_count += 1;
        }
    }

    if opaque_count == 0 {
        return QuantizedImage {
            width,
            height,
            labels: vec![0; total],
            palette: Vec::new(),
        };
    }

    // Step 1: Identify interior flat pixels (low local Oklab gradient & solid alpha)
    let mut interior_indices = Vec::with_capacity(opaque_count);
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if !is_opaque[idx] || prep.alpha[idx] < 240 {
                continue;
            }
            let c = prep.oklab[idx];
            let mut max_grad = 0.0f32;
            let neighbors = [
                if x > 0 { Some(idx - 1) } else { None },
                if x + 1 < width { Some(idx + 1) } else { None },
                if y > 0 { Some(idx - width) } else { None },
                if y + 1 < height { Some(idx + width) } else { None },
            ];
            let mut border_or_trans = false;
            for n in neighbors.into_iter().flatten() {
                if !is_opaque[n] {
                    border_or_trans = true;
                    break;
                }
                let d = delta_e_ok(c, prep.oklab[n]);
                if d > max_grad {
                    max_grad = d;
                }
            }
            if !border_or_trans && max_grad < 0.06 {
                interior_indices.push(idx);
            }
        }
    }

    let sample_indices: Vec<usize> = if interior_indices.len() * 20 >= opaque_count {
        interior_indices
    } else {
        (0..total).filter(|&i| is_opaque[i]).collect()
    };

    // Step 2: 5-bit/channel (32^3) weighted color histogram storing exact mean linear RGB
    let mut bins_map: HashMap<u16, (f32, f32, f32, f32)> = HashMap::new();
    for &idx in &sample_indices {
        let lin = prep.linear[idx];
        let srgb = lin.to_srgb_u8();
        let key = (((srgb.r >> 3) as u16) << 10)
            | (((srgb.g >> 3) as u16) << 5)
            | ((srgb.b >> 3) as u16);
        let entry = bins_map.entry(key).or_insert((0.0, 0.0, 0.0, 0.0));
        entry.0 += 1.0;
        entry.1 += lin.r;
        entry.2 += lin.g;
        entry.3 += lin.b;
    }

    let mut bins: Vec<WeightedBin> = bins_map
        .into_values()
        .map(|(count, sr, sg, sb)| {
            let mean_lin = LinearRgb::new(sr / count, sg / count, sb / count);
            WeightedBin {
                count,
                sum_lin: LinearRgb::new(sr, sg, sb),
                mean_lin,
                mean_ok: mean_lin.to_oklab(),
            }
        })
        .collect();

    // Sort bins deterministically by descending count then Oklab lightness for reproducibility
    bins.sort_by(|a, b| {
        b.count
            .total_cmp(&a.count)
            .then_with(|| a.mean_ok.l.total_cmp(&b.mean_ok.l))
            .then_with(|| a.mean_ok.a.total_cmp(&b.mean_ok.a))
            .then_with(|| a.mean_ok.b.total_cmp(&b.mean_ok.b))
    });

    // Step 3: Exact-color or agglomerative / K-means++ palette discovery
    let mut centers = discover_palette(&bins, config);
    if centers.is_empty() {
        centers.push(bins[0].mean_lin);
    }

    // Refine palette centers against sample bins using Oklab Lloyd iterations
    refine_centers_lloyd(&bins, &mut centers, 30);

    // Sort palette deterministically by frequency descending (computed on all opaque pixels)
    let mut center_ok: Vec<Oklab> = centers.iter().map(|c| c.to_oklab()).collect();
    let mut labels = vec![0u32; total];
    let mut counts = vec![0usize; centers.len()];

    for i in 0..total {
        if !is_opaque[i] {
            continue;
        }
        let best = nearest_center(prep.oklab[i], &center_ok);
        labels[i] = (best + 1) as u32;
        counts[best] += 1;
    }

    // Drop completely unused centers, then sort remaining by descending pixel count
    let mut order: Vec<usize> = (0..centers.len()).filter(|&i| counts[i] > 0).collect();
    if order.is_empty() {
        order.push(0);
    }
    order.sort_by(|&a, &b| counts[b].cmp(&counts[a]).then_with(|| a.cmp(&b)));

    let mut remap = vec![0u32; centers.len() + 1];
    let mut palette = Vec::with_capacity(order.len());
    for (new_idx, &old_idx) in order.iter().enumerate() {
        remap[old_idx + 1] = (new_idx + 1) as u32;
        let lin = centers[old_idx];
        let rgb = lin.to_srgb_u8();
        palette.push(PaletteColor {
            index: new_idx,
            rgb,
            hex: rgb.to_hex(),
            oklab: rgb.to_oklab(),
            linear: lin,
            pixel_count: counts[old_idx],
            coverage_pct: 0.0,
            transparent: false,
        });
    }
    for l in &mut labels {
        if *l > 0 {
            *l = remap[*l as usize];
        }
    }

    // Step 4: Anti-aliasing transition-pixel de-blending
    if config.deblend_aa && palette.len() >= 2 && width >= 3 && height >= 3 {
        deblend_aa_pixels(width, height, prep, &palette, &mut labels);
    }

    // Step 5: Apply user palette overrides (recolor, transparent, merge)
    if !config.palette_overrides.is_empty() {
        apply_palette_overrides(&mut palette, &mut labels, &config.palette_overrides);
    }

    // Recompute exact final pixel counts and coverage percentages
    for p in &mut palette {
        p.pixel_count = 0;
    }
    let mut final_opaque = 0usize;
    for &l in &labels {
        if l > 0 {
            let idx = (l - 1) as usize;
            if idx < palette.len() {
                palette[idx].pixel_count += 1;
                final_opaque += 1;
            }
        }
    }
    let denom = final_opaque.max(1) as f32;
    for p in &mut palette {
        p.coverage_pct = (p.pixel_count as f32 * 100.0) / denom;
    }

    // Re-sync center_ok unused warning silence
    let _ = &mut center_ok;

    QuantizedImage {
        width,
        height,
        labels,
        palette,
    }
}

fn discover_palette(bins: &[WeightedBin], config: &VectorizeConfig) -> Vec<LinearRgb> {
    if bins.is_empty() {
        return Vec::new();
    }

    // First build tight micro-clusters within ΔE_ok < 0.012
    let mut clusters: Vec<(f32, LinearRgb, Oklab)> = Vec::new();
    for b in bins {
        let mut merged = false;
        for c in &mut clusters {
            if delta_e_ok(b.mean_ok, c.2) < 0.012 {
                let total_w = c.0 + b.count;
                let lin = LinearRgb::new(
                    (c.1.r * c.0 + b.sum_lin.r) / total_w,
                    (c.1.g * c.0 + b.sum_lin.g) / total_w,
                    (c.1.b * c.0 + b.sum_lin.b) / total_w,
                );
                c.0 = total_w;
                c.1 = lin;
                c.2 = lin.to_oklab();
                merged = true;
                break;
            }
        }
        if !merged {
            clusters.push((b.count, b.mean_lin, b.mean_ok));
            if clusters.len() > 512 {
                break;
            }
        }
    }

    if let Some(max_k) = config.max_colors {
        let k = max_k.clamp(1, 128);
        if clusters.len() <= k && bins.len() <= 512 {
            // Exact color shortcut
            return clusters.into_iter().map(|c| c.1).collect();
        }
        return kmeans_plus_plus(bins, k);
    }

    // Auto-K mode
    let min_delta = config.auto_color_delta_e.max(0.015);
    // Agglomeratively merge close micro-clusters when there are few unique colors
    if clusters.len() <= 256 {
        let mut merged_clusters = clusters;
        loop {
            let mut best_pair = None;
            let mut best_d = min_delta;
            for i in 0..merged_clusters.len() {
                for j in (i + 1)..merged_clusters.len() {
                    let d = delta_e_ok(merged_clusters[i].2, merged_clusters[j].2);
                    if d < best_d {
                        best_d = d;
                        best_pair = Some((i, j));
                    }
                }
            }
            if let Some((i, j)) = best_pair {
                let (wa, la, _) = merged_clusters[i];
                let (wb, lb, _) = merged_clusters[j];
                let w = wa + wb;
                let lin = LinearRgb::new(
                    (la.r * wa + lb.r * wb) / w,
                    (la.g * wa + lb.g * wb) / w,
                    (la.b * wa + lb.b * wb) / w,
                );
                merged_clusters[i] = (w, lin, lin.to_oklab());
                merged_clusters.swap_remove(j);
            } else {
                break;
            }
        }
        let total_w: f32 = merged_clusters.iter().map(|c| c.0).sum();
        let significant: Vec<LinearRgb> = merged_clusters
            .iter()
            .filter(|c| c.0 >= (total_w * 0.0005).max(1.0))
            .take(48)
            .map(|c| c.1)
            .collect();
        if !significant.is_empty() && significant.len() <= 32 {
            return significant;
        }
    }

    // Progressive K selection via greedy farthest-first + Lloyd error stabilization
    let max_auto_k = 32usize.min(bins.len());
    let mut centers = vec![bins[0].mean_lin];
    while centers.len() < max_auto_k {
        refine_centers_lloyd(bins, &mut centers, 12);
        let center_ok: Vec<Oklab> = centers.iter().map(|c| c.to_oklab()).collect();

        // Find bin with highest weighted error whose distance to nearest center >= min_delta
        let mut best_bin: Option<usize> = None;
        let mut best_score = 0.0f32;
        for (bi, b) in bins.iter().enumerate() {
            let mut min_d2 = f32::MAX;
            for &co in &center_ok {
                let d2 = delta_e_ok_sq(b.mean_ok, co);
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
            let d = min_d2.sqrt();
            if d >= min_delta {
                let score = b.count * min_d2;
                if score > best_score {
                    best_score = score;
                    best_bin = Some(bi);
                }
            }
        }

        if let Some(bi) = best_bin {
            centers.push(bins[bi].mean_lin);
        } else {
            break;
        }
    }

    // Final merge pass for any centers that converged closer than min_delta * 0.75
    let mut i = 0;
    while i < centers.len() {
        let mut j = i + 1;
        while j < centers.len() {
            if delta_e_ok(centers[i].to_oklab(), centers[j].to_oklab()) < min_delta * 0.75 {
                centers.remove(j);
            } else {
                j += 1;
            }
        }
        i += 1;
    }

    centers
}

fn kmeans_plus_plus(bins: &[WeightedBin], k: usize) -> Vec<LinearRgb> {
    let k = k.min(bins.len());
    if k == 0 {
        return Vec::new();
    }
    let mut centers = Vec::with_capacity(k);
    centers.push(bins[0].mean_lin);

    let mut min_d2 = vec![f32::MAX; bins.len()];
    for _ in 1..k {
        let last_ok = centers.last().unwrap().to_oklab();
        let mut best_idx = 0usize;
        let mut best_val = -1.0f32;
        for (i, b) in bins.iter().enumerate() {
            let d2 = delta_e_ok_sq(b.mean_ok, last_ok);
            if d2 < min_d2[i] {
                min_d2[i] = d2;
            }
            let score = b.count * min_d2[i];
            if score > best_val {
                best_val = score;
                best_idx = i;
            }
        }
        if best_val <= 1e-10 {
            break;
        }
        centers.push(bins[best_idx].mean_lin);
    }
    centers
}

fn refine_centers_lloyd(bins: &[WeightedBin], centers: &mut [LinearRgb], max_iters: usize) {
    let k = centers.len();
    if k == 0 || bins.is_empty() {
        return;
    }

    let mut center_ok: Vec<Oklab> = centers.iter().map(|c| c.to_oklab()).collect();
    let mut accum = vec![(0.0f32, 0.0f32, 0.0f32, 0.0f32); k];

    for _ in 0..max_iters {
        for a in &mut accum {
            *a = (0.0, 0.0, 0.0, 0.0);
        }
        for b in bins {
            let c_idx = nearest_center(b.mean_ok, &center_ok);
            let a = &mut accum[c_idx];
            a.0 += b.count;
            a.1 += b.sum_lin.r;
            a.2 += b.sum_lin.g;
            a.3 += b.sum_lin.b;
        }

        let mut max_shift = 0.0f32;
        for idx in 0..k {
            let (w, sr, sg, sb) = accum[idx];
            if w > 0.0 {
                let new_lin = LinearRgb::new(sr / w, sg / w, sb / w);
                let new_ok = new_lin.to_oklab();
                let shift = delta_e_ok(center_ok[idx], new_ok);
                if shift > max_shift {
                    max_shift = shift;
                }
                centers[idx] = new_lin;
                center_ok[idx] = new_ok;
            }
        }
        if max_shift < 1e-4 {
            break;
        }
    }
}

#[inline]
fn nearest_center(c: Oklab, centers: &[Oklab]) -> usize {
    let mut best = 0usize;
    let mut best_d2 = f32::MAX;
    for (i, &co) in centers.iter().enumerate() {
        let d2 = delta_e_ok_sq(c, co);
        if d2 < best_d2 {
            best_d2 = d2;
            best = i;
        }
    }
    best
}

fn deblend_aa_pixels(
    width: usize,
    height: usize,
    prep: &PreprocessedImage,
    palette: &[PaletteColor],
    labels: &mut [u32],
) {
    let orig = labels.to_vec();
    let mut updates: Vec<(usize, u32)> = Vec::new();

    for y in 1..(height - 1) {
        for x in 1..(width - 1) {
            let idx = y * width + x;
            let cur = orig[idx];
            if cur == 0 {
                continue;
            }

            let mut neighbor_labels = [0u32; 8];
            let mut n_count = 0usize;
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nidx = (y as isize + dy) as usize * width + (x as isize + dx) as usize;
                    let nl = orig[nidx];
                    if nl > 0 && !neighbor_labels[..n_count].contains(&nl) {
                        neighbor_labels[n_count] = nl;
                        n_count += 1;
                    }
                }
            }

            if n_count < 2 {
                continue;
            }

            // Skip if current label is identical to the majority of neighbors AND pixel matches it closely
            let pix_lin = prep.linear[idx];
            let cur_lin = palette[(cur - 1) as usize].linear;
            let cur_dist_sq = pix_lin.dist_sq(cur_lin);
            if cur_dist_sq < 0.0008 {
                continue;
            }

            let mut best_label = cur;
            let mut best_residual_sq = cur_dist_sq * 0.85;

            for i in 0..n_count {
                let la = neighbor_labels[i];
                for j in (i + 1)..n_count {
                    let lb = neighbor_labels[j];
                    if la == cur || lb == cur {
                        continue;
                    }
                    let ca = palette[(la - 1) as usize].linear;
                    let cb = palette[(lb - 1) as usize].linear;
                    let ab = cb.sub(ca);
                    let ab_len_sq = ab.dot(ab);
                    if ab_len_sq < 1e-6 {
                        continue;
                    }
                    let t = (pix_lin.sub(ca).dot(ab) / ab_len_sq).clamp(0.0, 1.0);
                    let proj = ca.lerp(cb, t);
                    let res_sq = pix_lin.dist_sq(proj);
                    if res_sq < best_residual_sq {
                        best_residual_sq = res_sq;
                        best_label = if t < 0.5 { la } else { lb };
                    }
                }
            }

            if best_label != cur {
                updates.push((idx, best_label));
            }
        }
    }

    for (idx, lbl) in updates {
        labels[idx] = lbl;
    }
}

fn apply_palette_overrides(
    palette: &mut [PaletteColor],
    labels: &mut [u32],
    overrides: &[crate::config::PaletteOverride],
) {
    let k = palette.len();
    let mut map: Vec<u32> = (0..=k as u32).collect();

    for ov in overrides {
        if ov.index >= k {
            continue;
        }
        let slot = ov.index + 1;
        if ov.transparent {
            palette[ov.index].transparent = true;
            map[slot] = 0;
        } else if let Some(target) = ov.merge_into {
            if target < k && target != ov.index {
                map[slot] = (target + 1) as u32;
                palette[ov.index].transparent = true;
            }
        }
        if let Some(hex) = &ov.color {
            if let Some(rgb) = Rgb8::from_hex(hex) {
                palette[ov.index].rgb = rgb;
                palette[ov.index].hex = rgb.to_hex();
                palette[ov.index].linear = rgb.to_linear();
                palette[ov.index].oklab = rgb.to_oklab();
            }
        }
    }

    // Resolve transitive merges safely
    for slot in 1..=k {
        let mut cur = map[slot];
        for _ in 0..k {
            if cur == 0 || map[cur as usize] == cur {
                break;
            }
            cur = map[cur as usize];
        }
        map[slot] = cur;
    }

    for l in labels.iter_mut() {
        if *l > 0 {
            *l = map[*l as usize];
        }
    }
}
