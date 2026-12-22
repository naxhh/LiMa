import type { AuthProblem } from './lima';

/** Messages from the in-page button and the popup to the background script. */

export type PageStatus =
  | { state: 'unconfigured' }
  | { state: 'unreachable' }
  /** Lima wants an API token, or refuses the one saved or the account's role. */
  | { state: 'auth'; problem: AuthProblem }
  | { state: 'other' }
  | { state: 'model'; base: string; project: { id: string; name: string } | null };

export type QuickResult =
  | { kind: 'started'; jobId: string; name: string }
  | { kind: 'exists'; project: { id: string; name: string } }
  | { kind: 'error'; code: string; message: string };

export type JobStatus = { status: string; done: number; total: number; projectId: string; error?: string | null };

export type Message =
  | { type: 'page-status'; url: string }
  | { type: 'quick-import'; url: string }
  | { type: 'job'; jobId: string }
  | { type: 'open-project'; projectId: string }
  | { type: 'open-options' }
  /** The popup started a job: follow it and notify when it ends. */
  | { type: 'track'; jobId: string; name: string };
