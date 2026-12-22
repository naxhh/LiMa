// Builds the Chrome output for the Playwright tests: `.output/chrome-mv3-e2e`.
//
// It is the normal build with one change in the manifest: the optional host permissions
// (`http://*/*`) become granted ones. The real extension asks the user for the address of their
// Lima in a browser prompt that no test can click; everything the extension does with that
// permission is still the real code.
import { spawnSync } from 'node:child_process';
import { cpSync, readFileSync, rmSync, writeFileSync } from 'node:fs';

const build = spawnSync('pnpm', ['exec', 'wxt', 'build'], { stdio: 'inherit' });
if (build.status !== 0) process.exit(build.status ?? 1);

rmSync('.output/chrome-mv3-e2e', { recursive: true, force: true });
cpSync('.output/chrome-mv3', '.output/chrome-mv3-e2e', { recursive: true });
const path = '.output/chrome-mv3-e2e/manifest.json';
const manifest = JSON.parse(readFileSync(path, 'utf8'));
manifest.host_permissions = [...manifest.host_permissions, ...manifest.optional_host_permissions];
delete manifest.optional_host_permissions;
writeFileSync(path, JSON.stringify(manifest));
console.log('wrote .output/chrome-mv3-e2e');
