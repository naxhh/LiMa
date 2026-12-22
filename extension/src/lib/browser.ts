import { browser } from 'wxt/browser';
import { originPattern } from './lima';

/** Has the user allowed the extension to talk to this Lima address? */
export function hasAccess(base: string): Promise<boolean> {
  return browser.permissions.contains({ origins: [originPattern(base)] });
}

/** Asks the browser for access. Call it first thing inside a click handler. */
export function requestAccess(origins: string[]): Promise<boolean> {
  return browser.permissions.request({ origins });
}

const MAKERWORLD = ['*://makerworld.com/*', '*://*.makerworld.com/*'];

/**
 * The user's Bambu token: the `token` cookie of a logged-in makerworld.com. Sent with an
 * import and never stored. Null when they aren't logged in (or Firefox hasn't granted access).
 */
export async function bambuToken(): Promise<string | null> {
  try {
    if (!(await browser.permissions.contains({ origins: MAKERWORLD }))) return null;
    const cookies = await browser.cookies.getAll({ domain: 'makerworld.com', name: 'token' });
    return cookies.find((c) => c.value)?.value ?? null;
  } catch {
    return null;
  }
}

export const MAKERWORLD_ORIGINS = MAKERWORLD;
