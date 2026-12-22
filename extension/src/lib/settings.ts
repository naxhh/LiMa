import { storage } from 'wxt/utils/storage';
import { DEFAULT_IMPORT, type ImportDefaults } from './files';
import { setTokenSource } from './lima';

/** Where the user's Lima runs, e.g. `http://lima.local:6767`. */
export const limaBase = storage.defineItem<string | null>('local:limaBase', { fallback: null });

export const importDefaults = storage.defineItem<ImportDefaults>('local:importDefaults', { fallback: DEFAULT_IMPORT });

/** Show a desktop notification when an import started from the page, menu or popup ends. */
export const notifyEnabled = storage.defineItem<boolean>('local:notify', { fallback: true });

/**
 * The API token of each Lima address (a Lima with accounts needs one). Kept per address, so
 * pointing the extension at another server never sends it the first one's token. It stays in
 * this extension's own storage and is only ever sent to the address it belongs to.
 */
export const limaTokens = storage.defineItem<Record<string, string>>('local:limaTokens', { fallback: {} });

export async function tokenFor(base: string): Promise<string | null> {
  return (await limaTokens.getValue())[base] || null;
}

export async function saveToken(base: string, token: string) {
  const all = { ...(await limaTokens.getValue()) };
  if (token) all[base] = token;
  else delete all[base];
  await limaTokens.setValue(all);
}

setTokenSource(tokenFor);
