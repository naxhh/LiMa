/** Sets the fake browser up as an extension in a given state, for the component tests. */
import { vi } from 'vitest';
import { browser } from 'wxt/browser';
import { saveToken, limaBase } from '../src/lib/settings';
import { type LimaMock, fetchFor } from './mock-lima';

export const BASE = 'http://lima.test:6767';

export interface EnvOptions {
  /** The saved Lima address; `null` is a fresh install. */
  base?: string | null;
  /** The API token saved for it. */
  token?: string;
  /** Has the browser granted access to the Lima address? Default yes. */
  granted?: boolean;
  /** The address of the tab the popup was opened on. */
  page?: string;
  /** Cookies of the third-party sites, by name (the user's logins). */
  cookies?: Record<string, string>;
  /** The Lima the extension talks to; `null` means nothing answers. */
  lima?: LimaMock | null;
}

export async function setUp(options: EnvOptions = {}) {
  const { base = BASE, granted = true, lima = null } = options;
  if (base) {
    await limaBase.setValue(base);
    if (options.token) await saveToken(base, options.token);
  }
  vi.spyOn(browser.permissions, 'contains').mockResolvedValue(granted as never);
  const request = vi.spyOn(browser.permissions, 'request').mockResolvedValue(granted as never);
  vi.spyOn(browser.tabs, 'query').mockResolvedValue((options.page ? [{ url: options.page }] : []) as never);
  const create = vi.spyOn(browser.tabs, 'create').mockResolvedValue({} as never);
  vi.spyOn(browser.cookies, 'getAll').mockImplementation((async (details: { name?: string }) =>
    options.cookies && details.name && options.cookies[details.name] ? [{ name: details.name, value: options.cookies[details.name] }] : []) as never);
  vi.spyOn(browser.runtime, 'sendMessage').mockResolvedValue(undefined as never);
  vi.spyOn(browser.runtime, 'openOptionsPage').mockResolvedValue(undefined as never);
  vi.stubGlobal(
    'fetch',
    lima
      ? fetchFor(lima, base ?? BASE)
      : async () => {
          throw new TypeError('network down');
        },
  );
  return { permissionRequest: request, tabCreate: create };
}
