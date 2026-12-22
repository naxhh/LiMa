import { useEffect, useState } from 'react';
import { MAKERWORLD_ORIGINS, hasAccess, requestAccess } from '../../lib/browser';
import { DEFAULT_IMPORT, type ImportDefaults } from '../../lib/files';
import { LimaError, lima, missingFeatures, normalizeBase, originPattern } from '../../lib/lima';
import { importDefaults, limaBase, notifyEnabled } from '../../lib/settings';

type Status = { tone: 'ok' | 'bad'; text: string } | null;

export function Options() {
  const [address, setAddress] = useState('');
  const [status, setStatus] = useState<Status>(null);
  const [defaults, setDefaults] = useState<ImportDefaults>(DEFAULT_IMPORT);
  const [makerworld, setMakerworld] = useState<boolean | null>(null);
  const [notify, setNotify] = useState(true);

  useEffect(() => {
    void limaBase.getValue().then((base) => {
      if (base) {
        setAddress(base);
        void test(base);
      }
    });
    void importDefaults.getValue().then(setDefaults);
    void notifyEnabled.getValue().then(setNotify);
  }, []);

  async function test(base: string) {
    if (!(await hasAccess(base))) {
      setStatus({ tone: 'bad', text: 'The browser has not allowed access to this address yet. Press Save.' });
      return;
    }
    try {
      const health = await lima.health(base);
      const missing = missingFeatures(health);
      setStatus(
        missing.length
          ? { tone: 'bad', text: `Connected, but this Lima is too old for the extension (needs ${missing.join(', ')}).` }
          : { tone: 'ok', text: `Connected · Lima ${health.version}` },
      );
    } catch (e) {
      setStatus({ tone: 'bad', text: e instanceof LimaError ? e.message : String(e) });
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
    setAddress(base);
    await test(base);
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
            <button className="btn" disabled={!base} onClick={() => base && void test(base)}>Test</button>
          </div>
          {status && (
            <div className={`status ${status.tone === 'bad' ? 'bad' : ''}`} role="status">
              <span className={`dot ${status.tone === 'bad' ? 'bad' : ''}`} />
              {status.text}
            </div>
          )}
          <span className="hint">The browser asks permission for this address only.</span>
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
