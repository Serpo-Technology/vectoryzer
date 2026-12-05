import type { SampleInfo, VectorizeConfig, VectorizeResult } from './types';

export async function fetchSamples(): Promise<SampleInfo[]> {
  const res = await fetch('/api/samples');
  if (!res.ok) throw new Error('Failed to load samples');
  return res.json();
}

export async function createSessionFromFile(file: File | Blob): Promise<{
  session_id: string;
  width: number;
  height: number;
}> {
  const form = new FormData();
  form.append('file', file);
  const res = await fetch('/api/sessions', {
    method: 'POST',
    body: form,
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: 'Upload failed' }));
    throw new Error(err.error || 'Upload failed');
  }
  return res.json();
}

export async function createSessionFromSample(sampleId: string): Promise<{
  session_id: string;
  width: number;
  height: number;
}> {
  const res = await fetch(`/api/sessions?sample=${encodeURIComponent(sampleId)}`, {
    method: 'POST',
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: 'Failed to load sample' }));
    throw new Error(err.error || 'Failed to load sample');
  }
  return res.json();
}

export async function vectorizeSession(
  sessionId: string,
  config: VectorizeConfig,
  signal?: AbortSignal,
): Promise<VectorizeResult> {
  const res = await fetch(`/api/sessions/${encodeURIComponent(sessionId)}/vectorize`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(config),
    signal,
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: 'Vectorization failed' }));
    throw new Error(err.error || 'Vectorization failed');
  }
  return res.json();
}

export async function exportSession(
  sessionId: string,
  payload: {
    format: 'svg' | 'pdf' | 'eps' | 'dxf' | 'png';
    svg_options?: { precision: number; native_primitives: boolean; include_xml_header: boolean };
    dxf_options?: {
      deduplicate_shared_edges: boolean;
      flatten_to_polylines: boolean;
      polyline_step_px: number;
    };
    png_scale?: number;
  },
): Promise<Blob> {
  const res = await fetch(`/api/sessions/${encodeURIComponent(sessionId)}/export`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: 'Export failed' }));
    throw new Error(err.error || 'Export failed');
  }
  return res.blob();
}
