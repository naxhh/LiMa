// Re-records test/fixtures/<site>/{lookup,preview}.json. Manual use only: CI never runs this and
// never calls Printables, MakerWorld or Thingiverse.
//
// The extension does not read those sites: it sends the page URL to Lima, and Lima reads the site
// (the sites sit behind bot protection that a plain fetch cannot pass). What the popup renders is
// Lima's answer, so that is what gets recorded: the lookup and the preview of each public model in
// test/fixtures/models.json, as `{ "status": 200, "body": … }`. A refusal is recorded too (for
// example Thingiverse without a token on the server: that is a state the popup has a screen for).
//
//   LIMA_URL=http://localhost:6767 LIMA_TOKEN=lima_… node scripts/record-fixtures.mjs
//
// Use a Lima that can reach the internet, and an API token of a member (Profile → New token).
// The answers are trimmed and scrubbed (see `scrub`) and the script refuses to write anything
// that looks like a credential. Read `git diff` before committing.
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', 'test', 'fixtures');
const base = (process.env.LIMA_URL ?? 'http://localhost:6767').replace(/\/+$/, '');
const token = process.env.LIMA_TOKEN;
if (!token) {
  console.error('Set LIMA_TOKEN to an API token of your Lima (Profile → New token).');
  process.exit(1);
}

async function post(path, body) {
  const res = await fetch(`${base}/api${path}`, {
    method: 'POST',
    headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(90_000),
  });
  return { status: res.status, body: await res.json() };
}

/** Small and anonymous: the popup needs the shape, not the whole model. */
function scrub(preview) {
  if (preview.status !== 200) return preview;
  const b = { ...preview.body };
  b.author = b.author ? 'maker' : null;
  b.description = '';
  b.files = b.files.slice(0, 4);
  b.images = b.images.slice(0, 3);
  b.tags = b.tags.slice(0, 4);
  b.logged_in = false;
  return { status: 200, body: b };
}

// What a credential looks like: a JWT, a Lima token, a bearer header, a signed or keyed URL, a cookie.
const SECRET = /eyJ[\w-]{10,}|lima_[0-9a-f]{16,}|bearer\s+\S+|[?&](sig|signature|token|key|access_token)=|set-cookie|cookie:/i;

async function write(site, name, value) {
  const text = `${JSON.stringify(value, null, 2)}\n`;
  const hit = SECRET.exec(text);
  if (hit) throw new Error(`${site}/${name}.json contains "${hit[0]}": not writing it`);
  await mkdir(join(root, site), { recursive: true });
  await writeFile(join(root, site, `${name}.json`), text);
  console.log(`wrote test/fixtures/${site}/${name}.json (${value.status})`);
}

for (const { site, url } of JSON.parse(await readFile(join(root, 'models.json'), 'utf8'))) {
  const lookup = await post('/imports/lookup', { urls: [url] });
  // The library of the recording Lima must not already hold the model.
  if (lookup.body?.items?.[0]) lookup.body.items[0].project = null;
  await write(site, 'lookup', lookup);
  await write(site, 'preview', scrub(await post('/imports/preview', { url })));
}
