import { useCallback, useEffect, useState } from 'react';
import { browser } from 'wxt/browser';
import { storage } from 'wxt/utils/storage';
import { LOGIN_SITES, hasAccess } from '../../lib/browser';
import { DEFAULT_IMPORT, type ImportDefaults } from '../../lib/files';
import { type AuthProblem, type CollectionPreview, LimaError, type LookupItem, NO_TOKEN, type Preview, authProblem, collectionUrl, lima, missingFeatures, requiresToken } from '../../lib/lima';
import { importDefaults, limaBase, tokenFor } from '../../lib/settings';
import { Banner, Shell, Spinner, openTab } from '../../ui/components';
import { CollectionJobView } from './CollectionJobView';
import { CollectionView } from './CollectionView';
import { JobView } from './JobView';
import { ModelView } from './ModelView';

/** Import jobs started from a page, so reopening the popup picks the progress back up. */
const jobs = storage.defineItem<Record<string, string>>('session:jobs', { fallback: {} });

type Boot =
  | { kind: 'loading' }
  | { kind: 'setup' }
  | { kind: 'noaccess'; base: string }
  | { kind: 'unreachable'; base: string }
  | { kind: 'outdated'; base: string; missing: string[] }
  | { kind: 'unsupported'; base: string }
  | { kind: 'auth'; base: string; problem: AuthProblem }
  | { kind: 'collection'; base: string; url: string; preview: CollectionPreview }
  | { kind: 'collection-imported'; base: string; collectionId: string; name: string }
  | { kind: 'collection-job'; base: string; url: string; jobId: string }
  | { kind: 'failed'; base: string; error: LimaError; url: string }
  | { kind: 'job'; base: string; jobId: string; url: string }
  | { kind: 'model'; base: string; url: string; preview: Preview; existing: LookupItem['project']; defaults: ImportDefaults };

async function boot(pageUrl?: string): Promise<Boot> {
  const base = await limaBase.getValue();
  if (!base) return { kind: 'setup' };
  if (!(await hasAccess(base))) return { kind: 'noaccess', base };
  try {
    const health = await lima.health(base);
    const missing = missingFeatures(health);
    if (missing.length) return { kind: 'outdated', base, missing };
    if (requiresToken(health) && !(await tokenFor(base))) return { kind: 'auth', base, problem: NO_TOKEN() };
  } catch (e) {
    if (e instanceof LimaError && e.code === 'unreachable') return { kind: 'unreachable', base };
    return { kind: 'outdated', base, missing: ['health'] };
  }

  const url = pageUrl ?? (await browser.tabs.query({ active: true, currentWindow: true }))[0]?.url ?? '';
  let items: LookupItem[];
  try {
    items = (await lima.lookup(base, [url])).items;
  } catch (e) {
    const problem = authProblem(e);
    if (problem) return { kind: 'auth', base, problem };
    throw e;
  }
  const item = items[0];
  if (!item || item.kind === 'unsupported') return { kind: 'unsupported', base };
  if (item.kind === 'collection') return bootCollection(base, url, item);

  const saved = (await jobs.getValue())[url];
  if (saved) {
    try {
      await lima.job(base, saved);
      return { kind: 'job', base, jobId: saved, url };
    } catch {
      await forget(url);
    }
  }

  try {
    const site = LOGIN_SITES[item.source ?? ''];
    const login = site ? { source: item.source ?? '', token: await site.token() } : null;
    const preview = await lima.preview(base, url, login);
    return { kind: 'model', base, url, preview, existing: item.project, defaults: await importDefaults.getValue() };
  } catch (e) {
    return failed(base, url, e);
  }
}

async function bootCollection(base: string, url: string, item: LookupItem): Promise<Boot> {
  const saved = (await jobs.getValue())[`collection:${url}`];
  if (saved) {
    try {
      await lima.collectionJob(base, saved);
      return { kind: 'collection-job', base, url, jobId: saved };
    } catch {
      await forget(`collection:${url}`);
    }
  }
  if (item.collection) return { kind: 'collection-imported', base, collectionId: item.collection.id, name: item.collection.name };
  try {
    const login = item.source === 'makerworld' ? { source: 'makerworld', token: await LOGIN_SITES.makerworld!.token() } : null;
    return { kind: 'collection', base, url, preview: await lima.collectionPreview(base, url, login) };
  } catch (e) {
    return failed(base, url, e);
  }
}

/** A failed preview: a credentials problem gets its own screen, anything else the error. */
function failed(base: string, url: string, e: unknown): Boot {
  const problem = authProblem(e);
  if (problem) return { kind: 'auth', base, problem };
  return { kind: 'failed', base, url, error: e instanceof LimaError ? e : new LimaError('unknown', String(e)) };
}

async function forget(url: string) {
  const all = await jobs.getValue();
  delete all[url];
  await jobs.setValue(all);
}

export function App() {
  const [state, setState] = useState<Boot>({ kind: 'loading' });
  const [pasted, setPasted] = useState('');

  const run = useCallback(
    (pageUrl?: string) =>
      boot(pageUrl).then(setState, (e) =>
        setState({ kind: 'failed', base: '', url: pageUrl ?? '', error: e instanceof LimaError ? e : new LimaError('unknown', String(e)) }),
      ),
    [],
  );
  /** Shows the spinner again, then boots: used by every "Try again" and "Preview" button. */
  const load = useCallback(
    (pageUrl?: string) => {
      setState({ kind: 'loading' });
      void run(pageUrl);
    },
    [run],
  );
  // The state starts as `loading`, so the first boot does not need to set it.
  useEffect(() => {
    void run();
  }, [run]);

  const host = 'base' in state ? state.base : null;
  const options = () => void browser.runtime.openOptionsPage();

  switch (state.kind) {
    case 'loading':
      return (
        <Shell>
          <Spinner />
        </Shell>
      );
    case 'setup':
      return (
        <Shell>
          <Banner title="Connect to your Lima" actions={<button className="btn sm primary" onClick={options}>Open options</button>}>
            Enter the address you open Lima at. Nothing leaves your network.
          </Banner>
        </Shell>
      );
    case 'noaccess':
      return (
        <Shell host={host} ok={false}>
          <Banner tone="warn" title="The browser needs your OK" actions={<button className="btn sm primary" onClick={options}>Open options</button>}>
            Allow this extension to talk to {state.base}.
          </Banner>
        </Shell>
      );
    case 'unreachable':
      return (
        <Shell host={host} ok={false}>
          <Banner
            tone="err"
            title="Lima isn't answering"
            actions={
              <>
                <button className="btn sm primary" onClick={() => load()}>Try again</button>
                <button className="btn sm" onClick={options}>Open options</button>
              </>
            }
          >
            Couldn't connect to {state.base}. Is the server running and are you on the same network?
          </Banner>
        </Shell>
      );
    case 'outdated':
      return (
        <Shell host={host} ok={false}>
          <Banner tone="warn" title="Update your Lima server">
            This version of the extension needs a newer Lima ({state.missing.join(', ')}).
          </Banner>
        </Shell>
      );
    case 'auth':
      return (
        <Shell host={host} ok={false}>
          <Banner
            tone={state.problem.kind === 'missing' ? 'info' : 'warn'}
            title={state.problem.title}
            actions={
              <>
                <button className="btn sm primary" onClick={options}>Open options</button>
                <button className="btn sm" onClick={() => openTab(`${state.base}/profile`)}>{state.problem.kind === 'forbidden' ? 'Open Lima' : 'Open your Lima profile'}</button>
                <button className="btn sm" onClick={() => load()}>Try again</button>
              </>
            }
          >
            {state.problem.message}
          </Banner>
        </Shell>
      );
    case 'unsupported':
      return (
        <Shell host={host}>
          <Banner title="Nothing to import on this page">Open a model on Printables, MakerWorld or Thingiverse.</Banner>
          <div className="field">
            <label htmlFor="pasted">Or paste a model link</label>
            <div className="inline">
              <input id="pasted" type="text" placeholder="https://www.printables.com/model/…" value={pasted} onChange={(e) => setPasted(e.target.value)} />
              <button className="btn" disabled={!pasted.trim()} onClick={() => load(pasted.trim())}>Preview</button>
            </div>
          </div>
          <button className="btn block" onClick={() => openTab(state.base)}>Open Lima</button>
        </Shell>
      );
    case 'collection':
      return (
        <CollectionView
          base={state.base}
          url={state.url}
          preview={state.preview}
          onStarted={async (jobId) => {
            const all = await jobs.getValue();
            await jobs.setValue({ ...all, [`collection:${state.url}`]: jobId });
            setState({ kind: 'collection-job', base: state.base, url: state.url, jobId });
          }}
        />
      );
    case 'collection-imported':
      return (
        <Shell host={host}>
          <Banner tone="ok" title="This collection is in your library">Imported as “{state.name}”.</Banner>
          <button className="btn primary block" onClick={() => openTab(collectionUrl(state.base, state.collectionId))}>Open collection</button>
        </Shell>
      );
    case 'collection-job':
      return (
        <CollectionJobView
          base={state.base}
          jobId={state.jobId}
          onSettled={() => void forget(`collection:${state.url}`)}
          onClose={async () => {
            await forget(`collection:${state.url}`);
            window.close();
          }}
        />
      );
    case 'failed':
      return (
        <Shell host={host}>
          <Banner
            tone="err"
            title={failureTitle(state.error)}
            actions={
              <>
                <button className="btn sm primary" onClick={() => load()}>Try again</button>
                {state.error.code === 'makerworld_captcha' && state.url && <button className="btn sm" onClick={() => openTab(state.url)}>Show the page</button>}
              </>
            }
          >
            {state.error.message}
          </Banner>
        </Shell>
      );
    case 'job':
      return (
        <JobView
          base={state.base}
          jobId={state.jobId}
          pageUrl={state.url}
          onSettled={() => void forget(state.url)}
          onClose={async () => {
            await forget(state.url);
            window.close();
          }}
          onRestart={(jobId) => {
            void jobs.getValue().then((all) => jobs.setValue({ ...all, [state.url]: jobId }));
            setState({ ...state, jobId });
          }}
        />
      );
    case 'model':
      return (
        <ModelView
          base={state.base}
          url={state.url}
          preview={state.preview}
          existing={state.existing ?? null}
          defaults={state.defaults ?? DEFAULT_IMPORT}
          onStarted={async (jobId) => {
            const all = await jobs.getValue();
            await jobs.setValue({ ...all, [state.url]: jobId });
            setState({ kind: 'job', base: state.base, jobId, url: state.url });
          }}
        />
      );
  }
}

function failureTitle(e: LimaError): string {
  switch (e.code) {
    case 'makerworld_captcha':
      return 'MakerWorld wants a captcha';
    case 'model_not_found':
      return 'No model at that link';
    case 'thingiverse_token_missing':
    case 'thingiverse_token_rejected':
      return 'Thingiverse needs a token on your server';
    default:
      return "Couldn't read this model";
  }
}
