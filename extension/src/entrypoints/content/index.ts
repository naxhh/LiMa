import { browser } from 'wxt/browser';
import type { JobStatus, Message, PageStatus, QuickResult } from '../../lib/messages';

/**
 * A small button on model pages of Printables, MakerWorld and Thingiverse: sends the model to
 * Lima with the saved defaults, or shows that the library already has it. It floats in a corner
 * rather than sitting in each site's layout, so a redesign of a site can't break it.
 */
export default defineContentScript({
  matches: ['*://*.printables.com/*', '*://makerworld.com/*', '*://*.makerworld.com/*', '*://*.thingiverse.com/*'],
  runAt: 'document_idle',
  main() {
    const host = document.createElement('div');
    host.style.cssText = 'all:initial;position:fixed;right:16px;bottom:16px;z-index:2147483647;';
    const root = host.attachShadow({ mode: 'open' });
    root.innerHTML = `<style>${CSS}</style><button id="b" type="button" hidden></button>`;
    const button = root.getElementById('b') as HTMLButtonElement;

    type View = { label: string; tone: 'idle' | 'busy' | 'in' | 'err'; title?: string; onClick?: () => void };
    let current = '';
    let seq = 0;

    const send = <T>(m: Message): Promise<T | null> =>
      browser.runtime.sendMessage(m).then((r) => r as T, () => null);

    function show(view: View | null) {
      if (!view) {
        button.hidden = true;
        host.remove();
        return;
      }
      if (!host.isConnected) document.documentElement.append(host);
      button.hidden = false;
      button.className = view.tone;
      button.disabled = !view.onClick;
      button.title = view.title ?? '';
      button.innerHTML = `<i></i><span></span>`;
      button.querySelector('span')!.textContent = view.label;
      button.onclick = view.onClick ?? null;
    }

    const idle = (): View => ({ label: 'Send to Lima', tone: 'idle', title: 'Import this model into Lima', onClick: () => void start() });
    const inLibrary = (id: string, name?: string): View => ({
      label: 'In Lima · Open',
      tone: 'in',
      title: name ? `Open “${name}” in Lima` : 'Open in Lima',
      onClick: () => void send({ type: 'open-project', projectId: id }),
    });
    const failed = (message: string): View => ({ label: "Couldn't import · Retry", tone: 'err', title: message, onClick: () => void start() });

    async function refresh() {
      const url = location.href;
      current = url;
      const mine = ++seq;
      show(null);
      const status = await send<PageStatus>({ type: 'page-status', url });
      if (mine !== seq) return;
      if (status?.state === 'auth') {
        // Not signed in to Lima (or not allowed): say so instead of a button that would fail.
        const { kind, title, message } = status.problem;
        const fixable = kind === 'missing' || kind === 'invalid';
        return show({ label: fixable ? 'Lima: add your API token' : `Lima: ${title}`, tone: 'err', title: message, onClick: fixable ? () => void send({ type: 'open-options' }) : undefined });
      }
      if (status?.state !== 'model') return;
      show(status.project ? inLibrary(status.project.id, status.project.name) : idle());
    }

    async function start() {
      const mine = seq;
      show({ label: 'Sending…', tone: 'busy' });
      const res = await send<QuickResult>({ type: 'quick-import', url: location.href });
      if (mine !== seq) return;
      if (!res) return show(failed('The extension was updated. Reload this page.'));
      if (res.kind === 'exists') return show(inLibrary(res.project.id, res.project.name));
      if (res.kind === 'error') return show(failed(res.message));

      for (;;) {
        await new Promise((r) => setTimeout(r, 1500));
        if (mine !== seq) return;
        const job = await send<JobStatus>({ type: 'job', jobId: res.jobId });
        if (mine !== seq) return;
        if (!job) return show(failed('Lost track of the import.'));
        if (job.status === 'complete') return show(inLibrary(job.projectId, res.name));
        if (job.status === 'failed') return show(failed(job.error ?? 'Nothing was imported.'));
        if (job.status === 'duplicate') return show(failed('The same files are already in your library. Use the toolbar popup to update or import anyway.'));
        show({ label: `Importing ${job.done}/${job.total}`, tone: 'busy' });
      }
    }

    // Printables and MakerWorld are single-page apps: the address changes without a reload.
    setInterval(() => {
      if (location.href !== current) void refresh();
    }, 700);
    void refresh();
  },
});

const CSS = `
:host { all: initial; }
button { all: unset; box-sizing: border-box; display: inline-flex; align-items: center; gap: 8px; height: 36px; padding: 0 14px; border-radius: 999px;
  font: 600 13px/1 system-ui, -apple-system, 'Segoe UI', sans-serif; cursor: pointer; color: #fff; background: #0e9f83;
  box-shadow: 0 6px 24px -8px rgb(0 0 0 / .5); }
button[hidden] { display: none; }
button:hover:not(:disabled) { filter: brightness(.95); }
button:focus-visible { outline: 2px solid #0e9f83; outline-offset: 2px; }
button:disabled { cursor: default; }
i { width: 14px; height: 14px; border-radius: 4px; background: currentColor; position: relative; flex: none; }
i::after { content: ''; position: absolute; inset: 4px; border-radius: 1.5px; background: #0e9f83; }
button.in { background: #e3f4f0; color: #0b7a65; } button.in i::after { background: #e3f4f0; }
button.busy { background: #ebeff4; color: #4f5a6b; } button.busy i::after { background: #ebeff4; }
button.err { background: #fbe9e9; color: #c62828; } button.err i::after { background: #fbe9e9; }
@media (prefers-color-scheme: dark) {
  button { background: #4fe3c1; color: #04110d; } i::after { background: #4fe3c1; }
  button.in { background: #12342d; color: #4fe3c1; } button.in i::after { background: #12342d; }
  button.busy { background: #141922; color: #9aa4b5; } button.busy i::after { background: #141922; }
  button.err { background: #3a1818; color: #ff7a7a; } button.err i::after { background: #3a1818; }
}
`;
