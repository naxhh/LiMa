import { useEffect, useState } from 'react';
import { LOGIN_SITES, requestAccess } from '../../lib/browser';
import { type CollectionPreview, LimaError, lima } from '../../lib/lima';
import { Banner, Shell, openTab } from '../../ui/components';

interface Props {
  base: string;
  url: string;
  preview: CollectionPreview;
  onStarted: (jobId: string) => void | Promise<void>;
}

export function CollectionView({ base, url, preview, onStarted }: Props) {
  const [selected, setSelected] = useState(() => new Set(preview.models.map((m) => m.id)));
  const [keepInSync, setKeepInSync] = useState(false);
  const [token, setToken] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<LimaError | null>(null);

  const site = LOGIN_SITES[preview.source];
  const host = site ? new URL(site.home).hostname.replace('www.', '') : '';
  const needsLogin = !!site && preview.login_required && selected.size > 0;
  useEffect(() => {
    if (site && preview.login_required) void site.token().then(setToken);
  }, [site, preview.login_required]);

  const toggle = (id: string) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  async function start() {
    if (needsLogin && site) await requestAccess(site.origins);
    setBusy(true);
    setError(null);
    try {
      const login = needsLogin && site ? { source: preview.source, token: await site.token() } : null;
      const started = await lima.startCollection(base, { url, model_ids: [...selected], keep_in_sync: keepInSync }, login);
      await onStarted(started.job_id);
    } catch (e) {
      setError(e instanceof LimaError ? e : new LimaError('unknown', String(e)));
      setBusy(false);
    }
  }

  const fresh = preview.models.filter((m) => !m.project_id && selected.has(m.id)).length;
  const linked = preview.models.filter((m) => m.project_id && selected.has(m.id)).length;
  const allOn = selected.size === preview.models.length;

  return (
    <Shell
      host={base}
      footer={
        <>
          <div className="sum">
            <b>{fresh} to import</b>
            {linked ? ` · ${linked} already in Lima` : ''}
          </div>
          <button className="btn primary" disabled={busy || selected.size === 0 || (needsLogin && !token)} onClick={() => void start()}>
            {busy ? 'Starting…' : 'Import collection'}
          </button>
        </>
      }
    >
      <div className="stack">
        <h3 style={{ fontFamily: 'var(--font-display)', fontSize: 15 }}>{preview.name}</h3>
        <div className="meta">
          {[preview.author && `by ${preview.author}`, `${preview.models.length} ${preview.models.length === 1 ? 'model' : 'models'}`].filter(Boolean).join(' · ')}
        </div>
      </div>

      {error && <Banner tone="err" title={error.code === 'collection_already_imported' ? 'Already imported' : "Couldn't start the import"}>{error.message}</Banner>}
      {needsLogin && site && !token && (
        <Banner
          tone="warn"
          title={`Log in to download from ${site.name}`}
          actions={
            <>
              <button className="btn sm" onClick={() => openTab(site.home)}>Open {host}</button>
              <button className="btn sm" onClick={() => void requestAccess(site.origins).then(site.token).then(setToken)}>I've logged in</button>
            </>
          }
        >
          {site.name} only lets signed-in users download. Log in on {host} in this browser, then try again.
        </Banner>
      )}
      {preview.truncated && <Banner tone="warn" title="Only the first 1,000 models">The collection has more; the rest are left out.</Banner>}

      <div className="stack">
        <div className="label">
          <span>Models</span>
          <button type="button" onClick={() => setSelected(allOn ? new Set() : new Set(preview.models.map((m) => m.id)))}>
            {allOn ? 'Deselect all' : 'Select all'}
          </button>
        </div>
        <div className="listing list-scroll">
          {preview.models.map((m) => (
            <label className="li" key={m.id}>
              <input type="checkbox" checked={selected.has(m.id)} onChange={() => toggle(m.id)} />
              <div className="thumb">{m.cover && <img src={m.cover} alt="" loading="lazy" />}</div>
              <span title={m.name}>{m.name}</span>
              {m.project_id ? <span className="tag">In Lima</span> : <span />}
            </label>
          ))}
        </div>
      </div>

      <div className="opts">
        <label className="opt">
          <input type="checkbox" checked={keepInSync} onChange={(e) => setKeepInSync(e.target.checked)} />
          Keep in sync <small>(adds new models, trashes removed ones)</small>
        </label>
        {keepInSync && preview.source === 'makerworld' && (
          <p className="note">For MakerWorld, your login is kept on your Lima server so it can sync in the background.</p>
        )}
        {keepInSync && preview.source === 'printables' && (
          <p className="note">Printables logins are not kept, so a background sync can add new models but not download their files.</p>
        )}
      </div>
    </Shell>
  );
}
