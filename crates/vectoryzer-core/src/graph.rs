use std::collections::HashMap;
use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::color::Vec2;
use crate::segment::{RegionMeta, SegmentedImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChainDir {
    Forward,
    Reverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HalfChainRef {
    pub chain_id: usize,
    pub dir: ChainDir,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeChain {
    pub id: usize,
    /// Region on the RIGHT when traversing `points` in Forward order (`0` = transparent/border).
    pub right_region: u32,
    /// Region on the LEFT when traversing `points` in Forward order (`0` = transparent/border).
    pub left_region: u32,
    pub start_junction: Option<usize>,
    pub end_junction: Option<usize>,
    pub is_closed: bool,
    /// Raw grid crack vertices (unsmoothed). If `is_closed`, `points[0] == points[len-1]`.
    pub raw_points: Vec<Vec2>,
    /// Refined vertices after sub-pixel AA shift & Taubin fairing.
    pub points: Vec<Vec2>,
    /// Indices into `points` that are pinned (junctions, border-clamped, structural 90° corners).
    pub pinned_indices: Vec<usize>,
    /// Indices into `points` marked as sharp corners (`C^0`).
    pub corner_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionLoops {
    pub region_id: u32,
    pub outer: Vec<HalfChainRef>,
    pub holes: Vec<Vec<HalfChainRef>>,
    pub parent_region: Option<u32>,
    pub containment_depth: usize,
}

#[derive(Debug, Clone)]
pub struct VectorGraph {
    pub width: usize,
    pub height: usize,
    pub junctions: Vec<Vec2>,
    pub chains: Vec<EdgeChain>,
    pub regions: Vec<RegionLoops>,
}

#[derive(Clone, Copy)]
struct CrackEdge {
    u: usize,
    v: usize,
    right: u32,
    left: u32,
}

pub fn build_vector_graph(seg: &SegmentedImage) -> VectorGraph {
    let w = seg.width;
    let h = seg.height;

    if w == 0 || h == 0 || seg.regions.is_empty() {
        return VectorGraph {
            width: w,
            height: h,
            junctions: Vec::new(),
            chains: Vec::new(),
            regions: Vec::new(),
        };
    }

    let stride = w + 1;
    let num_verts = (w + 1) * (h + 1);
    let label_at = |x: isize, y: isize| -> u32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            0
        } else {
            seg.region_map[y as usize * w + x as usize]
        }
    };
    let vid = |vx: usize, vy: usize| -> usize { vy * stride + vx };

    // Step 1: Collect all undirected crack edges with canonical region-on-RIGHT direction
    let mut edges: Vec<CrackEdge> = Vec::new();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); num_verts];

    // Horizontal edges: between (x, y-1) and (x, y), directed (x, y) -> (x+1, y)
    for y in 0..=h {
        for x in 0..w {
            let r = label_at(x as isize, y as isize);
            let l = label_at(x as isize, y as isize - 1);
            if r != l {
                let u = vid(x, y);
                let v = vid(x + 1, y);
                let eid = edges.len();
                edges.push(CrackEdge {
                    u,
                    v,
                    right: r,
                    left: l,
                });
                adj[u].push(eid);
                adj[v].push(eid);
            }
        }
    }

    // Vertical edges: between (x-1, y) and (x, y), directed (x, y+1) -> (x, y)
    for y in 0..h {
        for x in 0..=w {
            let r = label_at(x as isize, y as isize);
            let l = label_at(x as isize - 1, y as isize);
            if r != l {
                let u = vid(x, y + 1);
                let v = vid(x, y);
                let eid = edges.len();
                edges.push(CrackEdge {
                    u,
                    v,
                    right: r,
                    left: l,
                });
                adj[u].push(eid);
                adj[v].push(eid);
            }
        }
    }

    // Step 2: Identify junction vertices (degree > 0 and degree != 2)
    let mut junction_id_of_vert: HashMap<usize, usize> = HashMap::new();
    let mut junctions: Vec<Vec2> = Vec::new();
    for (v_idx, inc) in adj.iter().enumerate() {
        if !inc.is_empty() && inc.len() != 2 {
            let jid = junctions.len();
            let vx = (v_idx % stride) as f64;
            let vy = (v_idx / stride) as f64;
            junctions.push(Vec2::new(vx, vy));
            junction_id_of_vert.insert(v_idx, jid);
        }
    }

    let v_pos = |v_idx: usize| -> Vec2 {
        Vec2::new((v_idx % stride) as f64, (v_idx / stride) as f64)
    };

    // Step 3: Decompose all crack edges into maximal EdgeChains
    let mut used = vec![false; edges.len()];
    let mut chains: Vec<EdgeChain> = Vec::new();

    // 3a. First trace open chains starting at every junction vertex
    let mut sorted_jverts: Vec<usize> = junction_id_of_vert.keys().copied().collect();
    sorted_jverts.sort_unstable();

    for &start_v in &sorted_jverts {
        for &start_eid in &adj[start_v] {
            if used[start_eid] {
                continue;
            }
            used[start_eid] = true;
            let e0 = edges[start_eid];
            let (next_v, right_r, left_r) = if e0.u == start_v {
                (e0.v, e0.right, e0.left)
            } else {
                (e0.u, e0.left, e0.right)
            };

            let mut raw_points = vec![v_pos(start_v), v_pos(next_v)];
            let mut cur_v = next_v;

            while !junction_id_of_vert.contains_key(&cur_v) {
                let next_eid = adj[cur_v]
                    .iter()
                    .copied()
                    .find(|&eid| !used[eid])
                    .expect("degree-2 vertex must have an unused outgoing edge");
                used[next_eid] = true;
                let e = edges[next_eid];
                cur_v = if e.u == cur_v { e.v } else { e.u };
                raw_points.push(v_pos(cur_v));
            }

            let start_j = junction_id_of_vert[&start_v];
            let end_j = junction_id_of_vert[&cur_v];
            let cid = chains.len();
            let points = raw_points.clone();
            chains.push(EdgeChain {
                id: cid,
                right_region: right_r,
                left_region: left_r,
                start_junction: Some(start_j),
                end_junction: Some(end_j),
                is_closed: false,
                raw_points,
                points,
                pinned_indices: Vec::new(),
                corner_indices: Vec::new(),
            });
        }
    }

    // 3b. Trace remaining closed cycles (zero junctions on the cycle)
    for start_eid in 0..edges.len() {
        if used[start_eid] {
            continue;
        }
        used[start_eid] = true;
        let e0 = edges[start_eid];
        let start_v = e0.u;
        let mut cur_v = e0.v;
        let right_r = e0.right;
        let left_r = e0.left;

        let mut raw_points = vec![v_pos(start_v), v_pos(cur_v)];
        while cur_v != start_v {
            let next_eid = adj[cur_v]
                .iter()
                .copied()
                .find(|&eid| !used[eid])
                .expect("closed cycle degree-2 vertex must continue");
            used[next_eid] = true;
            let e = edges[next_eid];
            cur_v = if e.u == cur_v { e.v } else { e.u };
            raw_points.push(v_pos(cur_v));
        }

        let cid = chains.len();
        let points = raw_points.clone();
        chains.push(EdgeChain {
            id: cid,
            right_region: right_r,
            left_region: left_r,
            start_junction: None,
            end_junction: None,
            is_closed: true,
            raw_points,
            points,
            pinned_indices: Vec::new(),
            corner_indices: Vec::new(),
        });
    }

    // Step 4: Stitch directed half-chains per region into closed non-self-intersecting loops
    let num_regions = seg.regions.len();
    let mut region_half_chains: Vec<Vec<HalfChainRef>> = vec![Vec::new(); num_regions + 1];
    for ch in &chains {
        if ch.right_region > 0 {
            region_half_chains[ch.right_region as usize].push(HalfChainRef {
                chain_id: ch.id,
                dir: ChainDir::Forward,
            });
        }
        if ch.left_region > 0 {
            region_half_chains[ch.left_region as usize].push(HalfChainRef {
                chain_id: ch.id,
                dir: ChainDir::Reverse,
            });
        }
    }

    let mut regions_loops: Vec<RegionLoops> = Vec::with_capacity(num_regions);
    for meta in &seg.regions {
        let rid = meta.id;
        let hcs = &region_half_chains[rid as usize];
        let stitched = stitch_region_loops(hcs, &chains);

        let mut outer: Option<Vec<HalfChainRef>> = None;
        let mut outer_area = f64::NEG_INFINITY;
        let mut holes: Vec<Vec<HalfChainRef>> = Vec::new();

        for lp in stitched {
            let area = loop_signed_area(&lp, &chains);
            if area > 0.0 && area > outer_area {
                if let Some(prev) = outer.replace(lp) {
                    holes.push(prev);
                }
                outer_area = area;
            } else {
                holes.push(lp);
            }
        }

        regions_loops.push(RegionLoops {
            region_id: rid,
            outer: outer.unwrap_or_default(),
            holes,
            parent_region: None,
            containment_depth: 0,
        });
    }

    // Step 5: Compute containment hierarchy (parent_region & containment_depth) for Stacked mode
    compute_containment(&seg.regions, &chains, &mut regions_loops);

    VectorGraph {
        width: w,
        height: h,
        junctions,
        chains,
        regions: regions_loops,
    }
}

fn stitch_region_loops(hcs: &[HalfChainRef], chains: &[EdgeChain]) -> Vec<Vec<HalfChainRef>> {
    let mut loops = Vec::new();
    let mut used = vec![false; hcs.len()];

    // Closed 1-chain loops first
    for (i, &hc) in hcs.iter().enumerate() {
        if chains[hc.chain_id].is_closed {
            used[i] = true;
            loops.push(vec![hc]);
        }
    }

    // Map start_junction -> list of indices in `hcs`
    let mut by_start_j: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &hc) in hcs.iter().enumerate() {
        if used[i] {
            continue;
        }
        let ch = &chains[hc.chain_id];
        let sj = match hc.dir {
            ChainDir::Forward => ch.start_junction.unwrap(),
            ChainDir::Reverse => ch.end_junction.unwrap(),
        };
        by_start_j.entry(sj).or_default().push(i);
    }

    for start_i in 0..hcs.len() {
        if used[start_i] {
            continue;
        }
        used[start_i] = true;
        let mut current_loop = vec![hcs[start_i]];
        let first_j = half_chain_start_junction(hcs[start_i], chains);
        let mut cur_hc = hcs[start_i];

        loop {
            let cur_end_j = half_chain_end_junction(cur_hc, chains);
            if cur_end_j == first_j {
                // Can we close here, or if there are multiple loops through first_j pick tightest turn?
                // Always verify if another unused branch at cur_end_j forms a tighter right turn,
                // EXCEPT if cur_end_j == first_j and only one loop or we already closed cleanly.
                // Check unused candidates at cur_end_j:
                let has_unused_here = by_start_j
                    .get(&cur_end_j)
                    .map(|v| v.iter().any(|&idx| !used[idx]))
                    .unwrap_or(false);
                if !has_unused_here {
                    break;
                }
                // Pick tightest CCW turn among (closing back to hcs[start_i], unused outgoing)
                let d_in = half_chain_end_dir(cur_hc, chains);
                let close_dir = half_chain_start_dir(hcs[start_i], chains);
                let close_ang = ccw_sweep_angle(d_in, close_dir);

                let mut best_idx = None;
                let mut best_ang = close_ang;
                if let Some(cands) = by_start_j.get(&cur_end_j) {
                    for &idx in cands {
                        if !used[idx] {
                            let cand_dir = half_chain_start_dir(hcs[idx], chains);
                            let ang = ccw_sweep_angle(d_in, cand_dir);
                            if ang < best_ang {
                                best_ang = ang;
                                best_idx = Some(idx);
                            }
                        }
                    }
                }
                if let Some(next_i) = best_idx {
                    used[next_i] = true;
                    cur_hc = hcs[next_i];
                    current_loop.push(cur_hc);
                    continue;
                } else {
                    break;
                }
            }

            let cands = by_start_j
                .get(&cur_end_j)
                .expect("junction must have outgoing half-chain for region");
            let d_in = half_chain_end_dir(cur_hc, chains);
            let mut best_idx = None;
            let mut best_ang = f64::INFINITY;
            for &idx in cands {
                if !used[idx] {
                    let cand_dir = half_chain_start_dir(hcs[idx], chains);
                    let ang = ccw_sweep_angle(d_in, cand_dir);
                    if ang < best_ang {
                        best_ang = ang;
                        best_idx = Some(idx);
                    }
                }
            }
            let next_i = best_idx.expect("unused outgoing half-chain must exist to close loop");
            used[next_i] = true;
            cur_hc = hcs[next_i];
            current_loop.push(cur_hc);
        }

        loops.push(current_loop);
    }

    loops
}

#[inline]
fn half_chain_start_junction(hc: HalfChainRef, chains: &[EdgeChain]) -> usize {
    let ch = &chains[hc.chain_id];
    match hc.dir {
        ChainDir::Forward => ch.start_junction.unwrap(),
        ChainDir::Reverse => ch.end_junction.unwrap(),
    }
}

#[inline]
fn half_chain_end_junction(hc: HalfChainRef, chains: &[EdgeChain]) -> usize {
    let ch = &chains[hc.chain_id];
    match hc.dir {
        ChainDir::Forward => ch.end_junction.unwrap(),
        ChainDir::Reverse => ch.start_junction.unwrap(),
    }
}

#[inline]
fn half_chain_start_dir(hc: HalfChainRef, chains: &[EdgeChain]) -> Vec2 {
    let pts = &chains[hc.chain_id].raw_points;
    match hc.dir {
        ChainDir::Forward => pts[1].sub(pts[0]),
        ChainDir::Reverse => pts[pts.len() - 2].sub(pts[pts.len() - 1]),
    }
}

#[inline]
fn half_chain_end_dir(hc: HalfChainRef, chains: &[EdgeChain]) -> Vec2 {
    let pts = &chains[hc.chain_id].raw_points;
    match hc.dir {
        ChainDir::Forward => pts[pts.len() - 1].sub(pts[pts.len() - 2]),
        ChainDir::Reverse => pts[0].sub(pts[1]),
    }
}

/// Counter-clockwise sweep angle in screen coordinates (`+x` right, `+y` down)
/// from `-d_in` (pointing backward along incoming edge) to `d_out`.
#[inline]
fn ccw_sweep_angle(d_in: Vec2, d_out: Vec2) -> f64 {
    let back_ang = (-d_in.y).atan2(-d_in.x);
    let out_ang = d_out.y.atan2(d_out.x);
    let diff = (back_ang - out_ang).rem_euclid(TAU);
    if diff < 1e-9 { TAU } else { diff }
}

pub fn loop_raw_polygon(lp: &[HalfChainRef], chains: &[EdgeChain]) -> Vec<Vec2> {
    let mut poly = Vec::new();
    for &hc in lp {
        let pts = &chains[hc.chain_id].raw_points;
        match hc.dir {
            ChainDir::Forward => {
                for &p in &pts[..pts.len().saturating_sub(1)] {
                    poly.push(p);
                }
            }
            ChainDir::Reverse => {
                for &p in pts[1..].iter().rev() {
                    poly.push(p);
                }
            }
        }
    }
    poly
}

pub fn polygon_signed_area(poly: &[Vec2]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    0.5 * sum
}

pub fn loop_signed_area(lp: &[HalfChainRef], chains: &[EdgeChain]) -> f64 {
    polygon_signed_area(&loop_raw_polygon(lp, chains))
}

fn point_in_polygon(p: Vec2, poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let pi = poly[i];
        let pj = poly[j];
        if ((pi.y > p.y) != (pj.y > p.y))
            && (p.x < (pj.x - pi.x) * (p.y - pi.y) / (pj.y - pi.y) + pi.x)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn compute_containment(
    metas: &[RegionMeta],
    chains: &[EdgeChain],
    loops: &mut [RegionLoops],
) {
    let n = metas.len();
    if n == 0 {
        return;
    }
    let outer_polys: Vec<Vec<Vec2>> = loops
        .iter()
        .map(|rl| loop_raw_polygon(&rl.outer, chains))
        .collect();
    let sample_pts: Vec<Vec2> = outer_polys
        .iter()
        .map(|poly| {
            if poly.len() >= 2 {
                // Pick midpoint slightly shifted inside from first edge (region is on RIGHT)
                let a = poly[0];
                let b = poly[1];
                let d = b.sub(a).normalized();
                // Right-hand normal in screen coords is (-d.y, d.x)
                Vec2::new((a.x + b.x) * 0.5 - d.y * 0.25, (a.y + b.y) * 0.5 + d.x * 0.25)
            } else {
                Vec2::new(0.0, 0.0)
            }
        })
        .collect();

    for i in 0..n {
        let p = sample_pts[i];
        let mut best_parent: Option<usize> = None;
        let mut best_area = usize::MAX;
        let my_area = metas[i].pixel_area;

        for j in 0..n {
            if i == j || metas[j].pixel_area <= my_area {
                continue;
            }
            let bb = &metas[j].bbox;
            if p.x < bb.min_x as f64
                || p.x > bb.max_x as f64
                || p.y < bb.min_y as f64
                || p.y > bb.max_y as f64
            {
                continue;
            }
            if metas[j].pixel_area < best_area && point_in_polygon(p, &outer_polys[j]) {
                best_area = metas[j].pixel_area;
                best_parent = Some(j);
            }
        }
        loops[i].parent_region = best_parent.map(|j| metas[j].id);
    }

    // Compute containment depth
    for i in 0..n {
        let mut depth = 0usize;
        let mut cur = loops[i].parent_region;
        let mut guard = 0usize;
        while let Some(pid) = cur {
            depth += 1;
            cur = loops[(pid - 1) as usize].parent_region;
            guard += 1;
            if guard > n {
                break;
            }
        }
        loops[i].containment_depth = depth;
    }
}

impl VectorGraph {
    /// Verifies all planar vector graph topological invariants.
    /// Useful in tests and debug assertions.
    pub fn validate_topology(&self, seg: &SegmentedImage) -> Result<(), String> {
        let mut forward_seen = vec![false; self.chains.len()];
        let mut reverse_seen = vec![false; self.chains.len()];

        for (idx, rl) in self.regions.iter().enumerate() {
            let meta = &seg.regions[idx];
            if rl.region_id != meta.id {
                return Err(format!("region id mismatch: {} vs {}", rl.region_id, meta.id));
            }
            if rl.outer.is_empty() {
                return Err(format!("region {} has empty outer loop", rl.region_id));
            }

            let outer_area = loop_signed_area(&rl.outer, &self.chains);
            if outer_area <= 0.0 {
                return Err(format!(
                    "region {} outer loop has non-positive area: {outer_area}",
                    rl.region_id
                ));
            }

            let mut total_area = outer_area;
            for (hi, h) in rl.holes.iter().enumerate() {
                let ha = loop_signed_area(h, &self.chains);
                if ha >= 0.0 {
                    return Err(format!(
                        "region {} hole {hi} has non-negative area: {ha}",
                        rl.region_id
                    ));
                }
                total_area += ha;
            }

            if (total_area - meta.pixel_area as f64).abs() > 1e-6 {
                return Err(format!(
                    "region {} area mismatch: graph={total_area}, pixels={}",
                    rl.region_id, meta.pixel_area
                ));
            }

            let all_loops = std::iter::once(&rl.outer).chain(rl.holes.iter());
            for lp in all_loops {
                for (k, &hc) in lp.iter().enumerate() {
                    let ch = &self.chains[hc.chain_id];
                    match hc.dir {
                        ChainDir::Forward => {
                            if ch.right_region != rl.region_id {
                                return Err("forward half-chain right_region mismatch".into());
                            }
                            if forward_seen[hc.chain_id] {
                                return Err("duplicate forward half-chain usage".into());
                            }
                            forward_seen[hc.chain_id] = true;
                        }
                        ChainDir::Reverse => {
                            if ch.left_region != rl.region_id {
                                return Err("reverse half-chain left_region mismatch".into());
                            }
                            if reverse_seen[hc.chain_id] {
                                return Err("duplicate reverse half-chain usage".into());
                            }
                            reverse_seen[hc.chain_id] = true;
                        }
                    }

                    // Check continuity to next half-chain in loop
                    let next_hc = lp[(k + 1) % lp.len()];
                    let end_pt = match hc.dir {
                        ChainDir::Forward => *ch.raw_points.last().unwrap(),
                        ChainDir::Reverse => ch.raw_points[0],
                    };
                    let nch = &self.chains[next_hc.chain_id];
                    let next_start_pt = match next_hc.dir {
                        ChainDir::Forward => nch.raw_points[0],
                        ChainDir::Reverse => *nch.raw_points.last().unwrap(),
                    };
                    if end_pt.dist(next_start_pt) > 1e-9 {
                        return Err(format!(
                            "region {} loop discontinuity: {:?} -> {:?}",
                            rl.region_id, end_pt, next_start_pt
                        ));
                    }
                }
            }
        }

        // Verify every half-chain bordering a non-zero region was used exactly once
        for ch in &self.chains {
            if ch.right_region > 0 && !forward_seen[ch.id] {
                return Err(format!("unused forward half-chain {}", ch.id));
            }
            if ch.left_region > 0 && !reverse_seen[ch.id] {
                return Err(format!("unused reverse half-chain {}", ch.id));
            }
        }

        Ok(())
    }
}
