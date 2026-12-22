import { browser } from 'wxt/browser';
import { storage } from 'wxt/utils/storage';
import { LimaError, lima, projectUrl } from './lima';
import { notifyEnabled } from './settings';

/** An import the background is following so it can tell the user how it ended. */
export interface Tracked {
  jobId: string;
  base: string;
  name: string;
  startedAt: number;
}

const tracked = storage.defineItem<Tracked[]>('local:trackedJobs', { fallback: [] });
const active = new Set<string>();
/** Give up on a job the server no longer knows or that never ends. */
const MAX_AGE_MS = 2 * 60 * 60 * 1000;

export async function track(job: Omit<Tracked, 'startedAt'>) {
  const all = await tracked.getValue();
  if (!all.some((t) => t.jobId === job.jobId)) await tracked.setValue([...all, { ...job, startedAt: Date.now() }]);
  void follow({ ...job, startedAt: Date.now() });
  await showRunning();
}

/** Picks jobs back up after the background was suspended. */
export async function resume() {
  for (const job of await tracked.getValue()) void follow(job);
  await showRunning();
}

async function untrack(jobId: string) {
  await tracked.setValue((await tracked.getValue()).filter((t) => t.jobId !== jobId));
  await showRunning();
}

/** Toolbar badge: how many imports are running. Pages that have their own badge keep it. */
async function showRunning() {
  const n = (await tracked.getValue()).length;
  await browser.action.setBadgeText({ text: n ? String(n) : '' });
  if (n) await browser.action.setBadgeBackgroundColor({ color: '#a86500' });
}

async function follow(job: Tracked) {
  if (active.has(job.jobId)) return;
  active.add(job.jobId);
  try {
    for (;;) {
      if (Date.now() - job.startedAt > MAX_AGE_MS) return await untrack(job.jobId);
      let status;
      try {
        status = await lima.job(job.base, job.jobId);
      } catch (e) {
        if (e instanceof LimaError && e.status === 404) return await untrack(job.jobId);
        await sleep(3000);
        continue;
      }
      if (status.status === 'downloading' || status.status === 'importing') {
        await sleep(1500);
        continue;
      }
      await untrack(job.jobId);
      await announce(job, status);
      return;
    }
  } finally {
    active.delete(job.jobId);
  }
}

async function announce(job: Tracked, status: Awaited<ReturnType<typeof lima.job>>) {
  if (!(await notifyEnabled.getValue())) return;
  if (status.status === 'complete') {
    const skipped = status.warnings.length ? ` ${status.warnings.length} file(s) were skipped.` : '';
    notify(`project:${job.base}:${status.project_id}`, 'Added to Lima', `${job.name}.${skipped}`);
  } else if (status.status === 'duplicate' && status.duplicate) {
    notify(`project:${job.base}:${status.duplicate.project_id}`, 'Already in your library', `${job.name} has the same files as “${status.duplicate.name}”. Open the page's popup to update or import anyway.`);
  } else {
    notify(`failed:${job.jobId}`, 'Import failed', `${job.name}: ${status.error ?? 'nothing was imported'}`);
  }
}

export function notify(id: string, title: string, message: string) {
  void browser.notifications.create(id, { type: 'basic', iconUrl: browser.runtime.getURL('/icon-128.png'), title, message });
}

/** Clicking a "project:<base>:<id>" notification opens that project. */
export function openFromNotification(id: string) {
  const m = /^project:(.+):([^:]+)$/.exec(id);
  if (m?.[1] && m[2]) void browser.tabs.create({ url: projectUrl(m[1], m[2]) });
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
