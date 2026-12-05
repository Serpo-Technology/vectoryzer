import type { VectorMetrics } from '../types';

interface MetricsBarProps {
  metrics: VectorMetrics;
}

export function MetricsBar({ metrics }: MetricsBarProps) {
  const q = metrics.quality;
  return (
    <footer className="metrics-bar">
      <div className="metric-pill">
        <span className="metric-key">Time</span>
        <span className="metric-val">{metrics.processing_ms.toFixed(0)} ms</span>
      </div>
      {q && (
        <>
          <div className="metric-pill highlight">
            <span className="metric-key">SSIM</span>
            <span className="metric-val">{(q.ssim * 100).toFixed(2)}%</span>
          </div>
          <div className="metric-pill highlight">
            <span className="metric-key">PSNR</span>
            <span className="metric-val">{q.psnr_db.toFixed(2)} dB</span>
          </div>
          <div className="metric-pill">
            <span className="metric-key">Pixel Match</span>
            <span className="metric-val">{q.pixel_accuracy_pct.toFixed(1)}%</span>
          </div>
        </>
      )}
      <div className="metric-pill">
        <span className="metric-key">Regions</span>
        <span className="metric-val">{metrics.region_count}</span>
      </div>
      <div className="metric-pill">
        <span className="metric-key">Segments</span>
        <span className="metric-val">{metrics.segment_count}</span>
      </div>
      <div className="metric-pill">
        <span className="metric-key">Junctions</span>
        <span className="metric-val">{metrics.junction_count}</span>
      </div>
      <div className="metric-pill">
        <span className="metric-key">Primitives</span>
        <span className="metric-val">
          {metrics.primitive_count} ({metrics.circle_count}C / {metrics.ellipse_count}E /{' '}
          {metrics.rect_count}R)
        </span>
      </div>
      <div className="metric-pill">
        <span className="metric-key">SVG Size</span>
        <span className="metric-val">{(metrics.svg_bytes / 1024).toFixed(1)} KB</span>
      </div>
    </footer>
  );
}
