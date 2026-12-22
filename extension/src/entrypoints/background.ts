import { browser } from 'wxt/browser';
import { hasAccess } from '../lib/browser';
import { notifyEnabled, tokenFor } from '../lib/settings';
import { openFromNotification, notify, resume, track } from '../lib/jobs';
import { NO_TOKEN, authProblem, lima, missingFeatures, projectUrl, requiresToken } from '../lib/lima';
import type { Message, PageStatus, QuickResult } from '../lib/messages';
import { quickImport } from '../lib/quick-import';
import { limaBase } from '../lib/settings';

const MENU = 'send-link';

/** The saved Lima address, if the browser has let us use it. */
async function connection(): Promise<string | null> {
  const base = await limaBase.getValue();
  return base && (await hasAccess(base)) ? base : null;
}

async function pageStatus(url: string, tabId?: number): Promise<PageStatus> {
  const base = await connection();
  if (!base) return { state: 'unconfigured' };
  try {
    const health = await lima.health(base);
    if (missingFeatures(health).length) return { state: 'unreachable' };
    if (requiresToken(health) && !(await tokenFor(base))) return { state: 'auth', problem: NO_TOKEN() };
    const item = (await lima.lookup(base, [url])).items[0];
    if (!item || item.kind !== 'model') return { state: 'other' };
    if (tabId !== undefined) {
      const inLibrary = !!item.project;
      await browser.action.setBadgeText({ tabId, text: inLibrary ? '✓' : '' });
      if (inLibrary) await browser.action.setBadgeBackgroundColor({ tabId, color: '#0e9f83' });
    }
    return { state: 'model', base, project: item.project ? { id: item.project.id, name: item.project.name } : null };
  } catch (e) {
    const problem = authProblem(e);
    return problem ? { state: 'auth', problem } : { state: 'unreachable' };
  }
}

async function startQuickImport(url: string): Promise<QuickResult> {
  const base = await connection();
  if (!base) return { kind: 'error', code: 'unconfigured', message: 'Set your Lima address in the extension options first.' };
  const result = await quickImport(base, url);
  if (result.kind === 'started') await track({ jobId: result.jobId, base, name: result.name });
  return result;
}

async function handle(msg: Message, tabId?: number): Promise<unknown> {
  switch (msg.type) {
    case 'page-status':
      return pageStatus(msg.url, tabId);
    case 'quick-import':
      return startQuickImport(msg.url);
    case 'job': {
      const base = await connection();
      if (!base) return null;
      const j = await lima.job(base, msg.jobId).catch(() => null);
      return j && { status: j.status, done: j.done, total: j.total, projectId: j.project_id, error: j.error };
    }
    case 'open-options':
      await browser.runtime.openOptionsPage();
      return null;
    case 'open-project': {
      const base = await connection();
      if (base) await browser.tabs.create({ url: projectUrl(base, msg.projectId) });
      return null;
    }
    case 'track': {
      const base = await connection();
      if (base) await track({ jobId: msg.jobId, base, name: msg.name });
      return null;
    }
  }
}

export default defineBackground(() => {
  browser.runtime.onInstalled.addListener(({ reason }) => {
    browser.contextMenus.create({ id: MENU, title: 'Send link to Lima', contexts: ['link', 'page'] });
    if (reason === 'install') void browser.runtime.openOptionsPage();
  });

  browser.runtime.onMessage.addListener((msg: Message, sender) => handle(msg, sender.tab?.id));

  browser.contextMenus.onClicked.addListener(async (info) => {
    if (info.menuItemId !== MENU) return;
    const url = info.linkUrl ?? info.pageUrl;
    if (!url) return;
    const result = await startQuickImport(url);
    if (!(await notifyEnabled.getValue())) return;
    if (result.kind === 'started') notify(`started:${result.jobId}`, 'Sending to Lima', result.name);
    else if (result.kind === 'exists') notify(`project:${(await limaBase.getValue()) ?? ''}:${result.project.id}`, 'Already in your library', `${result.project.name}. Click to open it.`);
    else notify(`error:${Date.now()}`, "Couldn't send to Lima", result.message);
  });

  browser.notifications.onClicked.addListener((id) => openFromNotification(id));

  // The browser may suspend this script mid-import: an alarm brings it back to finish following.
  browser.alarms.create('resume-jobs', { periodInMinutes: 0.5 });
  browser.alarms.onAlarm.addListener((a) => {
    if (a.name === 'resume-jobs') void resume();
  });
  void resume();
});
