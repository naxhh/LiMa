/**
 * The extension's own client against a real Lima server (no mocks): API tokens, roles, revoking.
 *
 * Skipped unless `LIMA_E2E_URL` points at a fresh server started with
 * `LIMA_ADMIN_PASSWORD=$LIMA_E2E_ADMIN_PASSWORD`. `scripts/e2e-real-server.sh` starts one and runs this.
 * Set `LIMA_E2E_LOG` to the server's log file to also check that no secret was logged.
 */
import { readFileSync } from 'node:fs';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { LimaError, authProblem, lima, missingFeatures, requiresToken, setTokenSource } from './lima';

const base = process.env.LIMA_E2E_URL ?? '';
const adminPassword = process.env.LIMA_E2E_ADMIN_PASSWORD ?? 'e2e-admin-password';
/** What a browser sends from an extension: the extension's own origin. */
const EXTENSION_ORIGIN = 'chrome-extension://lima-e2e-extension-id';
const realFetch = globalThis.fetch;

// The body is whatever the server sent: the tests read the fields they care about.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Reply = { status: number; json: any };

/** A call the way the Lima web UI makes it: a session cookie, from Lima's own origin. */
async function api(cookie: string, method: string, path: string, body?: unknown, origin = base): Promise<Reply> {
  const res = await realFetch(`${base}/api${path}`, {
    method,
    headers: { cookie, origin, ...(body !== undefined ? { 'content-type': 'application/json' } : {}) },
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  return { status: res.status, json: text ? JSON.parse(text) : null };
}

async function login(username: string, password: string): Promise<string> {
  const res = await realFetch(`${base}/api/auth/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', origin: base },
    body: JSON.stringify({ username, password }),
  });
  expect(res.status, `login ${username}`).toBe(200);
  return (res.headers.get('set-cookie') ?? '').split(';')[0]!;
}

/** Calls of the extension's client, with its origin on every request, as a browser would send. */
function actAsExtension(token: () => string | null) {
  setTokenSource(async () => token());
  vi.stubGlobal('fetch', (url: string, init: RequestInit = {}) =>
    realFetch(url, { ...init, headers: { ...(init.headers as Record<string, string>), origin: EXTENSION_ORIGIN } }),
  );
}

async function failure<T>(p: Promise<T>): Promise<LimaError> {
  try {
    await p;
  } catch (e) {
    expect(e).toBeInstanceOf(LimaError);
    return e as LimaError;
  }
  throw new Error('expected the call to fail');
}

describe.skipIf(!base)('the extension client against a real Lima', () => {
  const secrets: string[] = [adminPassword];
  const tokens: Record<string, { token: string; id: string }> = {};
  let admin = '';
  let current: string | null = null;
  const printables = 'https://www.printables.com/model/481220-gridfinity-baseplate';

  async function addUser(username: string, role: string): Promise<string> {
    const created = await api(admin, 'POST', '/users', { username, role });
    expect(created.status).toBe(201);
    const temporary = created.json.temporary_password as string;
    const cookie = await login(username, temporary);
    const chosen = `${username}-chosen-password`;
    secrets.push(temporary, chosen);
    expect((await api(cookie, 'POST', '/auth/change-password', { current_password: temporary, new_password: chosen })).status).toBe(204);
    return cookie;
  }

  async function addToken(cookie: string, name: string): Promise<{ token: string; id: string }> {
    const created = await api(cookie, 'POST', '/tokens', { name });
    expect(created.status).toBe(201);
    secrets.push(created.json.token);
    return { token: created.json.token, id: created.json.item.id };
  }

  beforeAll(async () => {
    admin = await login('admin', adminPassword);
    const next = `${adminPassword}-changed`;
    expect((await api(admin, 'POST', '/auth/change-password', { current_password: adminPassword, new_password: next })).status).toBe(204);
    secrets.push(next);
    const ana = await addUser('ana', 'member');
    const vera = await addUser('vera', 'viewer');
    tokens.member = await addToken(ana, 'Browser extension');
    tokens.viewer = await addToken(vera, 'Browser extension');
    tokens.revoked = await addToken(ana, 'To revoke');
    tokens.disabled = await addToken(await addUser('dora', 'member'), 'Dora');
    actAsExtension(() => current);
  });
  afterAll(() => {
    vi.unstubAllGlobals();
    setTokenSource(async () => null);
  });

  it('is a Lima with accounts that the extension recognises', async () => {
    current = null;
    const health = await lima.health(base);
    expect(missingFeatures(health)).toEqual([]);
    expect(requiresToken(health)).toBe(true);
    expect(health.features).toContain('api_tokens');
  });

  it('asks for a token when none is saved', async () => {
    current = null;
    const e = await failure(lima.lookup(base, [printables]));
    expect([e.status, e.code, authProblem(e)?.kind]).toEqual([401, 'unauthenticated', 'missing']);
  });

  it('refuses a wrong token as invalid', async () => {
    current = 'lima_not-a-real-token';
    const e = await failure(lima.lookup(base, [printables]));
    expect([e.status, e.code, authProblem(e)?.kind]).toEqual([401, 'invalid_token', 'invalid']);
  });

  it("tells who the token is, for the options page's Test connection", async () => {
    current = null;
    expect(await lima.me(base, tokens.member!.token)).toMatchObject({ username: 'ana', role: 'member' });
    expect(await lima.me(base, tokens.viewer!.token)).toMatchObject({ username: 'vera', role: 'viewer' });
    const e = await failure(lima.me(base, 'lima_nope'));
    expect(authProblem(e)?.kind).toBe('invalid');
  });

  it("lets a member's token look up, import and follow jobs, even from an extension origin", async () => {
    current = tokens.member!.token;
    const { items } = await lima.lookup(base, [printables]);
    expect(items[0]).toMatchObject({ kind: 'model', source: 'printables' });

    // Writes with the extension's origin and the site logins beside the bearer token reach the
    // handlers: what they answer is about the request, never 401, 403 or origin_mismatch.
    const bad = await failure(
      lima.startImport(base, { url: 'https://example.com/not-a-model', file_ids: [], include_images: false }, { source: 'makerworld', token: 'bambu-cookie' }),
    );
    expect([401, 403]).not.toContain(bad.status);
    expect(bad.code).not.toBe('origin_mismatch');
    const missing = await failure(lima.job(base, 'no-such-job'));
    expect([missing.status, authProblem(missing)]).toEqual([404, null]);
    const discard = await failure(lima.discardJob(base, 'no-such-job'));
    expect([discard.status, discard.code]).toEqual([404, expect.not.stringMatching(/origin_mismatch|token/)]);
    expect((await failure(lima.collectionJob(base, 'no-such-job'))).status).toBe(404);
  });

  it("refuses a viewer's token on imports with a clear 403", async () => {
    current = tokens.viewer!.token;
    const lookup = await failure(lima.lookup(base, [printables]));
    expect([lookup.status, lookup.code, authProblem(lookup)?.kind]).toEqual([403, 'insufficient_role', 'forbidden']);
    expect(authProblem(lookup)?.message).toMatch(/member role/);
    const start = await failure(lima.startImport(base, { url: printables, file_ids: [], include_images: true }));
    expect(start.status).toBe(403);
    expect((await failure(lima.job(base, 'no-such-job'))).status).toBe(403);
  });

  it('keeps the Origin check for the session cookie, from an extension origin too', async () => {
    const ana = await login('ana', 'ana-chosen-password');
    const sameSite = await api(ana, 'POST', '/projects', { name: 'Made in the browser' });
    expect(sameSite.status).toBe(201);
    const crossSite = await api(ana, 'POST', '/projects', { name: 'Forged' }, EXTENSION_ORIGIN);
    expect([crossSite.status, crossSite.json.error.code]).toEqual([403, 'origin_mismatch']);
  });

  it('stops working when the token is revoked or its user disabled', async () => {
    const ana = await login('ana', 'ana-chosen-password');
    current = tokens.revoked!.token;
    expect(await lima.me(base)).toMatchObject({ username: 'ana' });
    expect((await api(ana, 'DELETE', `/tokens/${tokens.revoked!.id}`)).status).toBe(204);
    expect((await failure(lima.me(base))).code).toBe('invalid_token');

    current = tokens.disabled!.token;
    expect(await lima.me(base)).toMatchObject({ username: 'dora' });
    const users = (await api(admin, 'GET', '/users')).json.items as { id: string; username: string }[];
    const dora = users.find((u) => u.username === 'dora')!;
    expect((await api(admin, 'PATCH', `/users/${dora.id}`, { disabled: true })).status).toBe(200);
    expect(authProblem(await failure(lima.me(base)))?.kind).toBe('invalid');
  });

  it('keeps no token or password in the server log', () => {
    const logFile = process.env.LIMA_E2E_LOG;
    if (!logFile) return;
    const log = readFileSync(logFile, 'utf8');
    for (const secret of secrets) {
      expect(log.includes(secret), 'a secret is in the server log').toBe(false);
    }
  });
});
