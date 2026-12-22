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
export type Me = Schemas['UserResponse'];

/** Features the extension needs from the server (`/health` lists what it has). */
export const REQUIRED_FEATURES = ['bambu_token_header', 'import_lookup', 'printables_token_header'] as const;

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

/**
 * Does this Lima want an API token? A Lima with accounts says so (`auth_required`); an older one
 * has no accounts and answers everyone, so the extension keeps working with it untouched.
 */
export function requiresToken(health: Health): boolean {
  return (health.features ?? []).includes('auth_required');
}

/** What the popup says when a Lima that wants a token has none saved. */
export const NO_TOKEN = () => authProblem(new LimaError('unauthenticated', 'Sign in to continue', 401))!;

/** What is wrong with the credentials, in terms the popup and the options page can show. */
export type AuthProblem = {
  kind: 'missing' | 'invalid' | 'forbidden' | 'password';
  title: string;
  message: string;
};

/**
 * 401 and 403 from Lima's accounts, or null for any other error.
 * - 401 `invalid_token`: a token was sent and refused (revoked, expired, wrong, or a disabled account).
 * - 401 `unauthenticated`: no token was sent.
 * - 403 `insufficient_role`: the token's user may not do this (a viewer importing).
 * - 403 `password_change_required`: the account has a temporary password.
 */
export function authProblem(e: unknown): AuthProblem | null {
  if (!(e instanceof LimaError)) return null;
  if (e.status === 401 && e.code === 'invalid_token') {
    return {
      kind: 'invalid',
      title: "Your API token isn't valid",
      message: 'It was revoked, has expired or belongs to a disabled account. Create a new one on your Profile page in Lima and paste it in the options.',
    };
  }
  if (e.status === 401) {
    return {
      kind: 'missing',
      title: 'Add your API token',
      message: 'This Lima has accounts. Create an API token on your Profile page in Lima and paste it in the options.',
    };
  }
  if (e.status === 403 && e.code === 'insufficient_role') {
    return {
      kind: 'forbidden',
      title: "Your account can't do this",
      message: `${e.message}. Importing needs the member role (viewers can browse and download only): ask a Lima admin to change your role.`,
    };
  }
  if (e.status === 403 && e.code === 'password_change_required') {
    return {
      kind: 'password',
      title: 'Choose a new password first',
      message: 'Your Lima account has a temporary password. Sign in to Lima in the browser and choose your own, then try again.',
    };
  }
  return null;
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

/** The user's login on a site that only gives files to signed-in users (makerworld.com, printables.com). */
export interface SiteLogin {
  source: string;
  token: string | null;
}

/** The header Lima reads each site's token from. */
export function tokenHeader(source: string): string {
  return source === 'printables' ? 'x-printables-token' : 'x-bambu-token';
}

interface CallOptions {
  method?: string;
  body?: unknown;
  login?: SiteLogin | null;
  /** Use this API token instead of the saved one (the options page tests what is typed). */
  token?: string | null;
}

/** Where the saved API token of a Lima address comes from. `settings.ts` sets it; tests set their own. */
let savedToken: (base: string) => Promise<string | null> = async () => null;
export function setTokenSource(source: (base: string) => Promise<string | null>) {
  savedToken = source;
}

async function call<T>(base: string, path: string, opts: CallOptions = {}): Promise<T> {
  const headers: Record<string, string> = {};
  const token = opts.token !== undefined ? opts.token : await savedToken(base);
  if (token) headers.authorization = `Bearer ${token}`;
  if (opts.body !== undefined) headers['content-type'] = 'application/json';
  if (opts.login?.token) headers[tokenHeader(opts.login.source)] = opts.login.token;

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
  /** Who the API token is: 401 for a missing or bad one. */
  me: (base: string, token?: string | null) => call<Me>(base, '/auth/me', { token }),
  lookup: (base: string, urls: string[]) => call<{ items: LookupItem[] }>(base, '/imports/lookup', { body: { urls } }),
  preview: (base: string, url: string, login?: SiteLogin | null) =>
    call<Preview>(base, '/imports/preview', { body: { url }, login }),
  startImport: (base: string, body: StartImport, login?: SiteLogin | null) =>
    call<StartedImport>(base, '/imports', { body, login }),
  job: (base: string, id: string) => call<Job>(base, `/imports/${encodeURIComponent(id)}`),
  collectionPreview: (base: string, url: string, login?: SiteLogin | null) =>
    call<CollectionPreview>(base, '/imports/collections/preview', { body: { url }, login }),
  startCollection: (base: string, body: StartCollection, login?: SiteLogin | null) =>
    call<StartedCollection>(base, '/imports/collections', { body, login }),
  collectionJob: (base: string, id: string) => call<CollectionJob>(base, `/imports/collections/${encodeURIComponent(id)}`),
  discardJob: (base: string, id: string) => call<void>(base, `/imports/${encodeURIComponent(id)}`, { method: 'DELETE' }),
};
