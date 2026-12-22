import type { components } from '../gen/openapi';

type Schemas = components['schemas'];
export type Health = Schemas['HealthResponse'];
export type Preview = Schemas['ImportPreviewResponse'];
export type PreviewFile = Schemas['ImportFile'];
export type PreviewImage = Schemas['ImportImage'];
export type Job = Schemas['ImportJobResponse'];
export type LookupItem = Schemas['LookupItem'];
export type StartImport = Schemas['StartImportRequest'];
export type StartedImport = Schemas['StartImportResponse'];
export type CollectionPreview = Schemas['CollectionPreviewResponse'];
export type CollectionModel = Schemas['CollectionPreviewModel'];
export type StartCollection = Schemas['StartCollectionImportRequest'];
export type StartedCollection = Schemas['StartCollectionImportResponse'];
export type CollectionJob = Schemas['CollectionJob'];

/** Features the extension needs from the server (`/health` lists what it has). */
export const REQUIRED_FEATURES = ['bambu_token_header', 'import_lookup'] as const;

export class LimaError extends Error {
  constructor(
    public code: string,
    message: string,
    public status = 0,
    public details?: unknown,
  ) {
    super(message);
  }
}

/** `lima.local:6767` or `http://host/lima/` → `http://lima.local:6767`, no trailing slash. */
export function normalizeBase(input: string): string | null {
  let value = input.trim();
  if (!value) return null;
  if (!/^https?:\/\//i.test(value)) value = `http://${value}`;
  try {
    const url = new URL(value);
    if (!url.hostname) return null;
    return url.origin + url.pathname.replace(/\/+$/, '');
  } catch {
    return null;
  }
}

/**
 * Match pattern for the browser's permission prompt. Match patterns have no port: Firefox grants
 * a pattern that has one but it never matches the requests, so they are blocked by CORS.
 */
export function originPattern(base: string): string {
  const url = new URL(base);
  return `${url.protocol}//${url.hostname}/*`;
}

export function missingFeatures(health: Health): string[] {
  const have = health.features ?? [];
  return REQUIRED_FEATURES.filter((f) => !have.includes(f));
}

export function projectUrl(base: string, projectId: string): string {
  return `${base}/projects/${encodeURIComponent(projectId)}`;
}

export function collectionUrl(base: string, collectionId: string): string {
  return `${base}/collections/${encodeURIComponent(collectionId)}`;
}

export function thumbUrl(base: string, projectId: string, assetId: string): string {
  return `${base}/media/thumbs/${encodeURIComponent(projectId)}/${encodeURIComponent(assetId)}.jpg`;
}

interface CallOptions {
  method?: string;
  body?: unknown;
  /** The user's makerworld.com token, for imports that download from MakerWorld. */
  bambuToken?: string | null;
}

async function call<T>(base: string, path: string, opts: CallOptions = {}): Promise<T> {
  const headers: Record<string, string> = {};
  if (opts.body !== undefined) headers['content-type'] = 'application/json';
  if (opts.bambuToken) headers['x-bambu-token'] = opts.bambuToken;

  let res: Response;
  try {
    res = await fetch(`${base}/api${path}`, {
      method: opts.method ?? (opts.body !== undefined ? 'POST' : 'GET'),
      headers,
      body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
    });
  } catch {
    throw new LimaError('unreachable', `Couldn't connect to ${base}.`);
  }
  if (res.status === 204) return undefined as T;

  const text = await res.text();
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    json = undefined;
  }
  if (!res.ok) {
    const err = (json as { error?: { code?: string; message?: string; details?: unknown } } | undefined)?.error;
    throw new LimaError(err?.code ?? 'http_error', err?.message ?? `Lima answered ${res.status}.`, res.status, err?.details);
  }
  return json as T;
}

export const lima = {
  health: (base: string) => call<Health>(base, '/health'),
  lookup: (base: string, urls: string[]) => call<{ items: LookupItem[] }>(base, '/imports/lookup', { body: { urls } }),
  preview: (base: string, url: string, bambuToken?: string | null) =>
    call<Preview>(base, '/imports/preview', { body: { url }, bambuToken }),
  startImport: (base: string, body: StartImport, bambuToken?: string | null) =>
    call<StartedImport>(base, '/imports', { body, bambuToken }),
  job: (base: string, id: string) => call<Job>(base, `/imports/${encodeURIComponent(id)}`),
  collectionPreview: (base: string, url: string, bambuToken?: string | null) =>
    call<CollectionPreview>(base, '/imports/collections/preview', { body: { url }, bambuToken }),
  startCollection: (base: string, body: StartCollection, bambuToken?: string | null) =>
    call<StartedCollection>(base, '/imports/collections', { body, bambuToken }),
  collectionJob: (base: string, id: string) => call<CollectionJob>(base, `/imports/collections/${encodeURIComponent(id)}`),
  discardJob: (base: string, id: string) => call<void>(base, `/imports/${encodeURIComponent(id)}`, { method: 'DELETE' }),
};
