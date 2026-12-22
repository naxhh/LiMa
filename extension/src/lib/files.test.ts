import { describe, expect, it } from 'vitest';
import { DEFAULT_IMPORT, defaultSelection, formatBytes, groupFiles, summarize } from './files';
import type { PreviewFile } from './lima';

const f = (id: string, kind: string, size: number | null, group: string | null = null): PreviewFile => ({
  id,
  name: `${id}.x`,
  kind,
  size,
  group,
});
const files = [f('a', 'model', 1_200_000), f('b', 'gcode', 9_800_000), f('c', 'other', null), f('d', 'model', 3_400_000)];

describe('defaultSelection', () => {
  it('takes models only by default', () => {
    expect(defaultSelection(files, DEFAULT_IMPORT)).toEqual(['a', 'd']);
  });
  it('can take everything else too', () => {
    expect(defaultSelection(files, { ...DEFAULT_IMPORT, otherFiles: true })).toEqual(['a', 'b', 'c', 'd']);
    expect(defaultSelection(files, { ...DEFAULT_IMPORT, models: false })).toEqual([]);
  });
});

describe('summarize', () => {
  it('counts and adds sizes, ignoring unknown ones', () => {
    expect(summarize(files, ['a', 'c', 'd'])).toEqual({ count: 3, bytes: 4_600_000 });
    expect(summarize(files, [])).toEqual({ count: 0, bytes: 0 });
  });
});

describe('formatBytes', () => {
  it('uses decimal units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1_200_000)).toBe('1.2 MB');
  });
});

describe('groupFiles', () => {
  it('groups by label in first-seen order', () => {
    const grouped = groupFiles([f('a', 'model', 1, 'P1'), f('b', 'model', 1, 'P2'), f('c', 'model', 1, 'P1')]);
    expect(grouped.map((g) => [g.group, g.files.map((x) => x.id)])).toEqual([
      ['P1', ['a', 'c']],
      ['P2', ['b']],
    ]);
  });
});
