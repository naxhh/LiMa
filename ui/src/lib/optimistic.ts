/**
 * Optimistic updates: change the cached data right away, send the request in the
 * background (queued per project), and roll back with an error toast if it fails.
 */
import type { InfiniteData, Query, QueryClient, QueryKey } from "@tanstack/react-query";
import { toast } from "sonner";

import { filtersByMembership } from "@/lib/search-syntax";
import { apiErrorMessage } from "@/lib/tags";

/** Fields every cached project shape has (list items, detail, collection pages). */
export type ProjectLike = {
  id: string;
  name: string;
  description: string;
  main_image_id?: string | null;
  tags: { id: string; name: string; color: string }[];
  collections: { id: string; name: string }[];
  is_favourite: boolean;
};

type Page = { items: ProjectLike[] };
type WithProjects = { projects: ProjectLike[] };

/** Cache keys that hold projects in some form. */
export const PROJECT_CACHE_KEYS: QueryKey[] = [["project"], ["projects"], ["collection"]];

export type Snapshot = Array<[QueryKey, unknown]>;

/** Stops in-flight refetches (so they can't overwrite the optimistic data) and copies the current data. */
export async function takeSnapshot(qc: QueryClient, keys: QueryKey[]): Promise<Snapshot> {
  const reloading = keys.flatMap((queryKey) => qc.getQueryCache().findAll({ queryKey, predicate: isReloading }));
  await Promise.all(keys.map((queryKey) => qc.cancelQueries({ queryKey })));
  // Remember that they still need the refetch we just stopped.
  for (const q of reloading) q.invalidate();
  return keys.flatMap((queryKey) => qc.getQueriesData({ queryKey }));
}

export function restoreSnapshot(qc: QueryClient, snapshot: Snapshot) {
  for (const [key, data] of snapshot) qc.setQueryData(key, data);
}

/** The query's last fetch was "load the next page", which doesn't read the loaded pages again. */
const wasNextPage = (q: Query) => !!q.state.fetchMeta?.fetchMore;

const isReloading = (q: Query) => q.state.fetchStatus !== "idle" && !wasNextPage(q);

/**
 * Whether a library list has to be fetched again after a change to stars or collections.
 * Usually not: the cards are already patched and the change doesn't reorder them.
 */
function listNeedsRefetch(q: Query, startedAt: number): boolean {
  const { query } = (q.queryKey[1] ?? {}) as { query?: string };
  return (
    q.state.isInvalidated || // an earlier change still needs it
    filtersByMembership(query ?? "") ||
    // A reload during the request may have read the old value.
    isReloading(q) ||
    (q.state.dataUpdatedAt > startedAt && !wasNextPage(q))
  );
}

function isInfinitePages(d: unknown): d is InfiniteData<Page> {
  return !!d && typeof d === "object" && Array.isArray((d as InfiniteData<Page>).pages);
}

function hasProjects(d: unknown): d is WithProjects {
  return !!d && typeof d === "object" && Array.isArray((d as WithProjects).projects);
}

/**
 * Applies `fn` to every cached copy of projects (all of them, or those matching
 * `projectId`). Returning `null` from `fn` removes the project from lists.
 */
export function patchProjects(
  qc: QueryClient,
  fn: <T extends ProjectLike>(p: T) => T | null,
  projectId?: string,
) {
  const touch = <T extends ProjectLike>(p: T): T | null => (projectId && p.id !== projectId ? p : fn(p));
  const mapList = <T extends ProjectLike>(list: T[]) => list.flatMap((p) => {
    const next = touch(p);
    return next ? [next] : [];
  });

  if (projectId) {
    qc.setQueryData<ProjectLike>(["project", projectId], (d) => (d ? (fn(d) ?? d) : d));
  } else {
    for (const [key, d] of qc.getQueriesData<ProjectLike>({ queryKey: ["project"] })) {
      if (d && typeof d === "object" && "id" in d) qc.setQueryData(key, fn(d) ?? d);
    }
  }
  for (const q of qc.getQueryCache().findAll({ queryKey: ["projects"] })) {
    const { data: d, dataUpdatedAt, isInvalidated } = q.state;
    if (!isInfinitePages(d)) continue;
    const pages = d.pages.map((pg) => ({ ...pg, items: mapList(pg.items) }));
    // Patching isn't fetching: keep the list's age, and its pending refetch if it has one.
    qc.setQueryData(q.queryKey, { ...d, pages }, { updatedAt: dataUpdatedAt });
    if (isInvalidated) q.invalidate();
  }
  qc.setQueriesData<unknown>({ queryKey: ["collection"] }, (d: unknown) => {
    if (!hasProjects(d)) return d;
    const projects = mapList(d.projects);
    const removed = d.projects.length - projects.length;
    const count = (d as { project_count?: number }).project_count;
    return { ...d, projects, ...(removed && typeof count === "number" ? { project_count: count - removed } : {}) };
  });
}

/** Shows a failed background change. */
export function notifyFailure(title: string, err: unknown) {
  toast.error(title, { description: `${apiErrorMessage(err)}. The change was undone.` });
}

/**
 * Builds `useMutation` callbacks for an optimistic change:
 * snapshot `keys` → `apply(vars)` → request → on error restore + toast → refresh `invalidate`.
 * Refreshing waits until no other queued change for the same `mutationKey` is pending,
 * so a refetch can't briefly undo a later optimistic change.
 * `membershipOnly` is for stars and collections: library lists are refetched only if they need it.
 */
export function optimisticHandlers<TVars>(
  qc: QueryClient,
  opts: {
    mutationKey: QueryKey;
    keys?: QueryKey[];
    apply: (vars: TVars) => void;
    errorTitle: string | ((vars: TVars) => string);
    invalidate: QueryKey[];
    membershipOnly?: boolean;
  },
) {
  const keys = opts.keys ?? PROJECT_CACHE_KEYS;
  return {
    mutationKey: opts.mutationKey,
    // Same scope = run one at a time, in order (TanStack Query queues them).
    scope: { id: JSON.stringify(opts.mutationKey) },
    onMutate: async (vars: TVars) => {
      const snapshot = await takeSnapshot(qc, keys);
      const startedAt = Date.now();
      opts.apply(vars);
      return { snapshot, startedAt };
    },
    onError: (err: unknown, vars: TVars, ctx: { snapshot: Snapshot } | undefined) => {
      if (ctx) restoreSnapshot(qc, ctx.snapshot);
      notifyFailure(typeof opts.errorTitle === "function" ? opts.errorTitle(vars) : opts.errorTitle, err);
    },
    onSettled: async (_data: unknown, err: unknown, _vars: TVars, ctx: { startedAt: number } | undefined) => {
      // This mutation still counts as pending while onSettled runs.
      const moreQueued = qc.isMutating({ mutationKey: opts.mutationKey }) > 1;
      const keepLists = opts.membershipOnly && !err && ctx;
      await Promise.all(
        opts.invalidate.map((queryKey) =>
          qc.invalidateQueries({
            queryKey,
            // With more queued, only mark it: the last change does the refetch.
            refetchType: moreQueued ? "none" : "active",
            predicate: (q) => !keepLists || q.queryKey[0] !== "projects" || listNeedsRefetch(q, ctx.startedAt),
          }),
        ),
      );
    },
  };
}
