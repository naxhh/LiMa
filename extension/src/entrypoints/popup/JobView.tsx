import { useEffect, useState } from 'react';
import { type Job, LimaError, lima, projectUrl } from '../../lib/lima';
import { Banner, Shell, openTab } from '../../ui/components';

interface Props {
  base: string;
  jobId: string;
  pageUrl: string;
  onClose: () => void | Promise<void>;
  /** The job ended (done or failed) and its result is on screen: no need to bring it back next time. */
  onSettled: () => void;
  /** A duplicate import was resumed: the same job runs again. */
  onRestart: (jobId: string) => void;
}

export function JobView({ base, jobId, pageUrl, onClose, onSettled, onRestart }: Props) {
  const [job, setJob] = useState<Job | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const j = await lima.job(base, jobId);
        if (stop) return;
        setJob(j);
        setError(null);
        if (j.status === 'downloading' || j.status === 'importing') timer = setTimeout(() => void poll(), 1000);
      } catch (e) {
        if (stop) return;
        setError(e instanceof LimaError ? e.message : String(e));
        timer = setTimeout(() => void poll(), 3000);
      }
    };
    void poll();
    return () => {
      stop = true;
      clearTimeout(timer);
    };
  }, [base, jobId]);

  const ended = job?.status === 'complete' || job?.status === 'failed';
  useEffect(() => {
    if (ended) onSettled();
  }, [ended, onSettled]);

  async function resume(updateProjectId?: string) {
    setBusy(true);
    try {
      const started = await lima.startImport(base, { url: pageUrl, resume_job_id: jobId, update_project_id: updateProjectId });
      onRestart(started.job_id);
    } catch (e) {
      setError(e instanceof LimaError ? e.message : String(e));
      setBusy(false);
    }
  }

  async function discard() {
    setBusy(true);
    try {
      await lima.discardJob(base, jobId);
    } catch {
      // Gone already; nothing to clean up.
    }
    await onClose();
  }

  if (!job) {
    return (
      <Shell host={base} ok={!error}>
        {error ? <Banner tone="err" title="Lost track of the import">{error}</Banner> : <div className="spinner" role="status" aria-label="Loading" />}
      </Shell>
    );
  }

  if (job.status === 'complete') {
    return (
      <Shell
        host={base}
        footer={
          <>
            <div className="sum" />
            <button className="btn" onClick={() => void onClose()}>Close</button>
            <button className="btn primary" onClick={() => openTab(projectUrl(base, job.project_id))}>Open in Lima</button>
          </>
        }
      >
        <Banner tone="ok" title="Added to your library">Import finished.</Banner>
        {job.warnings.length > 0 && (
          <Banner tone="warn" title={`${job.warnings.length} ${job.warnings.length === 1 ? 'file was' : 'files were'} skipped`}>
            {job.warnings.join(' · ')}
          </Banner>
        )}
      </Shell>
    );
  }

  if (job.status === 'failed') {
    const captcha = job.error_code === 'makerworld_captcha';
    return (
      <Shell host={base}>
        <Banner
          tone="err"
          title={captcha ? 'MakerWorld wants a captcha' : job.error_code === 'bambu_login_required' ? 'Bambu login needed' : job.error_code === 'printables_login_required' ? 'Printables login needed' : 'The import failed'}
          actions={
            <>
              {captcha && <button className="btn sm" onClick={() => openTab(pageUrl)}>Show the page</button>}
              <button className="btn sm primary" onClick={() => void onClose()}>Close</button>
            </>
          }
        >
          {job.error ?? 'Nothing was imported.'}
        </Banner>
        <p className="note">Nothing was added to your library.</p>
      </Shell>
    );
  }

  if (job.status === 'duplicate' && job.duplicate) {
    const dup = job.duplicate;
    return (
      <Shell host={base}>
        {error && <Banner tone="err" title="Couldn't continue">{error}</Banner>}
        <Banner tone="warn" title="These files are already in your library">
          “{dup.name}” has the same files. Importing again would create a second copy.
        </Banner>
        <div className="stack">
          <button className="btn primary block" disabled={busy} onClick={() => void resume(dup.project_id)}>Update existing project</button>
          <div className="row">
            <button className="btn" onClick={() => openTab(projectUrl(base, dup.project_id))}>Open in Lima</button>
            <button className="btn" disabled={busy} onClick={() => void resume()}>Import anyway</button>
          </div>
          <button className="btn block" disabled={busy} onClick={() => void discard()}>Discard</button>
        </div>
      </Shell>
    );
  }

  const pct = job.total ? Math.min(100, Math.round((job.done / job.total) * 100)) : 0;
  return (
    <Shell host={base} footer={<><div className="sum">Runs on your Lima server, so you can close this.</div></>}>
      <div className="stack">
        <div className="progress" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}><i style={{ width: `${pct}%` }} /></div>
        <div className="now">
          <span>{job.status === 'importing' ? 'Adding to library…' : (job.current ?? 'Starting…')}</span>
          <span>{job.done} / {job.total}</span>
        </div>
      </div>
      {error && <Banner tone="warn" title="Can't reach Lima right now">Still trying. {error}</Banner>}
    </Shell>
  );
}
