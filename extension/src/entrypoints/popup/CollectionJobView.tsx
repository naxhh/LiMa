import { useEffect, useState } from 'react';
import { type CollectionJob, LimaError, collectionUrl, lima } from '../../lib/lima';
import { Banner, Shell, openTab } from '../../ui/components';

export function CollectionJobView({ base, jobId, onClose, onSettled }: { base: string; jobId: string; onClose: () => void | Promise<void>; onSettled: () => void }) {
  const [job, setJob] = useState<CollectionJob | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const j = await lima.collectionJob(base, jobId);
        if (stop) return;
        setJob(j);
        setError(null);
        if (j.status === 'running') timer = setTimeout(() => void poll(), 1000);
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

  const ended = job !== null && job.status !== 'running';
  useEffect(() => {
    if (ended) onSettled();
  }, [ended, onSettled]);

  if (!job) {
    return (
      <Shell host={base} ok={!error}>
        {error ? <Banner tone="err" title="Lost track of the import">{error}</Banner> : <div className="spinner" role="status" aria-label="Loading" />}
      </Shell>
    );
  }

  if (job.status === 'running') {
    const pct = job.total ? Math.min(100, Math.round((job.done / job.total) * 100)) : 0;
    return (
      <Shell host={base} footer={<div className="sum">Runs on your Lima server, so you can close this.</div>}>
        <div className="stack">
          <div className="progress" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}><i style={{ width: `${pct}%` }} /></div>
          <div className="now">
            <span>{job.current ?? 'Starting…'}</span>
            <span>{job.done} / {job.total}</span>
          </div>
        </div>
        {error && <Banner tone="warn" title="Can't reach Lima right now">Still trying. {error}</Banner>}
      </Shell>
    );
  }

  const open = collectionUrl(base, job.collection_id);
  const summary = [`${job.imported} imported`, job.linked ? `${job.linked} already in Lima` : '', job.failed.length ? `${job.failed.length} failed` : ''].filter(Boolean).join(' · ');
  return (
    <Shell
      host={base}
      footer={
        <>
          <div className="sum" />
          <button className={`btn ${job.collection_removed ? 'primary' : ''}`} onClick={() => void onClose()}>Close</button>
          {!job.collection_removed && <button className="btn primary" onClick={() => openTab(open)}>Open collection</button>}
        </>
      }
    >
      {job.collection_removed ? (
        <Banner tone="err" title="Nothing was imported">
          {job.error ?? 'None of the models could be imported.'} The empty collection was removed.
        </Banner>
      ) : job.status === 'complete' ? (
        <Banner tone={job.failed.length ? 'warn' : 'ok'} title="Collection imported">{summary}.</Banner>
      ) : (
        <Banner tone="err" title={job.error_code === 'bambu_login_required' ? 'Bambu login needed' : 'The import stopped'}>
          {job.error ?? 'Something went wrong.'} {summary}.
        </Banner>
      )}
      {job.failed.length > 0 && (
        <Banner tone="warn" title="Some models couldn't be imported">
          {job.failed.slice(0, 5).map((f) => `${f.name}: ${f.error}`).join(' · ')}
          {job.failed.length > 5 ? ` · and ${job.failed.length - 5} more` : ''}
        </Banner>
      )}
    </Shell>
  );
}
