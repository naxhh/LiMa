/**
 * A stand-in for a Lima server: the requests the extension makes, answered the way Lima answers
 * them (accounts, API tokens, roles, lookups and previews recorded in `test/fixtures`).
 *
 * It is a plain function from a request to a reply, so the component tests plug it into `fetch`
 * and the Playwright tests into `context.route`. It records every request so a test can assert
 * what the extension sent. An endpoint it does not know answers 404, so a call the test did not
 * expect fails loudly.
 */
import type { components } from '../src/gen/openapi';
import type { Health, Job, LookupItem, Me, Preview, StartImport, StartedImport } from '../src/lib/lima';
import { type ApiError, type Site, lookupFixture, previewFixture } from './fixtures';

type Role = components['schemas']['Role'];

export interface LimaRequest {
  method: string;
  /** The path after `/api`, e.g. `/imports/lookup`. */
  path: string;
  /** Lower-cased header names. */
  headers: Record<string, string>;
  body: unknown;
}

export interface LimaReply {
  status: number;
  body: unknown;
}

export interface LimaMockOptions {
  /** A Lima 0.4+ with accounts: every call needs the token. Default true. */
  accounts?: boolean;
  /** The API token Lima accepts. */
  token?: string;
  /** The role of the account behind that token. */
  role?: Role;
  username?: string;
  /** Models the library already has, by page URL. */
  library?: Record<string, { id: string; name: string }>;
  /** How the import job ends. Default `complete`. */
  jobEnds?: Job['status'];
  /** Leave out a feature the extension needs, as an old Lima would. */
  features?: string[];
}

export const ALL_FEATURES = ['api_tokens', 'bambu_token_header', 'import_lookup', 'printables_token_header'];

const error = (status: number, code: string, message: string): LimaReply => ({ status, body: { error: { code, message } } satisfies ApiError });

export function createLimaMock(options: LimaMockOptions = {}) {
  const { accounts = true, token = 'lima_test_token', role = 'member', username = 'ana', library = {}, jobEnds = 'complete' } = options;
  const requests: LimaRequest[] = [];
  const started: StartImport[] = [];

  const sourceOf = (url: string): Site | null => (['printables', 'makerworld', 'thingiverse'] as const).find((s) => url.includes(s)) ?? null;

  function lookup(url: string): LookupItem {
    const site = sourceOf(url);
    if (!site) return { url, kind: 'unsupported' };
    const item = lookupFixture(site);
    const project = library[url];
    return { ...item, url, project: project ? { id: project.id, name: project.name, cover_asset_id: null } : null };
  }

  function handle(req: LimaRequest): LimaReply {
    requests.push(req);
    const features = options.features ?? [...ALL_FEATURES, ...(accounts ? ['auth_required'] : [])];

    if (req.method === 'GET' && req.path === '/health') {
      return { status: 200, body: { db: true, version: accounts ? '0.4.0' : '0.3.0', features } satisfies Health };
    }

    if (accounts) {
      const header = req.headers.authorization ?? '';
      if (!header) return error(401, 'unauthenticated', 'Sign in to continue');
      if (header !== `Bearer ${token}`) return error(401, 'invalid_token', 'The API token is invalid, expired or revoked');
    }

    if (req.method === 'GET' && req.path === '/auth/me') {
      return { status: 200, body: { id: 'u1', username, role, email: null, must_change_password: false, preferences: {} } satisfies Me };
    }
    if (req.path.startsWith('/imports') && req.method !== 'GET' && accounts && role === 'viewer') {
      return error(403, 'insufficient_role', 'This needs the member role or higher');
    }
    if (req.method === 'POST' && req.path === '/imports/lookup') {
      const { urls } = req.body as { urls: string[] };
      return { status: 200, body: { items: urls.map(lookup) } };
    }
    if (req.method === 'POST' && req.path === '/imports/preview') {
      const { url } = req.body as { url: string };
      const site = sourceOf(url);
      if (!site) return error(400, 'unsupported_url', 'That is not a Printables, MakerWorld or Thingiverse model link.');
      const recorded = previewFixture(site);
      const body = recorded.status === 200 ? ({ ...(recorded.body as Preview), url } satisfies Preview) : recorded.body;
      return { status: recorded.status, body };
    }
    if (req.method === 'POST' && req.path === '/imports') {
      const body = req.body as StartImport;
      started.push(body);
      return { status: 202, body: { job_id: 'job-1', project_id: 'project-1' } satisfies StartedImport };
    }
    if (req.method === 'GET' && req.path.startsWith('/imports/')) {
      const done = jobEnds === 'complete';
      return {
        status: 200,
        body: {
          id: req.path.split('/').pop()!,
          project_id: 'project-1',
          status: jobEnds,
          done: done ? 2 : 0,
          total: 2,
          warnings: [],
          error: jobEnds === 'failed' ? 'The download failed.' : null,
        } satisfies Job,
      };
    }
    return error(404, 'not_mocked', `${req.method} ${req.path} is not mocked`);
  }

  return {
    handle,
    requests,
    /** The bodies of the `POST /imports` calls. */
    started,
    /** Requests whose path is `path`. */
    calls: (path: string) => requests.filter((r) => r.path === path),
  };
}

export type LimaMock = ReturnType<typeof createLimaMock>;

/** A `fetch` that answers `${base}/api/*` from the mock and refuses everything else. */
export function fetchFor(mock: LimaMock, base: string): typeof fetch {
  return async (input, init) => {
    const url = new URL(typeof input === 'string' ? input : input instanceof URL ? input.href : input.url);
    if (!url.href.startsWith(`${base}/api/`)) throw new TypeError(`unexpected request to ${url.href}`);
    const headers: Record<string, string> = {};
    new Headers(init?.headers).forEach((v, k) => (headers[k] = v));
    const reply = mock.handle({
      method: init?.method ?? 'GET',
      path: url.href.slice(`${base}/api`.length).split('?')[0]!,
      headers,
      body: typeof init?.body === 'string' ? JSON.parse(init.body) : undefined,
    });
    return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { 'content-type': 'application/json' } });
  };
}
