import { useState } from 'react';
import { Check, Copy, Download, X } from 'lucide-react';
import { exportSession } from '../api';

type ExportFormat = 'svg' | 'pdf' | 'eps' | 'dxf' | 'png';

interface ExportModalProps {
  sessionId: string;
  svgPreview: string;
  onClose: () => void;
}

const FORMAT_INFO: Record<ExportFormat, { title: string; subtitle: string }> = {
  svg: { title: 'SVG', subtitle: 'Web, Figma, Illustrator, Inkscape' },
  pdf: { title: 'PDF 1.4', subtitle: 'Print-ready vector document' },
  eps: { title: 'EPS', subtitle: 'Legacy print & vector workflows' },
  dxf: { title: 'DXF (R2000)', subtitle: 'CAD, Laser cutters & CNC' },
  png: { title: 'PNG', subtitle: 'Hi-DPI clean rasterized export' },
};

export function ExportModal({ sessionId, svgPreview, onClose }: ExportModalProps) {
  const [format, setFormat] = useState<ExportFormat>('svg');
  const [precision, setPrecision] = useState(2);
  const [nativePrimitives, setNativePrimitives] = useState(true);
  const [dxfDedup, setDxfDedup] = useState(true);
  const [dxfFlatten, setDxfFlatten] = useState(false);
  const [pngScale, setPngScale] = useState(2);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleDownload = async () => {
    setBusy(true);
    setError(null);
    try {
      const blob = await exportSession(sessionId, {
        format,
        svg_options: {
          precision,
          native_primitives: nativePrimitives,
          include_xml_header: true,
        },
        dxf_options: {
          deduplicate_shared_edges: dxfDedup,
          flatten_to_polylines: dxfFlatten,
          polyline_step_px: 0.5,
        },
        png_scale: pngScale,
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `vectoryzer.${format}`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Export failed');
    } finally {
      setBusy(false);
    }
  };

  const handleCopySvg = async () => {
    await navigator.clipboard.writeText(svgPreview);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <h2>Export Vector Artwork</h2>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="format-grid">
          {(Object.keys(FORMAT_INFO) as ExportFormat[]).map((fmt) => (
            <button
              key={fmt}
              type="button"
              className={`format-card ${format === fmt ? 'active' : ''}`}
              onClick={() => setFormat(fmt)}
            >
              <div className="format-title">{FORMAT_INFO[fmt].title}</div>
              <div className="format-sub">{FORMAT_INFO[fmt].subtitle}</div>
            </button>
          ))}
        </div>

        <div className="export-options">
          {format === 'svg' && (
            <>
              <div className="control-row">
                <label className="control-label">
                  <span>Coordinate Precision</span>
                  <span className="value-badge">{precision} decimals</span>
                </label>
                <input
                  type="range"
                  min={1}
                  max={4}
                  value={precision}
                  onChange={(e) => setPrecision(Number(e.target.value))}
                />
              </div>
              <label className="toggle-row">
                <input
                  type="checkbox"
                  checked={nativePrimitives}
                  onChange={(e) => setNativePrimitives(e.target.checked)}
                />
                <span>Emit Native &lt;circle&gt;, &lt;ellipse&gt;, &lt;rect&gt; Tags</span>
              </label>
            </>
          )}

          {format === 'dxf' && (
            <>
              <label className="toggle-row">
                <input
                  type="checkbox"
                  checked={dxfDedup}
                  onChange={(e) => setDxfDedup(e.target.checked)}
                />
                <span>Deduplicate Shared Edges (Single Cut Line for Laser/CNC)</span>
              </label>
              <label className="toggle-row">
                <input
                  type="checkbox"
                  checked={dxfFlatten}
                  onChange={(e) => setDxfFlatten(e.target.checked)}
                />
                <span>Flatten Curves to LWPOLYLINE (for older CAD tools)</span>
              </label>
            </>
          )}

          {format === 'png' && (
            <div className="control-row">
              <span className="control-label">Resolution Scale</span>
              <div className="scale-pills">
                {[1, 2, 4, 8].map((s) => (
                  <button
                    key={s}
                    type="button"
                    className={`chip-btn ${pngScale === s ? 'active' : ''}`}
                    onClick={() => setPngScale(s)}
                  >
                    {s}x
                  </button>
                ))}
              </div>
            </div>
          )}

          {(format === 'pdf' || format === 'eps') && (
            <p className="export-note">
              Exports crisp cubic Bézier paths with exact even-odd hole winding and Y-up print
              coordinates.
            </p>
          )}
        </div>

        {error && <div className="error-banner">{error}</div>}

        <div className="modal-foot">
          {format === 'svg' && (
            <button type="button" className="btn-secondary" onClick={handleCopySvg}>
              {copied ? <Check size={14} /> : <Copy size={14} />}
              <span>{copied ? 'Copied SVG' : 'Copy SVG Code'}</span>
            </button>
          )}
          <button type="button" className="btn-primary" disabled={busy} onClick={handleDownload}>
            <Download size={14} />
            <span>{busy ? 'Generating…' : `Download .${format}`}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
