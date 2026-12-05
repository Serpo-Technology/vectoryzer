import { useRef, useState } from 'react';
import { Upload, Sparkles, ClipboardPaste } from 'lucide-react';
import type { PresetName, SampleInfo } from '../types';

interface DropZoneProps {
  samples: SampleInfo[];
  onUploadFile: (file: File) => void;
  onSelectSample: (sampleId: string, preset: PresetName) => void;
  loading: boolean;
}

export function DropZone({ samples, onUploadFile, onSelectSample, loading }: DropZoneProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file) onUploadFile(file);
  };

  return (
    <div className="dropzone-screen">
      <div className="hero-copy">
        <h1>
          Pixel-exact <span className="accent">Raster to Vector</span>, locally &amp; free.
        </h1>
        <p>
          Planar Vector Graph tracing with sub-pixel anti-aliasing de-blending, Oklab perceptual
          color quantization, geometric primitive fitting, and seamless SVG / PDF / EPS / DXF export.
        </p>
      </div>

      <div
        className={`drop-target ${dragging ? 'dragging' : ''}`}
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={handleDrop}
        onClick={() => inputRef.current?.click()}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') inputRef.current?.click();
        }}
      >
        <input
          ref={inputRef}
          type="file"
          accept="image/png,image/jpeg,image/webp,image/gif,image/bmp,image/tiff,image/x-icon"
          hidden
          onChange={(e) => {
            const file = e.target.files?.[0];
            if (file) onUploadFile(file);
          }}
        />
        <div className="drop-icon">
          <Upload size={28} />
        </div>
        <div className="drop-title">
          {loading ? 'Loading image…' : 'Drop an image here or click to browse'}
        </div>
        <div className="drop-subtitle">
          Supports PNG, JPEG, WebP, GIF, BMP, TIFF, ICO &bull;{' '}
          <span className="paste-hint">
            <ClipboardPaste size={13} /> Ctrl/Cmd+V to paste from clipboard
          </span>
        </div>
      </div>

      <div className="samples-section">
        <div className="samples-header">
          <Sparkles size={15} />
          <span>Or try a built-in benchmark sample</span>
        </div>
        <div className="samples-grid">
          {samples.map((s) => (
            <button
              key={s.id}
              type="button"
              className="sample-card"
              disabled={loading}
              onClick={() => onSelectSample(s.id, s.recommended_preset)}
            >
              <div className="sample-thumb checker-bg">
                <img src={`/api/samples/${encodeURIComponent(s.id)}/image`} alt={s.name} />
              </div>
              <div className="sample-info">
                <div className="sample-title">{s.name}</div>
                <div className="sample-desc">{s.description}</div>
                <div className="sample-meta">
                  {s.width}×{s.height} &bull; {s.recommended_preset}
                </div>
              </div>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
