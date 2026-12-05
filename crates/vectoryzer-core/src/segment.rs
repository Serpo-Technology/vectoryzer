use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::color::{Rgb8, delta_e_ok};
use crate::quantize::{PaletteColor, QuantizedImage};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BBox {
    pub min_x: usize,
    pub min_y: usize,
    pub max_x: usize,
    pub max_y: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionMeta {
    pub id: u32,
    pub palette_index: usize,
    pub color: Rgb8,
    pub hex: String,
    pub pixel_area: usize,
    pub bbox: BBox,
}

#[derive(Debug, Clone)]
pub struct SegmentedImage {
    pub width: usize,
    pub height: usize,
    /// `0` = transparent, `1..=regions.len()` = region ID.
    pub region_map: Vec<u32>,
    pub regions: Vec<RegionMeta>,
}

pub fn segment_and_clean(
    quant: &QuantizedImage,
    min_speckle_area: usize,
) -> SegmentedImage {
    let width = quant.width;
    let height = quant.height;
    let total = width * height;

    if total == 0 {
        return SegmentedImage {
            width,
            height,
            region_map: Vec::new(),
            regions: Vec::new(),
        };
    }

    // Step 1: 4-connected component labeling
    let mut comp_map = vec![0u32; total];
    let mut comp_palette: Vec<u32> = vec![0]; // index 0 = transparent
    let mut comp_area: Vec<usize> = vec![0];
    let mut queue = VecDeque::new();

    for y in 0..height {
        for x in 0..width {
            let start = y * width + x;
            let lbl = quant.labels[start];
            if lbl == 0 || comp_map[start] != 0 {
                continue;
            }
            let cid = comp_palette.len() as u32;
            comp_palette.push(lbl);
            comp_area.push(0);
            comp_map[start] = cid;
            queue.push_back(start);

            let mut area = 0usize;
            while let Some(idx) = queue.pop_front() {
                area += 1;
                let cx = idx % width;
                let cy = idx / width;
                let neighbors = [
                    if cx > 0 { Some(idx - 1) } else { None },
                    if cx + 1 < width { Some(idx + 1) } else { None },
                    if cy > 0 { Some(idx - width) } else { None },
                    if cy + 1 < height { Some(idx + width) } else { None },
                ];
                for n in neighbors.into_iter().flatten() {
                    if comp_map[n] == 0 && quant.labels[n] == lbl {
                        comp_map[n] = cid;
                        queue.push_back(n);
                    }
                }
            }
            comp_area[cid as usize] = area;
        }
    }

    // Step 2: Iterative speckle absorption for components with area < min_speckle_area
    if min_speckle_area > 1 && comp_palette.len() > 1 {
        absorb_speckles(
            width,
            height,
            &mut comp_map,
            &mut comp_palette,
            &mut comp_area,
            &quant.palette,
            min_speckle_area,
        );
    }

    // Step 3: Canonical relabeling 1..=R
    let mut remap = vec![0u32; comp_palette.len()];
    let mut regions = Vec::new();

    for cid in 1..comp_palette.len() {
        if comp_area[cid] > 0 && comp_palette[cid] > 0 {
            let new_id = (regions.len() + 1) as u32;
            remap[cid] = new_id;
            let p_idx = (comp_palette[cid] - 1) as usize;
            let p = &quant.palette[p_idx];
            regions.push(RegionMeta {
                id: new_id,
                palette_index: p_idx,
                color: p.rgb,
                hex: p.hex.clone(),
                pixel_area: 0,
                bbox: BBox {
                    min_x: width,
                    min_y: height,
                    max_x: 0,
                    max_y: 0,
                },
            });
        }
    }

    let mut region_map = vec![0u32; total];
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let old = comp_map[idx] as usize;
            let rid = remap[old];
            region_map[idx] = rid;
            if rid > 0 {
                let r = &mut regions[(rid - 1) as usize];
                r.pixel_area += 1;
                r.bbox.min_x = r.bbox.min_x.min(x);
                r.bbox.min_y = r.bbox.min_y.min(y);
                r.bbox.max_x = r.bbox.max_x.max(x + 1);
                r.bbox.max_y = r.bbox.max_y.max(y + 1);
            }
        }
    }

    SegmentedImage {
        width,
        height,
        region_map,
        regions,
    }
}

fn absorb_speckles(
    width: usize,
    height: usize,
    comp_map: &mut [u32],
    comp_palette: &mut [u32],
    comp_area: &mut [usize],
    palette: &[PaletteColor],
    min_speckle_area: usize,
) {
    let num_comps = comp_palette.len();
    let mut pixels_by_comp: Vec<Vec<usize>> = vec![Vec::new(); num_comps];
    for (idx, &cid) in comp_map.iter().enumerate() {
        if cid > 0 {
            pixels_by_comp[cid as usize].push(idx);
        }
    }

    let mut small_ids: Vec<usize> = (1..num_comps)
        .filter(|&cid| comp_area[cid] > 0 && comp_area[cid] < min_speckle_area)
        .collect();
    small_ids.sort_by_key(|&cid| comp_area[cid]);

    for cid in small_ids {
        if comp_area[cid] == 0 || comp_area[cid] >= min_speckle_area {
            continue;
        }
        let my_pal = comp_palette[cid];
        if my_pal == 0 {
            continue;
        }
        let my_ok = palette[(my_pal - 1) as usize].oklab;

        // Count shared border edges with adjacent components
        let mut adj_edges: HashMap<u32, usize> = HashMap::new();
        for &idx in &pixels_by_comp[cid] {
            let x = idx % width;
            let y = idx / width;
            let neighbors = [
                if x > 0 { Some(idx - 1) } else { None },
                if x + 1 < width { Some(idx + 1) } else { None },
                if y > 0 { Some(idx - width) } else { None },
                if y + 1 < height { Some(idx + width) } else { None },
            ];
            for n in neighbors.into_iter().flatten() {
                let ncid = comp_map[n];
                if ncid as usize != cid {
                    *adj_edges.entry(ncid).or_insert(0) += 1;
                }
            }
        }

        let mut best_target: Option<u32> = None;
        let mut best_score = -1.0f32;
        let mut has_transparent_adj = false;

        for (&ncid, &edge_len) in &adj_edges {
            if ncid == 0 {
                has_transparent_adj = true;
                continue;
            }
            let npal = comp_palette[ncid as usize];
            if npal == 0 {
                continue;
            }
            let nok = palette[(npal - 1) as usize].oklab;
            let de = delta_e_ok(my_ok, nok);
            let score = (edge_len as f32) / (0.05 + de);
            if score > best_score {
                best_score = score;
                best_target = Some(ncid);
            }
        }

        let target = match best_target {
            Some(t) => t,
            None if has_transparent_adj => 0,
            None => continue,
        };

        let moved = std::mem::take(&mut pixels_by_comp[cid]);
        let moved_len = moved.len();
        for idx in moved {
            comp_map[idx] = target;
            if target > 0 {
                pixels_by_comp[target as usize].push(idx);
            }
        }
        comp_area[cid] = 0;
        if target > 0 {
            comp_area[target as usize] += moved_len;
        }
    }
}
