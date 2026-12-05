import { useState } from 'react';
import { ChevronDown, ChevronRight, Eye, EyeOff, GitMerge, RotateCcw } from 'lucide-react';
import { PRESET_META, configFromPreset } from '../presets';
import type {
  DrawStyle,
  GroupBy,
  PaletteColor,
  PaletteOverride,
  PresetName,
  StackingMode,
  VectorizeConfig,
} from '../types';

interface ControlPanelProps {
  config: VectorizeConfig;
  activePreset: PresetName | null;
  palette: PaletteColor[];
  onPresetSelect: (preset: PresetName) => void;
  onConfigChange: (next: VectorizeConfig) => void;
}

export function ControlPanel({
  config,
  activePreset,
  palette,
  onPresetSelect,
  onConfigChange,
}: ControlPanelProps) {
  const [openSections, setOpenSections] = useState<Record<string, boolean>>({
    presets: true,
    palette: true,
    geometry: true,
    curves: false,
    output: true,
    cleanup: false,
  });
  const [mergeSource, setMergeSource] = useState<number | null>(null);

  const toggle = (key: string) =>
    setOpenSections((prev) => ({ ...prev, [key]: !prev[key] }));

  const updateOverride = (index: number, patch: Partial<PaletteOverride>) => {
    const existing = config.palette_overrides.find((o) => o.index === index);
    const nextList = config.palette_overrides.filter((o) => o.index !== index);
    const merged: PaletteOverride = {
      index,
      color: existing?.color ?? null,
      transparent: existing?.transparent ?? false,
      merge_into: existing?.merge_into ?? null,
      ...patch,
    };
    if (merged.color || merged.transparent || merged.merge_into !== null) {
      nextList.push(merged);
    }
    onConfigChange({ ...config, palette_overrides: nextList });
  };

  return (
    <aside className="control-panel">
      {/* Presets */}
      <section className="panel-section">
        <button type="button" className="section-head" onClick={() => toggle('presets')}>
          <span>Preset Mode</span>
          {openSections.presets ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        {openSections.presets && (
          <div className="preset-grid">
            {(Object.keys(PRESET_META) as PresetName[]).map((p) => (
              <button
                key={p}
                type="button"
                className={`preset-card ${activePreset === p ? 'active' : ''}`}
                onClick={() => onPresetSelect(p)}
              >
                <div className="preset-name">{PRESET_META[p].label}</div>
                <div className="preset-desc">{PRESET_META[p].desc}</div>
              </button>
            ))}
          </div>
        )}
      </section>

      {/* Palette */}
      <section className="panel-section">
        <button type="button" className="section-head" onClick={() => toggle('palette')}>
          <span>Color Palette ({palette.length})</span>
          {openSections.palette ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        {openSections.palette && (
          <div className="section-body">
            <div className="control-row">
              <label className="control-label">
                <span>Max Colors</span>
                <span className="value-badge">
                  {config.max_colors === null ? 'Auto' : config.max_colors}
                </span>
              </label>
              <div className="inline-controls">
                <label className="check-pill">
                  <input
                    type="checkbox"
                    checked={config.max_colors === null}
                    onChange={(e) =>
                      onConfigChange({
                        ...config,
                        max_colors: e.target.checked ? null : Math.max(2, palette.length || 8),
                        palette_overrides: [],
                      })
                    }
                  />
                  <span>Auto</span>
                </label>
                {config.max_colors !== null && (
                  <input
                    type="range"
                    min={2}
                    max={64}
                    value={config.max_colors}
                    onChange={(e) =>
                      onConfigChange({
                        ...config,
                        max_colors: Number(e.target.value),
                        palette_overrides: [],
                      })
                    }
                  />
                )}
              </div>
            </div>

            {config.palette_overrides.length > 0 && (
              <button
                type="button"
                className="reset-link"
                onClick={() => onConfigChange({ ...config, palette_overrides: [] })}
              >
                <RotateCcw size={12} /> Reset palette edits ({config.palette_overrides.length})
              </button>
            )}

            {mergeSource !== null && (
              <div className="merge-banner">
                Click target swatch to merge Color #{mergeSource + 1} into it (or{' '}
                <button type="button" onClick={() => setMergeSource(null)}>cancel</button>)
              </div>
            )}

            <div className="palette-list">
              {palette.map((c) => {
                const ov = config.palette_overrides.find((o) => o.index === c.index);
                const isHidden = ov?.transparent || c.transparent;
                const displayHex = ov?.color || c.hex;

                return (
                  <div
                    key={c.index}
                    className={`palette-item ${isHidden ? 'muted' : ''} ${
                      mergeSource === c.index ? 'merge-active' : ''
                    }`}
                    onClick={() => {
                      if (mergeSource !== null && mergeSource !== c.index) {
                        updateOverride(mergeSource, { merge_into: c.index, transparent: false });
                        setMergeSource(null);
                      }
                    }}
                  >
                    <label className="swatch-picker" title="Click to recolor">
                      <span className="swatch-box" style={{ backgroundColor: displayHex }} />
                      <input
                        type="color"
                        value={displayHex}
                        onChange={(e) => updateOverride(c.index, { color: e.target.value })}
                      />
                    </label>
                    <span className="palette-hex">{displayHex}</span>
                    <span className="palette-pct">{c.coverage_pct.toFixed(1)}%</span>
                    <div className="palette-actions">
                      <button
                        type="button"
                        className="mini-btn"
                        title={isHidden ? 'Show color' : 'Make transparent'}
                        onClick={(e) => {
                          e.stopPropagation();
                          updateOverride(c.index, { transparent: !isHidden, merge_into: null });
                        }}
                      >
                        {isHidden ? <EyeOff size={13} /> : <Eye size={13} />}
                      </button>
                      <button
                        type="button"
                        className="mini-btn"
                        title="Merge into another color"
                        onClick={(e) => {
                          e.stopPropagation();
                          setMergeSource(mergeSource === c.index ? null : c.index);
                        }}
                      >
                        <GitMerge size={13} />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </section>

      {/* Geometry & Smoothing */}
      <section className="panel-section">
        <button type="button" className="section-head" onClick={() => toggle('geometry')}>
          <span>Geometry &amp; Precision</span>
          {openSections.geometry ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        {openSections.geometry && (
          <div className="section-body">
            <div className="control-row">
              <label className="control-label">
                <span>Curve Fit Tolerance</span>
                <span className="value-badge">{config.curve_tolerance.toFixed(2)} px</span>
              </label>
              <input
                type="range"
                min={0.2}
                max={2.5}
                step={0.05}
                value={config.curve_tolerance}
                onChange={(e) =>
                  onConfigChange({ ...config, curve_tolerance: Number(e.target.value) })
                }
              />
            </div>

            <div className="control-row">
              <label className="control-label">
                <span>Corner Angle Threshold</span>
                <span className="value-badge">{Math.round(config.corner_threshold_deg)}°</span>
              </label>
              <input
                type="range"
                min={20}
                max={120}
                step={1}
                value={config.corner_threshold_deg}
                onChange={(e) =>
                  onConfigChange({ ...config, corner_threshold_deg: Number(e.target.value) })
                }
              />
            </div>

            <div className="control-row">
              <label className="control-label">
                <span>Taubin Smoothing</span>
                <span className="value-badge">{config.smooth_iterations} passes</span>
              </label>
              <input
                type="range"
                min={0}
                max={10}
                step={1}
                value={config.smooth_iterations}
                onChange={(e) =>
                  onConfigChange({ ...config, smooth_iterations: Number(e.target.value) })
                }
              />
            </div>

            <div className="control-row">
              <label className="control-label">
                <span>Min Speckle Area</span>
                <span className="value-badge">{config.min_speckle_area} px</span>
              </label>
              <input
                type="range"
                min={1}
                max={40}
                step={1}
                value={config.min_speckle_area}
                onChange={(e) =>
                  onConfigChange({ ...config, min_speckle_area: Number(e.target.value) })
                }
              />
            </div>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={config.fit_primitives}
                onChange={(e) => onConfigChange({ ...config, fit_primitives: e.target.checked })}
              />
              <span>Fit Exact Geometric Primitives (Circles, Ellipses, Rects)</span>
            </label>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={config.subpixel_refinement}
                onChange={(e) =>
                  onConfigChange({ ...config, subpixel_refinement: e.target.checked })
                }
              />
              <span>Sub-pixel Anti-Aliased Edge Refinement</span>
            </label>
          </div>
        )}
      </section>

      {/* Output & Gap Filler */}
      <section className="panel-section">
        <button type="button" className="section-head" onClick={() => toggle('output')}>
          <span>Draw Style &amp; Stacking</span>
          {openSections.output ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        {openSections.output && (
          <div className="section-body">
            <div className="control-row">
              <span className="control-label">Draw Style</span>
              <select
                value={config.draw_style}
                onChange={(e) =>
                  onConfigChange({ ...config, draw_style: e.target.value as DrawStyle })
                }
              >
                <option value="fill_shapes">Fill Shapes</option>
                <option value="stroke_outlines">Stroke Outlines</option>
                <option value="stroke_edges">Stroke Shared Edges (CAD)</option>
              </select>
            </div>

            <div className="control-row">
              <span className="control-label">Shape Stacking</span>
              <select
                value={config.stacking_mode}
                onChange={(e) =>
                  onConfigChange({ ...config, stacking_mode: e.target.value as StackingMode })
                }
              >
                <option value="cutout">Cut-out (Planar Holes)</option>
                <option value="stacked">Stacked (Back-to-Front)</option>
              </select>
            </div>

            <div className="control-row">
              <span className="control-label">SVG Grouping</span>
              <select
                value={config.group_by}
                onChange={(e) =>
                  onConfigChange({ ...config, group_by: e.target.value as GroupBy })
                }
              >
                <option value="color">By Color</option>
                <option value="layer">By Layer Depth</option>
                <option value="none">Flat</option>
              </select>
            </div>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={config.gap_filler.enabled}
                onChange={(e) =>
                  onConfigChange({
                    ...config,
                    gap_filler: { ...config.gap_filler, enabled: e.target.checked },
                  })
                }
              />
              <span>Internal Gap Filler (Anti-Seam)</span>
            </label>
            {config.gap_filler.enabled && (
              <div className="control-row">
                <label className="control-label">
                  <span>Gap Filler Width</span>
                  <span className="value-badge">{config.gap_filler.stroke_width.toFixed(2)} px</span>
                </label>
                <input
                  type="range"
                  min={0.1}
                  max={2.0}
                  step={0.1}
                  value={config.gap_filler.stroke_width}
                  onChange={(e) =>
                    onConfigChange({
                      ...config,
                      gap_filler: { ...config.gap_filler, stroke_width: Number(e.target.value) },
                    })
                  }
                />
              </div>
            )}
          </div>
        )}
      </section>

      {/* Curve Types */}
      <section className="panel-section">
        <button type="button" className="section-head" onClick={() => toggle('curves')}>
          <span>Allowed Curve Types</span>
          {openSections.curves ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        {openSections.curves && (
          <div className="section-body">
            {(
              [
                ['lines', 'Straight Lines'],
                ['circular_arcs', 'Circular Arcs'],
                ['elliptical_arcs', 'Elliptical Arcs'],
                ['cubic', 'Cubic Béziers'],
                ['quadratic', 'Quadratic Béziers'],
              ] as const
            ).map(([key, label]) => (
              <label key={key} className="toggle-row">
                <input
                  type="checkbox"
                  checked={config.allowed_curves[key]}
                  onChange={(e) =>
                    onConfigChange({
                      ...config,
                      allowed_curves: { ...config.allowed_curves, [key]: e.target.checked },
                    })
                  }
                />
                <span>{label}</span>
              </label>
            ))}
          </div>
        )}
      </section>

      {/* Preprocessing / Cleanup */}
      <section className="panel-section">
        <button type="button" className="section-head" onClick={() => toggle('cleanup')}>
          <span>Cleanup &amp; Background</span>
          {openSections.cleanup ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
        </button>
        {openSections.cleanup && (
          <div className="section-body">
            <div className="control-row">
              <label className="control-label">
                <span>Oklab Bilateral Denoise</span>
                <span className="value-badge">{Math.round(config.denoise_strength * 100)}%</span>
              </label>
              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={config.denoise_strength}
                onChange={(e) =>
                  onConfigChange({ ...config, denoise_strength: Number(e.target.value) })
                }
              />
            </div>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={config.deblend_aa}
                onChange={(e) => onConfigChange({ ...config, deblend_aa: e.target.checked })}
              />
              <span>De-blend Anti-Aliased Edge Pixels</span>
            </label>

            <label className="toggle-row">
              <input
                type="checkbox"
                checked={config.remove_background}
                onChange={(e) =>
                  onConfigChange({ ...config, remove_background: e.target.checked })
                }
              />
              <span>Auto-Remove Border Background</span>
            </label>

            <button
              type="button"
              className="btn-secondary full-width"
              onClick={() => onConfigChange(configFromPreset(activePreset ?? 'logo'))}
            >
              <RotateCcw size={13} /> Reset All Settings
            </button>
          </div>
        )}
      </section>
    </aside>
  );
}
