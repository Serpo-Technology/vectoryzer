import { useCallback, useEffect, useRef, useState } from 'react';
import {
  createSessionFromFile,
  createSessionFromSample,
  fetchSamples,
  vectorizeSession,
} from './api';
import { ControlPanel } from './components/ControlPanel';
import { DropZone } from './components/DropZone';
import { ExportModal } from './components/ExportModal';
import { Header } from './components/Header';
import { MetricsBar } from './components/MetricsBar';
import { SplitInspector } from './components/SplitInspector';
import { configFromPreset } from './presets';
import type { PresetName, SampleInfo, VectorizeConfig, VectorizeResult, ViewMode } from './types';

export function App() {
  const [samples, setSamples] = useState<SampleInfo[]>([]);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [dims, setDims] = useState({ width: 0, height: 0 });
  const [activePreset, setActivePreset] = useState<PresetName | null>('logo');
  const [config, setConfig] = useState<VectorizeConfig>(() => configFromPreset('logo'));
  const [result, setResult] = useState<VectorizeResult | null>(null);
  const [viewMode, setViewMode] = useState<ViewMode>('split');
  const [loadingSession, setLoadingSession] = useState(false);
  const [isPending, setIsPending] = useState(false);
  const [isVectorizing, setIsVectorizing] = useState(false);
  const [showExport, setShowExport] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const debounceRef = useRef<number | null>(null);
  const abortRef = useRef<AbortController | null>(null);

  useEffect(() => {
    fetchSamples()
      .then(setSamples)
      .catch(() => {});
  }, []);

  const runVectorize = useCallback(async (sid: string, cfg: VectorizeConfig) => {
    abortRef.current?.abort();
    const controller = new AbortController();
    abortRef.current = controller;
    setIsVectorizing(true);
    setError(null);
    try {
      const res = await vectorizeSession(sid, cfg, controller.signal);
      setResult(res);
      setDims({ width: res.width, height: res.height });
    } catch (e) {
      if ((e as Error).name !== 'AbortError') {
        setError(e instanceof Error ? e.message : 'Vectorization failed');
      }
    } finally {
      if (abortRef.current === controller) {
        setIsVectorizing(false);
        setIsPending(false);
      }
    }
  }, []);

  const handleUploadFile = useCallback(
    async (file: File | Blob) => {
      setLoadingSession(true);
      setError(null);
      try {
        const s = await createSessionFromFile(file);
        const initialCfg = configFromPreset('logo');
        setSessionId(s.session_id);
        setDims({ width: s.width, height: s.height });
        setActivePreset('logo');
        setConfig(initialCfg);
        setResult(null);
        await runVectorize(s.session_id, initialCfg);
      } catch (e) {
        setError(e instanceof Error ? e.message : 'Failed to load image');
      } finally {
        setLoadingSession(false);
      }
    },
    [runVectorize],
  );

  const handleSelectSample = useCallback(
    async (sampleId: string, preset: PresetName) => {
      setLoadingSession(true);
      setError(null);
      try {
        const s = await createSessionFromSample(sampleId);
        const initialCfg = configFromPreset(preset);
        setSessionId(s.session_id);
        setDims({ width: s.width, height: s.height });
        setActivePreset(preset);
        setConfig(initialCfg);
        setResult(null);
        await runVectorize(s.session_id, initialCfg);
      } catch (e) {
        setError(e instanceof Error ? e.message : 'Failed to load sample');
      } finally {
        setLoadingSession(false);
      }
    },
    [runVectorize],
  );

  // Global clipboard paste support
  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      const items = e.clipboardData?.items;
      if (!items) return;
      for (const item of items) {
        if (item.type.startsWith('image/')) {
          const blob = item.getAsFile();
          if (blob) {
            e.preventDefault();
            void handleUploadFile(blob);
            return;
          }
        }
      }
    };
    window.addEventListener('paste', onPaste);
    return () => window.removeEventListener('paste', onPaste);
  }, [handleUploadFile]);

  const scheduleRevectorize = (nextCfg: VectorizeConfig) => {
    setConfig(nextCfg);
    if (!sessionId) return;
    setIsPending(true);
    if (debounceRef.current !== null) {
      window.clearTimeout(debounceRef.current);
    }
    debounceRef.current = window.setTimeout(() => {
      void runVectorize(sessionId, nextCfg);
    }, 180);
  };

  const isBusy = isPending || isVectorizing;

  return (
    <div className="studio-root">
      <Header
        hasSession={sessionId !== null}
        viewMode={viewMode}
        onViewModeChange={setViewMode}
        onNewImage={() => {
          if (debounceRef.current !== null) {
            window.clearTimeout(debounceRef.current);
          }
          abortRef.current?.abort();
          setIsPending(false);
          setIsVectorizing(false);
          setSessionId(null);
          setResult(null);
          setError(null);
        }}
        onOpenExport={() => setShowExport(true)}
        isVectorizing={isBusy}
      />

      {error && (
        <div className="global-error">
          <span>{error}</span>
          <button type="button" onClick={() => setError(null)}>Dismiss</button>
        </div>
      )}

      {sessionId === null ? (
        <DropZone
          samples={samples}
          onUploadFile={handleUploadFile}
          onSelectSample={handleSelectSample}
          loading={loadingSession}
        />
      ) : (
        <div className="workspace-layout">
          <div className="workspace-main">
            <SplitInspector
              originalUrl={`/api/sessions/${encodeURIComponent(sessionId)}/original`}
              svg={result?.svg ?? ''}
              wireframeSvg={result?.wireframe_svg ?? ''}
              width={dims.width}
              height={dims.height}
              viewMode={viewMode}
              isBusy={isBusy}
            />
            {result && <MetricsBar metrics={result.metrics} />}
          </div>

          <ControlPanel
            config={config}
            activePreset={activePreset}
            palette={result?.palette ?? []}
            onPresetSelect={(p) => {
              setActivePreset(p);
              scheduleRevectorize(configFromPreset(p));
            }}
            onConfigChange={(next) => {
              setActivePreset(null);
              scheduleRevectorize(next);
            }}
          />
        </div>
      )}

      {showExport && sessionId && (
        <ExportModal
          sessionId={sessionId}
          svgPreview={result?.svg ?? ''}
          onClose={() => setShowExport(false)}
        />
      )}
    </div>
  );
}

export default App;
