export type PresetName = 'logo' | 'illustration' | 'photo' | 'black_and_white' | 'cad';
export type DrawStyle = 'fill_shapes' | 'stroke_outlines' | 'stroke_edges';
export type StackingMode = 'cutout' | 'stacked';
export type GroupBy = 'color' | 'layer' | 'none';
export type ViewMode = 'split' | 'side_by_side' | 'vector' | 'wireframe';
export type BackdropKind = 'checker' | 'white' | 'dark' | 'slate';

export interface AllowedCurves {
  lines: boolean;
  quadratic: boolean;
  cubic: boolean;
  circular_arcs: boolean;
  elliptical_arcs: boolean;
}

export interface GapFillerConfig {
  enabled: boolean;
  stroke_width: number;
}

export interface PaletteOverride {
  index: number;
  color?: string | null;
  transparent: boolean;
  merge_into?: number | null;
}

export interface VectorizeConfig {
  max_colors: number | null;
  auto_color_delta_e: number;
  denoise_strength: number;
  deblend_aa: boolean;
  subpixel_refinement: boolean;
  alpha_threshold: number;
  min_speckle_area: number;
  curve_tolerance: number;
  corner_threshold_deg: number;
  smooth_iterations: number;
  allowed_curves: AllowedCurves;
  fit_primitives: boolean;
  draw_style: DrawStyle;
  stacking_mode: StackingMode;
  gap_filler: GapFillerConfig;
  group_by: GroupBy;
  coord_precision: number;
  remove_background: boolean;
  palette_overrides: PaletteOverride[];
  compute_quality: boolean;
}

export interface PaletteColor {
  index: number;
  rgb: { r: number; g: number; b: number };
  hex: string;
  pixel_count: number;
  coverage_pct: number;
  transparent: boolean;
}

export interface QualityMetrics {
  rmse: number;
  psnr_db: number;
  ssim: number;
  pixel_accuracy_pct: number;
}

export interface VectorMetrics {
  processing_ms: number;
  region_count: number;
  chain_count: number;
  junction_count: number;
  segment_count: number;
  primitive_count: number;
  circle_count: number;
  ellipse_count: number;
  rect_count: number;
  svg_bytes: number;
  quality: QualityMetrics | null;
}

export interface SampleInfo {
  id: string;
  name: string;
  description: string;
  width: number;
  height: number;
  recommended_preset: PresetName;
}

export interface VectorizeResult {
  session_id: string;
  width: number;
  height: number;
  svg: string;
  wireframe_svg: string;
  palette: PaletteColor[];
  metrics: VectorMetrics;
  config: VectorizeConfig;
}
