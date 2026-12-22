import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LimaError, authProblem, collectionUrl, lima, missingFeatures, normalizeBase, originPattern, projectUrl, requiresToken, setTokenSource, tokenHeader } from './lima';

describe('normalizeBase', () => {
  it('adds http and drops trailing slashes', () => {
    expect(normalizeBase('lima.local:6767')).toBe('http://lima.local:6767');
    expect(normalizeBase(' https://lima.example.com/ ')).toBe('https://lima.example.com');
  });
  it('keeps a sub path', () => {
    expect(normalizeBase('http://nas/lima/')).toBe('http://nas/lima');
  });
  it('rejects nonsense', () => {
    expect(normalizeBase('')).toBeNull();
    expect(normalizeBase('http://')).toBeNull();
  });
});

describe('addresses', () => {
  it('builds a permission pattern from the scheme and host only', () => {
    expect(originPattern('http://nas:6767/lima')).toBe('http://nas/*');
    expect(originPattern('https://lima.example.com')).toBe('https://lima.example.com/*');
    expect(originPattern('http://[::1]:6767')).toBe('http://[::1]/*');
  });
  it('links a project', () => {
    expect(projectUrl('http://nas:6767', 'a b')).toBe('http://nas:6767/projects/a%20b');
  });
  it('links a collection', () => {
    expect(collectionUrl('http://nas:6767', 'c1')).toBe('http://nas:6767/collections/c1');
  });
});

describe('missingFeatures', () => {
  it('lists what the server lacks', () => {
    expect(missingFeatures({ db: true, version: '1', features: ['bambu_token_header', 'printables_token_header'] })).toEqual(['import_lookup']);
    expect(missingFeatures({ db: true, version: '1', features: ['bambu_token_header', 'import_lookup', 'printables_token_header'] })).toEqual([]);
  });
  it('treats an old server (no features) as missing everything', () => {
    expect(missingFeatures({ db: true } as never)).toHaveLength(3);
  });
});

describe('tokenHeader', () => {
  it('sends each sites token in its own header', () => {
    expect(tokenHeader('printables')).toBe('x-printables-token');
    expect(tokenHeader('makerworld')).toBe('x-bambu-token');
  });
});

describe('requiresToken', () => {
  it('is true for a Lima with accounts and false for an older one', () => {
    expect(requiresToken({ db: true, version: '0.4.0', features: ['api_tokens', 'auth_required', 'import_lookup'] })).toBe(true);
    expect(requiresToken({ db: true, version: '0.3.0', features: ['import_lookup'] })).toBe(false);
    expect(requiresToken({ db: true } as never)).toBe(false);
  });
});

describe('authProblem', () => {
  const err = (status: number, code: string) => new LimaError(code, 'The server says so', status);
  it('tells a missing token from a refused one', () => {
    expect(authProblem(err(401, 'unauthenticated'))?.kind).toBe('missing');
    expect(authProblem(err(401, 'invalid_token'))?.kind).toBe('invalid');
  });
  it('explains a role that may not import', () => {
    const problem = authProblem(err(403, 'insufficient_role'));
    expect(problem?.kind).toBe('forbidden');
    expect(problem?.message).toMatch(/member role/);
  });
  it('knows a forced password change', () => {
    expect(authProblem(err(403, 'password_change_required'))?.kind).toBe('password');
  });
  it('leaves every other error alone', () => {
    expect(authProblem(err(404, 'model_not_found'))).toBeNull();
    expect(authProblem(err(403, 'origin_mismatch'))).toBeNull();
    expect(authProblem(new Error('boom'))).toBeNull();
    expect(authProblem(new LimaError('unreachable', 'down'))).toBeNull();
  });
});

describe('API token header', () => {
  const sent: { url: string; headers: Record<string, string> }[] = [];
  const tokens: Record<string, string> = { 'http://nas:6767': 'lima_saved', 'http://other:6767': 'lima_other' };

  beforeEach(() => {
    sent.length = 0;
    setTokenSource(async (base) => tokens[base] ?? null);
    vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
      sent.push({ url, headers: { ...(init.headers as Record<string, string>) } });
      return new Response(JSON.stringify({ items: [] }), { status: 200, headers: { 'content-type': 'application/json' } });
    });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    setTokenSource(async () => null);
  });

  it('sends the saved token of that address as a bearer token', async () => {
    await lima.lookup('http://nas:6767', ['https://www.printables.com/model/1']);
    expect(sent[0]?.headers.authorization).toBe('Bearer lima_saved');
    await lima.lookup('http://other:6767', []);
    expect(sent[1]?.headers.authorization).toBe('Bearer lima_other');
  });
  it("never sends one server's token to another address", async () => {
    await lima.lookup('http://unknown:6767', []);
    expect(sent[0]?.headers.authorization).toBeUndefined();
  });
  it('sends nothing when no token is saved, so a Lima without accounts is called as before', async () => {
    setTokenSource(async () => null);
    await lima.health('http://nas:6767');
    expect(sent[0]?.headers).toEqual({});
  });
  it('lets the options page test a typed token before it is saved', async () => {
    await lima.me('http://nas:6767', 'lima_typed');
    expect(sent[0]?.url).toBe('http://nas:6767/api/auth/me');
    expect(sent[0]?.headers.authorization).toBe('Bearer lima_typed');
    await lima.me('http://nas:6767', '');
    expect(sent[1]?.headers.authorization).toBeUndefined();
  });
  it('keeps the MakerWorld and Printables headers next to it', async () => {
    await lima.preview('http://nas:6767', 'https://makerworld.com/en/models/1', { source: 'makerworld', token: 'bambu-cookie' });
    await lima.preview('http://nas:6767', 'https://www.printables.com/model/1', { source: 'printables', token: 'printables-cookie' });
    expect(sent[0]?.headers).toMatchObject({ authorization: 'Bearer lima_saved', 'x-bambu-token': 'bambu-cookie' });
    expect(sent[1]?.headers).toMatchObject({ authorization: 'Bearer lima_saved', 'x-printables-token': 'printables-cookie' });
  });
  it('turns the 401 and 403 of a Lima with accounts into errors the popup understands', async () => {
    const answers = [
      { status: 401, body: { error: { code: 'unauthenticated', message: 'Sign in to continue' } } },
      { status: 401, body: { error: { code: 'invalid_token', message: 'The API token is invalid, expired or revoked' } } },
      { status: 403, body: { error: { code: 'insufficient_role', message: 'This needs the member role or higher' } } },
    ];
    vi.stubGlobal('fetch', async () => {
      const a = answers.shift()!;
      return new Response(JSON.stringify(a.body), { status: a.status, headers: { 'content-type': 'application/json' } });
    });
    const kinds: (string | undefined)[] = [];
    for (let i = 0; i < 3; i++) {
      kinds.push(await lima.lookup('http://nas:6767', []).then(() => 'ok', (e) => authProblem(e)?.kind));
    }
    expect(kinds).toEqual(['missing', 'invalid', 'forbidden']);
  });
});
