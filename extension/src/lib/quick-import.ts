import { LOGIN_SITES } from './browser';
import { defaultSelection } from './files';
import { LimaError, authProblem, lima } from './lima';
import type { QuickResult } from './messages';
import { importDefaults } from './settings';

/**
 * Imports a model page with the saved defaults, no questions asked: used by the in-page button and
 * the right-click menu. A model the library already has is reported, never imported twice.
 */
export async function quickImport(base: string, url: string): Promise<QuickResult> {
  try {
    const { items } = await lima.lookup(base, [url]);
    const item = items[0];
    if (!item || item.kind !== 'model') {
      return { kind: 'error', code: 'unsupported_url', message: 'That is not a Printables, MakerWorld or Thingiverse model link.' };
    }
    if (item.project) return { kind: 'exists', project: { id: item.project.id, name: item.project.name } };

    const defaults = await importDefaults.getValue();
    const site = LOGIN_SITES[item.source ?? ''];
    const login = site ? { source: item.source ?? '', token: await site.token() } : null;
    const preview = await lima.preview(base, url, login);
    const fileIds = defaultSelection(preview.files, defaults);
    if (site && preview.login_required && fileIds.length > 0 && !login?.token) {
      return { kind: 'error', code: preview.source === 'makerworld' ? 'bambu_login_required' : `${preview.source}_login_required`, message: `Log in to ${site.name} in this browser to download its files.` };
    }
    const started = await lima.startImport(
      base,
      { url, file_ids: fileIds, include_images: defaults.images, extract_zips: defaults.extractZips },
      fileIds.length > 0 ? login : null,
    );
    return { kind: 'started', jobId: started.job_id, name: preview.name };
  } catch (e) {
    const problem = authProblem(e);
    if (problem) return { kind: 'error', code: `auth_${problem.kind}`, message: `${problem.title}. ${problem.message}` };
    if (e instanceof LimaError) {
      if (e.code === 'duplicate_project') {
        const d = e.details as { project_id: string; name: string } | undefined;
        if (d) return { kind: 'exists', project: { id: d.project_id, name: d.name } };
      }
      return { kind: 'error', code: e.code, message: e.message };
    }
    return { kind: 'error', code: 'unknown', message: String(e) };
  }
}
