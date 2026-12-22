import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('./browser', () => ({ bambuToken: vi.fn(async () => null) }));
vi.mock('./settings', () => ({
  importDefaults: { getValue: vi.fn(async () => ({ models: true, otherFiles: false, images: true, extractZips: false })) },
}));
vi.mock('./lima', async (orig) => {
  const real = await orig<typeof import('./lima')>();
  return { ...real, lima: { lookup: vi.fn(), preview: vi.fn(), startImport: vi.fn() } };
});

import { bambuToken } from './browser';
import { LimaError, lima } from './lima';
import { quickImport } from './quick-import';

const url = 'https://www.printables.com/model/1-x';
const preview = {
  name: 'Sword',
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
  vi.mocked(bambuToken).mockResolvedValue(null);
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
      null,
    );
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
    vi.mocked(lima.preview).mockResolvedValue({ ...preview, login_required: true } as never);
    const res = await quickImport('http://lima', url);
    expect(res).toMatchObject({ kind: 'error', code: 'bambu_login_required' });
    expect(lima.startImport).not.toHaveBeenCalled();
  });

  it('sends the token for MakerWorld downloads', async () => {
    vi.mocked(bambuToken).mockResolvedValue('tok');
    vi.mocked(lima.lookup).mockResolvedValue({ items: [{ url, kind: 'model', source: 'makerworld' }] } as never);
    vi.mocked(lima.preview).mockResolvedValue({ ...preview, login_required: true } as never);
    vi.mocked(lima.startImport).mockResolvedValue({ job_id: 'j', project_id: 'p' });
    await quickImport('http://lima', url);
    expect(vi.mocked(lima.startImport).mock.calls[0]?.[2]).toBe('tok');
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
