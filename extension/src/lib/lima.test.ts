import { describe, expect, it } from 'vitest';
import { collectionUrl, missingFeatures, normalizeBase, originPattern, projectUrl, tokenHeader } from './lima';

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
