import { storage } from 'wxt/utils/storage';
import { DEFAULT_IMPORT, type ImportDefaults } from './files';

/** Where the user's Lima runs, e.g. `http://lima.local:6767`. */
export const limaBase = storage.defineItem<string | null>('local:limaBase', { fallback: null });

export const importDefaults = storage.defineItem<ImportDefaults>('local:importDefaults', { fallback: DEFAULT_IMPORT });

/** Show a desktop notification when an import started from the page, menu or popup ends. */
export const notifyEnabled = storage.defineItem<boolean>('local:notify', { fallback: true });
