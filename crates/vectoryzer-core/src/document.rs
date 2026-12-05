use serde::{Deserialize, Serialize};

use crate::color::{Rgb8, Vec2};
use crate::fit::Segment;
use crate::graph::{ChainDir, HalfChainRef, RegionLoops};
use crate::primitives::GeometricPrimitive;
use crate::quantize::PaletteColor;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FittedChain {
    pub id: usize,
    pub right_region: u32,
    pub left_region: u32,
    pub is_closed: bool,
    pub segments: Vec<Segment>,
    pub primitive: Option<GeometricPrimitive>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorRegion {
    pub id: u32,
    pub palette_index: usize,
    pub color: Rgb8,
    pub hex: String,
    pub pixel_area: usize,
    pub outer: Vec<HalfChainRef>,
    pub holes: Vec<Vec<HalfChainRef>>,
    pub parent_region: Option<u32>,
    pub containment_depth: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QualityMetrics {
    pub rmse: f64,
    pub psnr_db: f64,
    pub ssim: f64,
    pub pixel_accuracy_pct: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VectorMetrics {
    pub processing_ms: f64,
    pub region_count: usize,
    pub chain_count: usize,
    pub junction_count: usize,
    pub segment_count: usize,
    pub primitive_count: usize,
    pub circle_count: usize,
    pub ellipse_count: usize,
    pub rect_count: usize,
    pub svg_bytes: usize,
    pub quality: Option<QualityMetrics>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorDocument {
    pub width: usize,
    pub height: usize,
    pub palette: Vec<PaletteColor>,
    pub junctions: Vec<Vec2>,
    pub chains: Vec<FittedChain>,
    pub regions: Vec<VectorRegion>,
    pub metrics: VectorMetrics,
}

impl VectorDocument {
    /// Expands a directed half-chain loop into oriented `Segment`s.
    pub fn expand_loop_segments(&self, loop_refs: &[HalfChainRef]) -> Vec<Segment> {
        let mut out = Vec::new();
        for &hc in loop_refs {
            let chain = &self.chains[hc.chain_id];
            match hc.dir {
                ChainDir::Forward => out.extend(chain.segments.iter().cloned()),
                ChainDir::Reverse => {
                    for seg in chain.segments.iter().rev() {
                        out.push(seg.reverse());
                    }
                }
            }
        }
        out
    }

    pub fn from_parts(
        width: usize,
        height: usize,
        palette: Vec<PaletteColor>,
        junctions: Vec<Vec2>,
        chains: Vec<FittedChain>,
        regions_meta: &[crate::segment::RegionMeta],
        region_loops: &[RegionLoops],
    ) -> Self {
        let regions: Vec<VectorRegion> = regions_meta
            .iter()
            .zip(region_loops.iter())
            .map(|(m, l)| VectorRegion {
                id: m.id,
                palette_index: m.palette_index,
                color: m.color,
                hex: m.hex.clone(),
                pixel_area: m.pixel_area,
                outer: l.outer.clone(),
                holes: l.holes.clone(),
                parent_region: l.parent_region,
                containment_depth: l.containment_depth,
            })
            .collect();

        let segment_count: usize = chains.iter().map(|c| c.segments.len()).sum();
        let mut circle_count = 0usize;
        let mut ellipse_count = 0usize;
        let mut rect_count = 0usize;
        for ch in &chains {
            if let Some(p) = &ch.primitive {
                match p {
                    GeometricPrimitive::Circle { .. } => circle_count += 1,
                    GeometricPrimitive::Ellipse { .. } => ellipse_count += 1,
                    GeometricPrimitive::RoundedRect { .. } => rect_count += 1,
                }
            }
        }

        let metrics = VectorMetrics {
            region_count: regions.len(),
            chain_count: chains.len(),
            junction_count: junctions.len(),
            segment_count,
            primitive_count: circle_count + ellipse_count + rect_count,
            circle_count,
            ellipse_count,
            rect_count,
            ..VectorMetrics::default()
        };

        Self {
            width,
            height,
            palette,
            junctions,
            chains,
            regions,
            metrics,
        }
    }
}
