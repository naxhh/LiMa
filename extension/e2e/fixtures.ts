/**
 * Playwright fixtures: Chromium with the built extension loaded, the third-party sites served
 * from `test/fixtures`, and Lima as a local mock server.
 *
 * Nothing leaves the machine: a request to any host that is not the mock Lima, a fixture page or
 * an image of those pages is aborted and listed in `blocked`, and every test checks the list is empty.
 */
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { type BrowserContext, type Page, type Worker, chromium, expect, test as base } from '@playwright/test';
import { MODELS, pageHtml } from '../test/fixtures';
import type { LimaMockOptions } from '../test/mock-lima';
import { COVER, type RunningLima, startLima } from './lima-server';

// The service worker's `chrome`, the one call the tests make on it.
declare const chrome: { storage: { local: { set(items: Record<string, unknown>): Promise<void> } } };

export const EXTENSION_DIR = resolve(import.meta.dirname, '../.output/chrome-mv3-e2e');

const SITE_HOST = /(^|\.)(printables|makerworld|thingiverse)\.com$/;
const IMAGE_PATH = /\.(jpe?g|png|webp|gif|svg)$/i;

interface Fixtures {
  context: BrowserContext;
  serviceWorker: Worker;
  extensionId: string;
  /** Requests the test setup refused (anything that would have left the machine). */
  blocked: string[];
  /** Starts a mock Lima; stopped when the test ends. */
  startLima: (options?: LimaMockOptions, port?: number) => Promise<RunningLima>;
  /** Saves the Lima address (and API token) the way the options page does. */
  connect: (lima: RunningLima, token?: string) => Promise<void>;
}

export const test = base.extend<Fixtures>({
  blocked: async ({}, use) => {
    await use([]);
  },

  context: async ({ blocked }, use) => {
    const userDataDir = mkdtempSync(join(tmpdir(), 'lima-ext-'));
    // `channel: 'chromium'` is the full Chromium in its new headless mode, the one that runs extensions.
    const context = await chromium.launchPersistentContext(userDataDir, {
      channel: 'chromium',
      args: [`--disable-extensions-except=${EXTENSION_DIR}`, `--load-extension=${EXTENSION_DIR}`],
      locale: 'en-US',
      timezoneId: 'UTC',
      reducedMotion: 'reduce',
    });
    await context.route('**/*', async (route) => {
      const url = new URL(route.request().url());
      if (url.protocol === 'chrome-extension:' || url.protocol === 'data:' || url.protocol === 'blob:') return route.continue();
      if (url.hostname === '127.0.0.1') return route.continue();
      if (SITE_HOST.test(url.hostname) || url.hostname.endsWith('.bblmw.com')) {
        if (IMAGE_PATH.test(url.pathname)) return route.fulfill({ contentType: 'image/svg+xml', body: COVER });
        const model = MODELS.find((m) => m.url === url.href);
        if (model && route.request().resourceType() === 'document') return route.fulfill({ contentType: 'text/html', body: pageHtml(model.site) });
      }
      blocked.push(`${route.request().method()} ${url.href}`);
      return route.abort();
    });
    // A fresh install opens the options page by itself (the extension does that on purpose).
    // Close it so each test starts with the pages it opens.
    const isOptions = (p: Page) => p.url().endsWith('/options.html');
    await expect.poll(() => context.pages().some(isOptions), { timeout: 15_000 }).toBe(true);
    await context.pages().find(isOptions)!.close();
    await use(context);
    await context.close();
    rmSync(userDataDir, { recursive: true, force: true });
  },

  serviceWorker: async ({ context }, use) => {
    const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent('serviceworker'));
    await use(worker);
  },

  extensionId: async ({ serviceWorker }, use) => {
    await use(new URL(serviceWorker.url()).host);
  },

  startLima: async ({}, use) => {
    const running: RunningLima[] = [];
    await use(async (options, port) => {
      const lima = await startLima(options, port);
      running.push(lima);
      return lima;
    });
    await Promise.all(running.map((l) => l.close()));
  },

  connect: async ({ serviceWorker }, use) => {
    await use(async (lima, token) => {
      await serviceWorker.evaluate(
        async ([base, apiToken]) => {
          await chrome.storage.local.set({ limaBase: base, limaTokens: apiToken ? { [base!]: apiToken } : {} });
        },
        [lima.base, token] as const,
      );
    });
  },
});

export { expect } from '@playwright/test';

/** Opens a page of the extension (`popup.html`, `options.html`). */
export async function openExtensionPage(context: BrowserContext, extensionId: string, name: 'popup' | 'options'): Promise<Page> {
  const page = await context.newPage();
  await page.goto(`chrome-extension://${extensionId}/${name}.html`);
  return page;
}

/** A user's login on a site, as the extension reads it (the site cookie). Values are fake. */
export async function logIn(context: BrowserContext, site: 'printables' | 'makerworld', value = `${site}-login-token`) {
  const cookie = site === 'printables' ? { name: 'auth.access_token', domain: '.printables.com' } : { name: 'token', domain: '.makerworld.com' };
  await context.addCookies([{ ...cookie, value, path: '/', secure: true }]);
  return value;
}
