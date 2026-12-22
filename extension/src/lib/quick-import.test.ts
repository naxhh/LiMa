import { beforeEach, describe, expect, it, vi } from 'vitest';

const tokens = vi.hoisted(() => ({ makerworld: vi.fn(async () => null as string | null), printables: vi.fn(async () => null as string | null) }));
vi.mock('./browser', () => ({
  LOGIN_SITES: { makerworld: { name: 'MakerWorld', token: tokens.makerworld }, printables: { name: 'Printables', token: tokens.printables } },
}));
vi.mock('./settings', () => ({
  importDefaults: { getValue: vi.fn(async () => ({ models: true, otherFiles: false, images: true, extractZips: false })) },
}));
vi.mock('./lima', async (orig) => {
  const real = await orig<typeof import('./lima')>();
  return { ...real, lima: { lookup: vi.fn(), preview: vi.fn(), startImport: vi.fn() } };
});

import { LimaError, lima } from './lima';
import { quickImport } from './quick-import';

const url = 'https://www.printables.com/model/1-x';
const preview = {
  name: 'Sword',
  source: 'printables',
  login_required: false,
  files: [
    { id: 'a', name: 'a.stl', kind: 'model', size: 1, group: null },
    { id: 'b', name: 'b.gcode', kind: 'gcode', size: 1, group: null },
  ],
};

beforeEach(() => {
  vi.mocked(lima.lookup).mockReset();
  vi.mocked(lima.preview).mockReset();
  vi.mocked(lima.startImport).mockReset();
  tokens.makerworld.mockResolvedValue(null);
  tokens.printables.mockResolvedValue(null);
});

describe('quickImport', () => {
  it('imports models and images with the saved defaults', async () => {
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'printables' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue(preview as never);
    vi.mocked(lima.startImport).mockResolvedValue({ job_id: 'j1', project_id: 'p1' });
    expect(await quickImport('http://lima', url)).toEqual({ kind: 'started', jobId: 'j1', name: 'Sword' });
    expect(lima.startImport).toHaveBeenCalledWith(
      'http://lima',
      { url, file_ids: ['a'], include_images: true, extract_zips: false },
      { source: 'printables', token: null },
    );
  });

  it('says what to do when Lima refuses the token or the role', async () => {
    const refusals: [LimaError, string][] = [
      [new LimaError('unauthenticated', 'Sign in to continue', 401), 'auth_missing'],
      [new LimaError('invalid_token', 'The API token is invalid, expired or revoked', 401), 'auth_invalid'],
      [new LimaError('insufficient_role', 'This needs the member role or higher', 403), 'auth_forbidden'],
    ];
    for (const [error, code] of refusals) {
      vi.mocked(lima.lookup).mockRejectedValueOnce(error);
      const result = await quickImport('http://lima', url);
      expect(result).toMatchObject({ kind: 'error', code });
      expect((result as { message: string }).message).toMatch(/token|role/i);
    }
  });

  it('reports a model the library already has without importing', async () => {
    vi.mocked(lima.lookup).mockResolvedValue({
      items: [{ url, kind: 'model', source: 'printables', project: { id: 'p9', name: 'Sword', cover_asset_id: null } }],
    } as never);
    expect(await quickImport('http://lima', url)).toEqual({ kind: 'exists', project: { id: 'p9', name: 'Sword' } });
    expect(lima.preview).not.toHaveBeenCalled();
  });

  it('turns a duplicate answer into "exists"', async () => {
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'printables' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue(preview as never);
    vi.mocked(lima.startImport).mockRejectedValue(new LimaError('duplicate_project', 'dup', 409, { project_id: 'p2', name: 'Sword' }));
    expect(await quickImport('http://lima', url)).toEqual({ kind: 'exists', project: { id: 'p2', name: 'Sword' } });
  });

  it('asks for a MakerWorld login before downloading', async () => {
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'makerworld' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue({ ...preview, source: 'makerworld', login_required: true } as never);
    const res = await quickImport('http://lima', url);
    expect(res).toMatchObject({ kind: 'error', code: 'bambu_login_required' });
    expect(lima.startImport).not.toHaveBeenCalled();
  });

  it('sends the token for MakerWorld downloads', async () => {
    tokens.makerworld.mockResolvedValue('tok');
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'makerworld' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue({ ...preview, source: 'makerworld', login_required: true } as never);
    vi.mocked(lima.startImport).mockResolvedValue({ job_id: 'j', project_id: 'p' });
    await quickImport('http://lima', url);
    expect(vi.mocked(lima.startImport).mock.calls[0]?.[2]).toEqual({ source: 'makerworld', token: 'tok' });
  });

  it('asks for a Printables login before downloading', async () => {
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'printables' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue({ ...preview, source: 'printables', login_required: true } as never);
    expect(await quickImport('http://lima', url)).toMatchObject({ kind: 'error', code: 'printables_login_required' });
    expect(lima.startImport).not.toHaveBeenCalled();
  });

  it('sends the token for Printables downloads', async () => {
    tokens.printables.mockResolvedValue('ptok');
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'printables' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue({ ...preview, source: 'printables', login_required: true } as never);
    vi.mocked(lima.startImport).mockResolvedValue({ job_id: 'j', project_id: 'p' });
    await quickImport('http://lima', url);
    expect(vi.mocked(lima.startImport).mock.calls[0]?.[2]).toEqual({ source: 'printables', token: 'ptok' });
  });

  it('refuses links that are not models', async () => {
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'collection' }] } as never);
    expect(await quickImport('http://lima', url)).toMatchObject({ kind: 'error', code: 'unsupported_url' });
  });

  it('passes Lima errors on', async () => {
    vi.mocked(lima.lookup).mockRejectedValue(new LimaError('unreachable', 'no route'));
    expect(await quickImport('http://lima', url)).toEqual({ kind: 'error', code: 'unreachable', message: 'no route' });
  });
});
