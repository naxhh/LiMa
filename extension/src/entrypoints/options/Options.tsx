import { useEffect, useState } from 'react';
import { MAKERWORLD_ORIGINS, hasAccess, requestAccess } from '../../lib/browser';
import { DEFAULT_IMPORT, type ImportDefaults } from '../../lib/files';
import { LimaError, authProblem, lima, missingFeatures, normalizeBase, originPattern, requiresToken } from '../../lib/lima';
import { importDefaults, limaBase, notifyEnabled, saveToken, tokenFor } from '../../lib/settings';

type Status = { tone: 'ok' | 'warn' | 'bad'; text: string } | null;

export function Options() {
  const [address, setAddress] = useState('');
  const [token, setToken] = useState('');
  const [status, setStatus] = useState<Status>(null);
  const [defaults, setDefaults] = useState<ImportDefaults>(DEFAULT_IMPORT);
  const [makerworld, setMakerworld] = useState<boolean | null>(null);
  const [notify, setNotify] = useState(true);

  useEffect(() => {
    void limaBase.getValue().then((base) => {
      if (base) {
        setAddress(base);
        void tokenFor(base).then((saved) => {
          setToken(saved ?? '');
          void test(base, saved ?? '');
        });
      }
    });
    void importDefaults.getValue().then(setDefaults);
    void notifyEnabled.getValue().then(setNotify);
  }, []);

  /** Tests what is typed, saved or not: the address, then (on a Lima with accounts) the token. */
  async function test(base: string, apiToken: string) {
    if (!(await hasAccess(base))) {
      setStatus({ tone: 'bad', text: 'The browser has not allowed access to this address yet. Press Save.' });
      return;
    }
    try {
      const health = await lima.health(base);
      const missing = missingFeatures(health);
      if (missing.length) {
        setStatus({ tone: 'bad', text: `Connected, but this Lima is too old for the extension (needs ${missing.join(', ')}).` });
        return;
      }
      if (!requiresToken(health)) {
        setStatus({ tone: 'ok', text: `Connected · Lima ${health.version} · no sign-in needed` });
        return;
      }
      if (!apiToken) {
        setStatus({ tone: 'warn', text: `Connected to Lima ${health.version}, which has accounts: paste an API token to sign in.` });
        return;
      }
      const me = await lima.me(base, apiToken);
      setStatus(
        me.role === 'viewer'
          ? { tone: 'warn', text: `Signed in as ${me.username} (viewer) · Lima ${health.version}. Viewers can't import: ask an admin for the member role.` }
          : { tone: 'ok', text: `Connected · Lima ${health.version} · signed in as ${me.username} (${me.role})` },
      );
    } catch (e) {
      const problem = authProblem(e);
      if (problem) setStatus({ tone: 'bad', text: `${problem.title}. ${problem.message}` });
      else setStatus({ tone: 'bad', text: e instanceof LimaError ? e.message : String(e) });
    }
  }

  // The permission prompt must come from the click, so it is the first thing awaited.
  async function save() {
    const base = normalizeBase(address);
    if (!base) {
      setStatus({ tone: 'bad', text: 'Enter an address like http://lima.local:6767.' });
      return;
    }
    const granted = await requestAccess([originPattern(base)]);
    if (!granted) {
      setStatus({ tone: 'bad', text: 'Without access the extension cannot reach your Lima.' });
      return;
    }
    await limaBase.setValue(base);
    await saveToken(base, token.trim());
    setAddress(base);
    setToken(token.trim());
    await test(base, token.trim());
  }

  async function allowMakerworld() {
    setMakerworld(await requestAccess(MAKERWORLD_ORIGINS));
  }

  function setDefault(patch: Partial<ImportDefaults>) {
    const next = { ...defaults, ...patch };
    setDefaults(next);
    void importDefaults.setValue(next);
  }

  const base = normalizeBase(address);
  return (
    <main className="options">
      <h1>Lima extension</h1>
      <div className="panel">
        <div className="field">
          <label htmlFor="lima-address">Lima address</label>
          <div className="inline">
            <input id="lima-address" type="text" placeholder="http://lima.local:6767" value={address} onChange={(e) => setAddress(e.target.value)} />
            <button className="btn primary" onClick={() => void save()}>Save</button>
            <button className="btn" disabled={!base} onClick={() => base && void test(base, token.trim())}>Test connection</button>
          </div>
          {status && (
            <div className={`status ${status.tone === 'ok' ? '' : status.tone}`} role="status">
              <span className={`dot ${status.tone === 'ok' ? '' : status.tone}`} />
              {status.text}
            </div>
          )}
          <span className="hint">The browser asks permission for this address only.</span>
        </div>

        <div className="field">
          <label htmlFor="lima-token">API token</label>
          <input
            id="lima-token"
            type="password"
            autoComplete="off"
            spellCheck={false}
            placeholder="lima_…"
            value={token}
            onChange={(e) => setToken(e.target.value)}
          />
          <span className="hint">
            A Lima with accounts needs one; older Limas don't. Create it on your Profile page{base ? <> (<a href={`${base}/profile`} target="_blank" rel="noreferrer">{base.replace(/^https?:\/\//, '')}/profile</a>)</> : null}. It is kept in this browser and
            sent only to this address; press Save to keep it. What the extension can do is what your account can do: a viewer's token can't import.
          </span>
        </div>

        <hr className="sep" />

        <div className="field">
          <label>Preselected for imports</label>
          <div className="opts">
            <label className="opt"><input type="checkbox" checked={defaults.models} onChange={(e) => setDefault({ models: e.target.checked })} />Model files (STL, 3MF, STEP…)</label>
            <label className="opt"><input type="checkbox" checked={defaults.otherFiles} onChange={(e) => setDefault({ otherFiles: e.target.checked })} />G-code and other files</label>
            <label className="opt"><input type="checkbox" checked={defaults.images} onChange={(e) => setDefault({ images: e.target.checked })} />Images</label>
            <label className="opt"><input type="checkbox" checked={defaults.extractZips} onChange={(e) => setDefault({ extractZips: e.target.checked })} />Extract zip files</label>
            <label className="opt"><input type="checkbox" checked={notify} onChange={(e) => { setNotify(e.target.checked); void notifyEnabled.setValue(e.target.checked); }} />Show a notification when an import ends</label>
          </div>
        </div>

        <hr className="sep" />

        <div className="field">
          <label>What this extension can access</label>
          <div className="perm">
            <span>{base ? new URL(base).host : 'your Lima address'}</span>
            <span>Send imports to your server</span>
            <span>makerworld.com</span>
            <span>Read your login token to download</span>
            <span>printables.com, thingiverse.com</span>
            <span>Show the Send to Lima button</span>
          </div>
          <div className="inline" style={{ alignItems: 'center' }}>
            <button className="btn sm" onClick={() => void allowMakerworld()}>Allow makerworld.com access</button>
            {makerworld !== null && <span className="hint">{makerworld ? 'Allowed.' : 'Not allowed.'}</span>}
          </div>
          <span className="hint">Chrome grants the site access on install. Firefox lists it under the add-on's permissions; if the button doesn't appear, allow it there. The first MakerWorld import also asks.</span>
        </div>
      </div>
    </main>
  );
}
