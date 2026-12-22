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

const PRINTABLES = ['*://printables.com/*', '*://*.printables.com/*'];
export const PRINTABLES_ORIGINS = PRINTABLES;

/** The user's printables.com sign-in (the `auth.access_token` cookie), or null when signed out. */
export async function printablesToken(): Promise<string | null> {
  try {
    if (!(await browser.permissions.contains({ origins: PRINTABLES }))) return null;
    const cookies = await browser.cookies.getAll({ domain: 'printables.com', name: 'auth.access_token' });
    return cookies.find((c) => c.value)?.value ?? null;
  } catch {
    return null;
  }
}

/** The sites that only give files to signed-in users, and how to read the user's sign-in. */
export const LOGIN_SITES: Record<string, { name: string; home: string; origins: string[]; token: () => Promise<string | null> }> = {
  makerworld: { name: 'MakerWorld', home: 'https://makerworld.com/', origins: MAKERWORLD, token: bambuToken },
  printables: { name: 'Printables', home: 'https://www.printables.com/', origins: PRINTABLES, token: printablesToken },
};
