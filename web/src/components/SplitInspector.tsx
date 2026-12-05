import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Maximize2, ZoomIn, ZoomOut } from 'lucide-react';
import type { BackdropKind, ViewMode } from '../types';

interface SplitInspectorProps {
  originalUrl: string;
  svg: string;
  wireframeSvg: string;
  width: number;
  height: number;
  viewMode: ViewMode;
  isBusy: boolean;
}

export function SplitInspector({
  originalUrl,
  svg,
  wireframeSvg,
  width,
  height,
  viewMode,
  isBusy,
}: SplitInspectorProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [splitPct, setSplitPct] = useState(50);
  const [backdrop, setBackdrop] = useState<BackdropKind>('checker');
  const [draggingPan, setDraggingPan] = useState<{
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);
  const [draggingSplit, setDraggingSplit] = useState(false);
  const [loadedVectorUrl, setLoadedVectorUrl] = useState('');
  const [elapsedSec, setElapsedSec] = useState(0);

  const svgUrl = useMemo(() => {
    if (!svg) return '';
    return URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
  }, [svg]);

  const wireframeUrl = useMemo(() => {
    if (!wireframeSvg) return '';
    return URL.createObjectURL(new Blob([wireframeSvg], { type: 'image/svg+xml' }));
  }, [wireframeSvg]);

  useEffect(() => () => { if (svgUrl) URL.revokeObjectURL(svgUrl); }, [svgUrl]);
  useEffect(() => () => { if (wireframeUrl) URL.revokeObjectURL(wireframeUrl); }, [wireframeUrl]);

  const activeVectorUrl = viewMode === 'wireframe' ? wireframeUrl : svgUrl;
  const isRenderingSvg = Boolean(activeVectorUrl) && loadedVectorUrl !== activeVectorUrl;
  const showBusy = isBusy || isRenderingSvg;

  useEffect(() => {
    if (!showBusy) {
      setElapsedSec(0);
      return;
    }
    const started = performance.now();
    const timer = window.setInterval(() => {
      setElapsedSec((performance.now() - started) / 1000);
    }, 100);
    return () => window.clearInterval(timer);
  }, [showBusy]);

  const fitToView = useCallback(() => {
    const el = containerRef.current;
    if (!el || width <= 0 || height <= 0) return;
    const rect = el.getBoundingClientRect();
    const pad = 48;
    const availW = Math.max(120, (viewMode === 'side_by_side' ? rect.width * 0.5 : rect.width) - pad);
    const availH = Math.max(120, rect.height - pad);
    const s = Math.min(availW / width, availH / height, 4);
    const clamped = Math.max(0.15, Math.min(32, s));
    setScale(clamped);
    setPan({ x: 0, y: 0 });
  }, [width, height, viewMode]);

  useEffect(() => {
    fitToView();
  }, [width, height, viewMode, fitToView]);

  const handleWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    const el = containerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const cx = viewMode === 'side_by_side'
      ? (e.clientX - rect.left) % (rect.width * 0.5) - rect.width * 0.25
      : e.clientX - rect.left - rect.width * 0.5;
    const cy = e.clientY - rect.top - rect.height * 0.5;

    const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
    const nextScale = Math.max(0.15, Math.min(32, scale * factor));
    const ratio = nextScale / scale;
    setPan((p) => ({
      x: cx - (cx - p.x) * ratio,
      y: cy - (cy - p.y) * ratio,
    }));
    setScale(nextScale);
  };

  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (draggingSplit && containerRef.current) {
        const rect = containerRef.current.getBoundingClientRect();
        const pct = ((e.clientX - rect.left) / rect.width) * 100;
        setSplitPct(Math.max(4, Math.min(96, pct)));
      } else if (draggingPan) {
        setPan({
          x: draggingPan.origX + (e.clientX - draggingPan.startX),
          y: draggingPan.origY + (e.clientY - draggingPan.startY),
        });
      }
    };
    const onUp = () => {
      setDraggingPan(null);
      setDraggingSplit(false);
    };
    if (draggingPan || draggingSplit) {
      window.addEventListener('mousemove', onMove);
      window.addEventListener('mouseup', onUp);
      return () => {
        window.removeEventListener('mousemove', onMove);
        window.removeEventListener('mouseup', onUp);
      };
    }
  }, [draggingPan, draggingSplit]);

  const backdropClass =
    backdrop === 'checker'
      ? 'checker-bg'
      : backdrop === 'white'
      ? 'white-bg'
      : backdrop === 'dark'
      ? 'dark-bg'
      : 'slate-bg';

  const imgStyle: React.CSSProperties = {
    width: `${width}px`,
    height: `${height}px`,
    transform: `translate(calc(-50% + ${pan.x}px), calc(-50% + ${pan.y}px)) scale(${scale})`,
  };
  const vectorImgClass = `stage-media${showBusy ? ' vector-stale' : ''}`;

  return (
    <div className="inspector-wrapper">
      <div className="inspector-toolbar">
        <div className="zoom-controls">
          <button
            type="button"
            className="icon-btn"
            onClick={() => setScale((s) => Math.max(0.15, s / 1.25))}
            title="Zoom out"
          >
            <ZoomOut size={14} />
          </button>
          <span className="zoom-readout">{Math.round(scale * 100)}%</span>
          <button
            type="button"
            className="icon-btn"
            onClick={() => setScale((s) => Math.min(32, s * 1.25))}
            title="Zoom in"
          >
            <ZoomIn size={14} />
          </button>
          <button type="button" className="chip-btn" onClick={fitToView}>
            <Maximize2 size={12} /> Fit
          </button>
          {[1, 4, 12].map((z) => (
            <button
              key={z}
              type="button"
              className={`chip-btn ${Math.abs(scale - z) < 0.05 ? 'active' : ''}`}
              onClick={() => {
                setScale(z);
                setPan({ x: 0, y: 0 });
              }}
            >
              {z * 100}%
            </button>
          ))}
        </div>

        <div className="backdrop-controls">
          <span className="toolbar-label">Canvas:</span>
          {(['checker', 'white', 'slate', 'dark'] as BackdropKind[]).map((b) => (
            <button
              key={b}
              type="button"
              className={`swatch-chip ${b}-swatch ${backdrop === b ? 'active' : ''}`}
              onClick={() => setBackdrop(b)}
              title={`Backdrop: ${b}`}
            />
          ))}
        </div>
      </div>

      <div
        ref={containerRef}
        className={`inspector-canvas ${backdropClass}`}
        onWheel={handleWheel}
        onMouseDown={(e) => {
          if (e.button !== 0) return;
          setDraggingPan({
            startX: e.clientX,
            startY: e.clientY,
            origX: pan.x,
            origY: pan.y,
          });
        }}
      >
        {viewMode === 'split' && (
          <>
            <div
              className="split-pane"
              style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
            >
              <img
                src={originalUrl}
                alt="Original raster"
                draggable={false}
                className={`stage-media ${scale >= 1.5 ? 'pixelated' : ''}`}
                style={imgStyle}
              />
            </div>
            <div
              className="split-pane"
              style={{ clipPath: `inset(0 0 0 ${splitPct}%)` }}
            >
              {activeVectorUrl && (
                <img
                  src={activeVectorUrl}
                  alt="Vector output"
                  draggable={false}
                  className={vectorImgClass}
                  style={imgStyle}
                  onLoad={() => setLoadedVectorUrl(activeVectorUrl)}
                  onError={() => setLoadedVectorUrl(activeVectorUrl)}
                />
              )}
            </div>
            <div className="pane-tag left-tag">RASTER ({width}×{height})</div>
            <div className="pane-tag right-tag">VECTOR (PLANAR GRAPH)</div>
            <div
              className="split-divider"
              style={{ left: `${splitPct}%` }}
              onMouseDown={(e) => {
                e.stopPropagation();
                setDraggingSplit(true);
              }}
            >
              <div className="split-handle">↔</div>
            </div>
          </>
        )}

        {viewMode === 'side_by_side' && (
          <div className="side-by-side-grid">
            <div className="sbs-half">
              <div className="pane-tag left-tag">RASTER</div>
              <img
                src={originalUrl}
                alt="Original raster"
                draggable={false}
                className={`stage-media ${scale >= 1.5 ? 'pixelated' : ''}`}
                style={imgStyle}
              />
            </div>
            <div className="sbs-half sbs-divider-left">
              <div className="pane-tag right-tag">VECTOR</div>
              {activeVectorUrl && (
                <img
                  src={activeVectorUrl}
                  alt="Vector output"
                  draggable={false}
                  className={vectorImgClass}
                  style={imgStyle}
                  onLoad={() => setLoadedVectorUrl(activeVectorUrl)}
                  onError={() => setLoadedVectorUrl(activeVectorUrl)}
                />
              )}
            </div>
          </div>
        )}

        {(viewMode === 'vector' || viewMode === 'wireframe') && (
          <>
            <div className="pane-tag right-tag">
              {viewMode === 'wireframe'
                ? 'VECTOR GRAPH (SHARED CHAINS & JUNCTIONS)'
                : 'VECTOR OUTPUT'}
            </div>
            {activeVectorUrl && (
              <img
                src={activeVectorUrl}
                alt="Vector output"
                draggable={false}
                className={vectorImgClass}
                style={imgStyle}
                onLoad={() => setLoadedVectorUrl(activeVectorUrl)}
                onError={() => setLoadedVectorUrl(activeVectorUrl)}
              />
            )}
          </>
        )}

        {showBusy && (
          <>
            <div className="busy-progress-bar" aria-hidden="true" />
            <div className="vector-busy-badge" role="status" aria-live="polite">
              <span className="spinner" />
              <span>{svg ? 'Re-rendering vector…' : 'Tracing vector…'}</span>
              {elapsedSec >= 0.3 && (
                <span className="busy-elapsed">{elapsedSec.toFixed(1)}s</span>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
