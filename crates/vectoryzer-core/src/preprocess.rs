use std::collections::VecDeque;

use image::RgbaImage;
use rayon::prelude::*;

use crate::color::{LinearRgb, Oklab, Rgb8, delta_e_ok, delta_e_ok_sq};
use crate::config::VectorizeConfig;

#[derive(Debug, Clone)]
pub struct PreprocessedImage {
    pub width: usize,
    pub height: usize,
    /// Linear RGB per pixel (unpremultiplied / de-haloed where alpha < 255).
    pub linear: Vec<LinearRgb>,
    /// Oklab per pixel (computed from `linear`).
    pub oklab: Vec<Oklab>,
    /// Alpha per pixel (`0..=255`), potentially cleared by background removal.
    pub alpha: Vec<u8>,
}

pub fn preprocess(img: &RgbaImage, config: &VectorizeConfig) -> PreprocessedImage {
    let width = img.width() as usize;
    let height = img.height() as usize;
    let total = width * height;
    let raw = img.as_raw();

    let mut linear = Vec::with_capacity(total);
    let mut oklab = Vec::with_capacity(total);
    let mut alpha = Vec::with_capacity(total);

    for px in raw.chunks_exact(4) {
        let rgb = Rgb8::new(px[0], px[1], px[2]);
        let lin = rgb.to_linear();
        linear.push(lin);
        oklab.push(lin.to_oklab());
        alpha.push(px[3]);
    }

    // Alpha de-haloing for partially transparent pixels near opaque edges:
    // if a semi-transparent pixel is surrounded by opaque pixels, replace its RGB
    // with the strongest opaque neighbor's RGB to avoid dark/white fringe pollution.
    if total > 0 {
        let orig_lin = linear.clone();
        let orig_alpha = alpha.clone();
        for y in 0..height {
            for x in 0..width {
                let idx = y * width + x;
                let a = orig_alpha[idx];
                if a > 0 && a < 245 {
                    let mut best_a = a;
                    let mut best_lin = orig_lin[idx];
                    for dy in -1isize..=1 {
                        for dx in -1isize..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = x as isize + dx;
                            let ny = y as isize + dy;
                            if nx >= 0 && nx < width as isize && ny >= 0 && ny < height as isize {
                                let nidx = ny as usize * width + nx as usize;
                                let na = orig_alpha[nidx];
                                if na > best_a && na >= 240 {
                                    best_a = na;
                                    best_lin = orig_lin[nidx];
                                }
                            }
                        }
                    }
                    if best_a >= 240 {
                        linear[idx] = best_lin;
                        oklab[idx] = best_lin.to_oklab();
                    }
                }
            }
        }
    }

    // Optional border-connected background removal
    if config.remove_background && width > 0 && height > 0 {
        remove_border_background(width, height, &oklab, &mut alpha);
    }

    // Fast edge-preserving bilateral filter in Oklab space
    if config.denoise_strength > 0.01 && width > 2 && height > 2 {
        let radius: isize = if config.denoise_strength >= 0.45 { 2 } else { 1 };
        let sigma_color = 0.03 + 0.08 * config.denoise_strength.clamp(0.0, 1.0);
        let inv_two_sigma_c2 = 1.0 / (2.0 * sigma_color * sigma_color);
        let sigma_space = radius as f32 + 0.5;
        let inv_two_sigma_s2 = 1.0 / (2.0 * sigma_space * sigma_space);

        let src_ok = oklab.clone();
        let alpha_ref = &alpha;
        let alpha_thr = config.alpha_threshold;

        let filtered: Vec<Oklab> = (0..height)
            .into_par_iter()
            .flat_map(|y| {
                let mut row = Vec::with_capacity(width);
                for x in 0..width {
                    let idx = y * width + x;
                    let center = src_ok[idx];
                    if alpha_ref[idx] < alpha_thr {
                        row.push(center);
                        continue;
                    }
                    let mut sum_l = 0.0f32;
                    let mut sum_a = 0.0f32;
                    let mut sum_b = 0.0f32;
                    let mut sum_w = 0.0f32;

                    for dy in -radius..=radius {
                        let ny = y as isize + dy;
                        if ny < 0 || ny >= height as isize {
                            continue;
                        }
                        for dx in -radius..=radius {
                            let nx = x as isize + dx;
                            if nx < 0 || nx >= width as isize {
                                continue;
                            }
                            let nidx = ny as usize * width + nx as usize;
                            if alpha_ref[nidx] < alpha_thr {
                                continue;
                            }
                            let nc = src_ok[nidx];
                            let d2_c = delta_e_ok_sq(center, nc);
                            let d2_s = (dx * dx + dy * dy) as f32;
                            let w = (-d2_c * inv_two_sigma_c2 - d2_s * inv_two_sigma_s2).exp();
                            sum_l += nc.l * w;
                            sum_a += nc.a * w;
                            sum_b += nc.b * w;
                            sum_w += w;
                        }
                    }

                    if sum_w > 1e-6 {
                        row.push(Oklab::new(sum_l / sum_w, sum_a / sum_w, sum_b / sum_w));
                    } else {
                        row.push(center);
                    }
                }
                row
            })
            .collect();

        oklab = filtered;
        linear = oklab.par_iter().map(|c| c.to_linear()).collect();
    }

    PreprocessedImage {
        width,
        height,
        linear,
        oklab,
        alpha,
    }
}

fn remove_border_background(width: usize, height: usize, oklab: &[Oklab], alpha: &mut [u8]) {
    let corners = [
        0,
        width - 1,
        (height - 1) * width,
        height * width - 1,
    ];
    // Pick the most frequent corner color (or top-left if distinct)
    let mut bg_color = oklab[corners[0]];
    let mut best_votes = 0usize;
    for &c_idx in &corners {
        if alpha[c_idx] < 16 {
            continue;
        }
        let votes = corners
            .iter()
            .filter(|&&o| alpha[o] >= 16 && delta_e_ok(oklab[c_idx], oklab[o]) < 0.04)
            .count();
        if votes > best_votes {
            best_votes = votes;
            bg_color = oklab[c_idx];
        }
    }
    if best_votes == 0 {
        return;
    }

    let tol = 0.045;
    let total = width * height;
    let mut visited = vec![false; total];
    let mut queue = VecDeque::new();

    for x in 0..width {
        for &y in &[0, height - 1] {
            let idx = y * width + x;
            if !visited[idx] && alpha[idx] >= 16 && delta_e_ok(oklab[idx], bg_color) <= tol {
                visited[idx] = true;
                queue.push_back(idx);
            }
        }
    }
    for y in 0..height {
        for &x in &[0, width - 1] {
            let idx = y * width + x;
            if !visited[idx] && alpha[idx] >= 16 && delta_e_ok(oklab[idx], bg_color) <= tol {
                visited[idx] = true;
                queue.push_back(idx);
            }
        }
    }

    while let Some(idx) = queue.pop_front() {
        alpha[idx] = 0;
        let x = idx % width;
        let y = idx / width;
        let neighbors = [
            if x > 0 { Some(idx - 1) } else { None },
            if x + 1 < width { Some(idx + 1) } else { None },
            if y > 0 { Some(idx - width) } else { None },
            if y + 1 < height { Some(idx + width) } else { None },
        ];
        for n in neighbors.into_iter().flatten() {
            if !visited[n] && alpha[n] >= 16 && delta_e_ok(oklab[n], bg_color) <= tol {
                visited[n] = true;
                queue.push_back(n);
            }
        }
    }
}
