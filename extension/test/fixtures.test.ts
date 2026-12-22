import { readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { MODELS, SITES, lookupFixture, modelUrl, pageHtml, previewFixture } from './fixtures';

const dir = join(dirname(fileURLToPath(import.meta.url)), 'fixtures');

describe('recorded fixtures', () => {
  it('has a model, a lookup, a preview and a page for every site', () => {
    expect(MODELS.map((m) => m.site).sort()).toEqual([...SITES].sort());
    for (const site of SITES) {
      expect(lookupFixture(site)).toMatchObject({ kind: 'model', source: site, project: null });
      expect(modelUrl(site)).toContain(site);
      expect(pageHtml(site)).toContain('<title>');
    }
  });

  it('has previews the popup can render', () => {
    for (const site of SITES) {
      const { status, body } = previewFixture(site);
      if (status === 200) {
        expect(body).toMatchObject({ source: site, name: expect.any(String), files: expect.any(Array), images: expect.any(Array), tags: expect.any(Array) });
      } else {
        expect(body).toMatchObject({ error: { code: expect.any(String), message: expect.any(String) } });
      }
    }
  });

  it('holds nothing that looks like a credential or a person', () => {
    const secret = /eyJ[\w-]{10,}|lima_[0-9a-f]{16,}|bearer\s+\S+|[?&](sig|signature|token|key|access_token)=|set-cookie|cookie:/i;
    for (const site of SITES) {
      for (const name of readdirSync(join(dir, site))) {
        const file = join(dir, site, name);
        const text = readFileSync(file, 'utf8');
        expect(text, `${site}/${name}`).not.toMatch(secret);
        expect(statSync(file).size, `${site}/${name} is small`).toBeLessThan(8 * 1024);
      }
      const preview = previewFixture(site).body as { author?: string | null };
      if (preview.author) expect(preview.author).toBe('maker');
    }
  });
});
