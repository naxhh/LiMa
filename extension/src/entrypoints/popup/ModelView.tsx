import { useEffect, useState } from 'react';
import { browser } from 'wxt/browser';
import { LOGIN_SITES, requestAccess } from '../../lib/browser';
import { type ImportDefaults, defaultSelection, formatBytes, groupFiles, kindLabel, summarize } from '../../lib/files';
import { LimaError, type LookupItem, type Preview, lima, projectUrl, thumbUrl } from '../../lib/lima';
import type { Message } from '../../lib/messages';
import { Banner, Shell, openTab } from '../../ui/components';

type Existing = NonNullable<LookupItem['project']>;
/** `new` is a plain import; `update` writes into the project the library already has; `force` makes a second copy. */
type Mode = 'new' | 'update' | 'force';

interface Props {
  base: string;
  url: string;
  preview: Preview;
  existing: Existing | null;
  defaults: ImportDefaults;
  onStarted: (jobId: string) => void | Promise<void>;
}

export function ModelView({ base, url, preview, existing, defaults, onStarted }: Props) {
  const [mode, setMode] = useState<Mode | null>(existing ? null : 'new');
  const [files, setFiles] = useState(() => new Set(defaultSelection(preview.files, defaults)));
  const [images, setImages] = useState(defaults.images);
  const [extract, setExtract] = useState(defaults.extractZips);
  const [cover, setCover] = useState(0);
  const [token, setToken] = useState<string | null | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<LimaError | null>(null);
  const [known, setKnown] = useState<Existing | null>(existing);

  // MakerWorld and Printables only give files to signed-in users; the browser already has that login.
  const site = LOGIN_SITES[preview.source];
  const needsLogin = !!site && preview.login_required && files.size > 0;
  const hasToken = !needsLogin || !!token;

  async function refreshToken() {
    if (!site) return;
    await requestAccess(site.origins);
    setToken(await site.token());
  }
  useEffect(() => {
    if (site && preview.login_required) void site.token().then(setToken);
  }, [site, preview.login_required]);

  const model = (
    <div className="model">
      <div className="thumb">{preview.images[0] && <img src={preview.images[0].url} alt="" />}</div>
      <div>
        <h3>{preview.name}</h3>
        <div className="meta">{[preview.author, preview.license].filter(Boolean).join(' · ')}</div>
        <div className="chips">
          <span className="chip src">{sourceLabel(preview.source)}</span>
          {preview.tags.slice(0, 3).map((t) => (
            <span className="chip" key={t}>{t}</span>
          ))}
          {preview.tags.length > 3 && <span className="chip">+{preview.tags.length - 3}</span>}
        </div>
      </div>
    </div>
  );

  if (mode === null && known) {
    return (
      <Shell host={base}>
        <Banner tone="warn" title="You already have this model">Importing again would create a second copy.</Banner>
        <div className="exist">
          <div className="thumb">{known.cover_asset_id && <img src={thumbUrl(base, known.id, known.cover_asset_id)} alt="" />}</div>
          <div><b>{known.name}</b></div>
        </div>
        <div className="stack">
          <button className="btn primary block" onClick={() => setMode('update')}>Update existing project</button>
          <div className="row">
            <button className="btn" onClick={() => openTab(projectUrl(base, known.id))}>Open in Lima</button>
            <button className="btn" onClick={() => setMode('force')}>Import anyway</button>
          </div>
        </div>
        <p className="note">Update keeps your tags and collections and adds new or changed files.</p>
      </Shell>
    );
  }

  async function start() {
    // First thing in the click: Firefox only prompts for access from a user gesture.
    if (needsLogin && site) await requestAccess(site.origins);
    setBusy(true);
    setError(null);
    try {
      const login = needsLogin && site ? { source: preview.source, token: await site.token() } : null;
      const started = await lima.startImport(
        base,
        {
          url,
          file_ids: [...files],
          include_images: images,
          cover_index: images ? cover : undefined,
          extract_zips: extract,
          force: mode === 'force',
          update_project_id: mode === 'update' ? known?.id : undefined,
        },
        login,
      );
      // The background follows the job too, so closing the popup still ends in a notification.
      void browser.runtime.sendMessage({ type: 'track', jobId: started.job_id, name: preview.name } satisfies Message);
      await onStarted(started.job_id);
    } catch (e) {
      const err = e instanceof LimaError ? e : new LimaError('unknown', String(e));
      if (err.code === 'duplicate_project') {
        const d = err.details as { project_id: string; name: string; cover_asset_id: string | null } | undefined;
        if (d) {
          setKnown({ id: d.project_id, name: d.name, cover_asset_id: d.cover_asset_id });
          setMode(null);
        }
      }
      if (err.code.endsWith('_login_required')) setToken(null);
      setError(err);
      setBusy(false);
    }
  }

  const { count, bytes } = summarize(preview.files, files);
  const toggle = (id: string) =>
    setFiles((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const models = preview.files.filter((f) => f.kind === 'model').map((f) => f.id);

  return (
    <Shell
      host={base}
      footer={
        <>
          <div className="sum">
            {count ? (
              <>
                <b>{count} {count === 1 ? 'file' : 'files'}</b>{bytes ? ` · ${formatBytes(bytes)}` : ''}
              </>
            ) : (
              'No files selected, images only'
            )}
          </div>
          <button className="btn primary" disabled={busy || !hasToken} onClick={() => void start()}>
            {busy ? 'Starting…' : mode === 'update' ? 'Update project' : 'Import'}
          </button>
        </>
      }
    >
      {model}
      {error && error.code !== 'duplicate_project' && <Banner tone="err" title={errorTitle(error)}>{error.message}</Banner>}
      {needsLogin && site && !token && (
        <Banner
          tone="warn"
          title={`Log in to download from ${site.name}`}
          actions={
            <>
              <button className="btn sm" onClick={() => openTab(site.home)}>Open {new URL(site.home).hostname.replace('www.', '')}</button>
              <button className="btn sm" onClick={() => void refreshToken()}>I've logged in</button>
            </>
          }
        >
          {site.name} only lets signed-in users download. Log in on {new URL(site.home).hostname.replace('www.', '')} in this browser, then try again.
        </Banner>
      )}
      {needsLogin && site && token && <Banner tone="ok" title={`Using your ${new URL(site.home).hostname.replace('www.', '')} login`}>The token goes to your Lima server only.</Banner>}

      {preview.images.length > 0 && (
        <div className="stack">
          <div className="label">
            <span>Images ({preview.images.length})</span>
            <span style={{ textTransform: 'none', letterSpacing: 0, fontWeight: 500 }}>{images ? 'Pick the cover' : 'Not downloaded'}</span>
          </div>
          <div className="covers">
            {preview.images.map((img, i) => (
              <button key={img.url} className={`cover ${images && i === cover ? 'sel' : ''}`} aria-label={`Use image ${i + 1} as the cover`} onClick={() => { setImages(true); setCover(i); }}>
                <img src={img.url} alt="" loading="lazy" />
              </button>
            ))}
          </div>
        </div>
      )}

      {preview.files.length > 0 && (
        <div className="stack">
          <div className="label">
            <span>Files</span>
            <button type="button" onClick={() => setFiles(new Set(models))}>Models only</button>
          </div>
          <div className="files">
            {groupFiles(preview.files).map(({ group, files: list }) => (
              <div key={group ?? ''}>
                {group && <div className="grp">{group}</div>}
                {list.map((f) => (
                  <label className="file" key={f.id}>
                    <input type="checkbox" checked={files.has(f.id)} onChange={() => toggle(f.id)} />
                    <span className="n" title={f.name}>{f.name}</span>
                    <span className="s">{f.size ? formatBytes(f.size) : ''}</span>
                    <span className={`kind ${f.kind === 'model' ? 'model' : ''}`}>{kindLabel(f.kind)}</span>
                  </label>
                ))}
              </div>
            ))}
          </div>
        </div>
      )}

      <div className="opts">
        <label className="opt"><input type="checkbox" checked={images} onChange={(e) => setImages(e.target.checked)} />Download images</label>
        <label className="opt"><input type="checkbox" checked={extract} onChange={(e) => setExtract(e.target.checked)} />Extract zip files <small>(keeps folders)</small></label>
      </div>
    </Shell>
  );
}

function sourceLabel(source: string): string {
  return source === 'makerworld' ? 'MakerWorld' : source === 'thingiverse' ? 'Thingiverse' : 'Printables';
}

function errorTitle(e: LimaError): string {
  return e.code === 'bambu_login_required' ? 'Bambu login needed' : e.code === 'printables_login_required' ? 'Printables login needed' : "Couldn't start the import";
}
