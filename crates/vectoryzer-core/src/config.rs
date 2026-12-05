use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Logo,
    Illustration,
    Photo,
    BlackAndWhite,
    Cad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawStyle {
    FillShapes,
    StrokeOutlines,
    StrokeEdges,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackingMode {
    Cutout,
    Stacked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    Color,
    Layer,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowedCurves {
    pub lines: bool,
    pub quadratic: bool,
    pub cubic: bool,
    pub circular_arcs: bool,
    pub elliptical_arcs: bool,
}

impl Default for AllowedCurves {
    fn default() -> Self {
        Self {
            lines: true,
            quadratic: true,
            cubic: true,
            circular_arcs: true,
            elliptical_arcs: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GapFillerConfig {
    pub enabled: bool,
    pub stroke_width: f32,
}

impl Default for GapFillerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            stroke_width: 0.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteOverride {
    pub index: usize,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default)]
    pub merge_into: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VectorizeConfig {
    pub max_colors: Option<usize>,
    pub auto_color_delta_e: f32,
    pub denoise_strength: f32,
    pub deblend_aa: bool,
    pub subpixel_refinement: bool,
    pub alpha_threshold: u8,
    pub min_speckle_area: usize,
    pub curve_tolerance: f32,
    pub corner_threshold_deg: f32,
    pub smooth_iterations: usize,
    pub allowed_curves: AllowedCurves,
    pub fit_primitives: bool,
    pub draw_style: DrawStyle,
    pub stacking_mode: StackingMode,
    pub gap_filler: GapFillerConfig,
    pub group_by: GroupBy,
    pub coord_precision: u8,
    pub remove_background: bool,
    pub palette_overrides: Vec<PaletteOverride>,
    pub compute_quality: bool,
}

impl Default for VectorizeConfig {
    fn default() -> Self {
        Self::from_preset(Preset::Logo)
    }
}

impl VectorizeConfig {
    pub fn from_preset(preset: Preset) -> Self {
        match preset {
            Preset::Logo => Self {
                max_colors: None,
                auto_color_delta_e: 0.028,
                denoise_strength: 0.15,
                deblend_aa: true,
                subpixel_refinement: true,
                alpha_threshold: 128,
                min_speckle_area: 4,
                curve_tolerance: 0.65,
                corner_threshold_deg: 55.0,
                smooth_iterations: 3,
                allowed_curves: AllowedCurves::default(),
                fit_primitives: true,
                draw_style: DrawStyle::FillShapes,
                stacking_mode: StackingMode::Cutout,
                gap_filler: GapFillerConfig {
                    enabled: true,
                    stroke_width: 0.5,
                },
                group_by: GroupBy::Color,
                coord_precision: 2,
                remove_background: false,
                palette_overrides: Vec::new(),
                compute_quality: true,
            },
            Preset::Illustration => Self {
                max_colors: None,
                auto_color_delta_e: 0.030,
                denoise_strength: 0.25,
                deblend_aa: true,
                subpixel_refinement: true,
                alpha_threshold: 128,
                min_speckle_area: 6,
                curve_tolerance: 0.85,
                corner_threshold_deg: 58.0,
                smooth_iterations: 4,
                allowed_curves: AllowedCurves::default(),
                fit_primitives: true,
                draw_style: DrawStyle::FillShapes,
                stacking_mode: StackingMode::Cutout,
                gap_filler: GapFillerConfig {
                    enabled: true,
                    stroke_width: 0.6,
                },
                group_by: GroupBy::Color,
                coord_precision: 2,
                remove_background: false,
                palette_overrides: Vec::new(),
                compute_quality: true,
            },
            Preset::Photo => Self {
                max_colors: Some(32),
                auto_color_delta_e: 0.035,
                denoise_strength: 0.55,
                deblend_aa: false,
                subpixel_refinement: true,
                alpha_threshold: 128,
                min_speckle_area: 12,
                curve_tolerance: 1.15,
                corner_threshold_deg: 65.0,
                smooth_iterations: 5,
                allowed_curves: AllowedCurves {
                    circular_arcs: false,
                    elliptical_arcs: false,
                    ..AllowedCurves::default()
                },
                fit_primitives: false,
                draw_style: DrawStyle::FillShapes,
                stacking_mode: StackingMode::Stacked,
                gap_filler: GapFillerConfig {
                    enabled: true,
                    stroke_width: 0.75,
                },
                group_by: GroupBy::Color,
                coord_precision: 2,
                remove_background: false,
                palette_overrides: Vec::new(),
                compute_quality: true,
            },
            Preset::BlackAndWhite => Self {
                max_colors: Some(2),
                auto_color_delta_e: 0.12,
                denoise_strength: 0.2,
                deblend_aa: true,
                subpixel_refinement: true,
                alpha_threshold: 128,
                min_speckle_area: 4,
                curve_tolerance: 0.6,
                corner_threshold_deg: 52.0,
                smooth_iterations: 3,
                allowed_curves: AllowedCurves::default(),
                fit_primitives: true,
                draw_style: DrawStyle::FillShapes,
                stacking_mode: StackingMode::Cutout,
                gap_filler: GapFillerConfig {
                    enabled: false,
                    stroke_width: 0.0,
                },
                group_by: GroupBy::Color,
                coord_precision: 2,
                remove_background: false,
                palette_overrides: Vec::new(),
                compute_quality: true,
            },
            Preset::Cad => Self {
                max_colors: Some(16),
                auto_color_delta_e: 0.030,
                denoise_strength: 0.1,
                deblend_aa: true,
                subpixel_refinement: true,
                alpha_threshold: 128,
                min_speckle_area: 3,
                curve_tolerance: 0.5,
                corner_threshold_deg: 42.0,
                smooth_iterations: 2,
                allowed_curves: AllowedCurves::default(),
                fit_primitives: true,
                draw_style: DrawStyle::StrokeEdges,
                stacking_mode: StackingMode::Cutout,
                gap_filler: GapFillerConfig {
                    enabled: false,
                    stroke_width: 0.0,
                },
                group_by: GroupBy::Color,
                coord_precision: 3,
                remove_background: false,
                palette_overrides: Vec::new(),
                compute_quality: true,
            },
        }
    }
}
