import { Download, ImagePlus, Network, SplitSquareHorizontal, Columns2, Square } from 'lucide-react';
import type { ViewMode } from '../types';

interface HeaderProps {
  hasSession: boolean;
  viewMode: ViewMode;
  onViewModeChange: (mode: ViewMode) => void;
  onNewImage: () => void;
  onOpenExport: () => void;
  isVectorizing: boolean;
}

export function Header({
  hasSession,
  viewMode,
  onViewModeChange,
  onNewImage,
  onOpenExport,
  isVectorizing,
}: HeaderProps) {
  const modes: { id: ViewMode; label: string; icon: typeof SplitSquareHorizontal }[] = [
    { id: 'split', label: 'Split Curtain', icon: SplitSquareHorizontal },
    { id: 'side_by_side', label: 'Side by Side', icon: Columns2 },
    { id: 'vector', label: 'Vector Only', icon: Square },
    { id: 'wireframe', label: 'Vector Graph', icon: Network },
  ];

  return (
    <header className="studio-header">
      <div className="brand" onClick={onNewImage} role="button" tabIndex={0}>
        <div className="brand-mark">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none">
            <rect x="2" y="2" width="20" height="20" rx="5" fill="#0ea5e9" fillOpacity="0.18" stroke="#38bdf8" strokeWidth="1.8" />
            <path d="M6 17 L10.5 7 L14 14 L18 7" stroke="#38bdf8" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" />
            <circle cx="10.5" cy="7" r="1.8" fill="#fbbf24" />
            <circle cx="18" cy="7" r="1.8" fill="#34d399" />
          </svg>
        </div>
        <div>
          <span className="brand-name">Vectoryzer</span>
          <span className="brand-badge">FREE PLANAR VECTOR ENGINE</span>
        </div>
      </div>

      {hasSession && (
        <div className="view-switcher" role="group" aria-label="Inspector view mode">
          {modes.map((m) => {
            const Icon = m.icon;
            return (
              <button
                key={m.id}
                type="button"
                className={`mode-btn ${viewMode === m.id ? 'active' : ''}`}
                onClick={() => onViewModeChange(m.id)}
              >
                <Icon size={14} />
                <span>{m.label}</span>
              </button>
            );
          })}
        </div>
      )}

      <div className="header-actions">
        {isVectorizing && (
          <span className="status-pill">
            <span className="spinner" /> Re-rendering…
          </span>
        )}
        {hasSession && (
          <>
            <button type="button" className="btn-secondary" onClick={onNewImage}>
              <ImagePlus size={15} />
              <span>New Image</span>
            </button>
            <button type="button" className="btn-primary" onClick={onOpenExport}>
              <Download size={15} />
              <span>Export</span>
            </button>
          </>
        )}
      </div>
    </header>
  );
}
