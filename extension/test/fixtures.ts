/** The recorded fixtures (`test/fixtures/<site>/`), typed with the API's own types. */
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { LookupItem, Preview } from '../src/lib/lima';

export const SITES = ['printables', 'makerworld', 'thingiverse'] as const;
export type Site = (typeof SITES)[number];

export interface Recorded<T> {
  status: number;
  body: T;
}
export interface ApiError {
  error: { code: string; message: string; details?: unknown };
}

// Plain paths, not `URL`s: jsdom replaces the global `URL` and `fs` does not take its objects.
const dir = join(dirname(fileURLToPath(import.meta.url)), 'fixtures');
const read = <T>(path: string): T => JSON.parse(readFileSync(join(dir, path), 'utf8')) as T;

/** The public model of each site that the fixtures were recorded from. */
export const MODELS = read<{ site: Site; url: string }[]>('models.json');

export function modelUrl(site: Site): string {
  return MODELS.find((m) => m.site === site)!.url;
}

export function lookupFixture(site: Site): LookupItem {
  return read<Recorded<{ items: LookupItem[] }>>(`${site}/lookup.json`).body.items[0]!;
}

export function previewFixture(site: Site): Recorded<Preview | ApiError> {
  return read<Recorded<Preview | ApiError>>(`${site}/preview.json`);
}

/** The model page of a site as the browser would get it: the extension only reads its address. */
export function pageHtml(site: Site): string {
  return readFileSync(join(dir, site, 'page.html'), 'utf8');
}
