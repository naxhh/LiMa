import type { PreviewFile } from './lima';

export interface ImportDefaults {
  models: boolean;
  otherFiles: boolean;
  images: boolean;
  extractZips: boolean;
}

export const DEFAULT_IMPORT: ImportDefaults = { models: true, otherFiles: false, images: true, extractZips: false };

/** Ids of the files a default import takes: models, and G-code and other files when asked. */
export function defaultSelection(files: PreviewFile[], defaults: ImportDefaults): string[] {
  return files.filter((f) => (f.kind === 'model' ? defaults.models : defaults.otherFiles)).map((f) => f.id);
}

export function summarize(files: PreviewFile[], selected: Iterable<string>): { count: number; bytes: number } {
  const ids = new Set(selected);
  let count = 0;
  let bytes = 0;
  for (const f of files) {
    if (!ids.has(f.id)) continue;
    count += 1;
    bytes += f.size ?? 0;
  }
  return { count, bytes };
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB'];
  let value = bytes;
  let i = 0;
  while (value >= 1000 && i < units.length - 1) {
    value /= 1000;
    i += 1;
  }
  return `${i === 0 ? value : value.toFixed(1)} ${units[i]}`;
}

export function kindLabel(kind: string): string {
  return kind === 'model' ? 'Model' : kind === 'gcode' ? 'G-code' : 'Other';
}

/** Files grouped by their `group` label, keeping the order they first appear in. */
export function groupFiles(files: PreviewFile[]): { group: string | null; files: PreviewFile[] }[] {
  const out: { group: string | null; files: PreviewFile[] }[] = [];
  for (const f of files) {
    const group = f.group ?? null;
    let bucket = out.find((b) => b.group === group);
    if (!bucket) {
      bucket = { group, files: [] };
      out.push(bucket);
    }
    bucket.files.push(f);
  }
  return out;
}
