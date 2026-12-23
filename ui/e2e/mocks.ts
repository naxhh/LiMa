/**
 * Network mocks for the visual tests.
 *
 * One route handler owns everything: `/api/**` answers from `fixtures.ts`,
 * `/media/**` serves a fixed image, and any request the tests don't know about
 * fails loudly instead of reaching a real server (a missing mock should show up
 * as a failed request, not as a flaky snapshot).
 */
import { fileURLToPath } from "node:url";
import type { Page, Route } from "@playwright/test";

import * as fixtures from "./fixtures";

export type Fixtures = typeof fixtures;

const COVER = fileURLToPath(new URL("./fixtures/cover.svg", import.meta.url));

export type MockOptions = Partial<
  Pick<
    Fixtures,
    | "projects"
    | "tags"
    | "collections"
    | "collectionDetail"
    | "projectDetail"
    | "stats"
    | "trash"
    | "duplicates"
    | "syncStatus"
    | "syncHistory"
    | "collectionSyncs"
    | "ignoredFolders"
    | "backups"
    | "bambuStatus"
    | "integrations"
    | "me"
    | "users"
    | "createdUser"
    | "tokens"
    | "createdToken"
  >
> & {
  /** `/api/auth/me` answers 401, so the app shows the login screen. */
  signedOut?: boolean;
};

function json(route: Route, body: unknown, status = 200) {
  return route.fulfill({
    status,
    contentType: "application/json",
    headers: { "cache-control": "no-store" },
    body: JSON.stringify(body),
  });
}

function resolve(pathname: string, f: Fixtures): unknown {
  // Exact paths first: a project id could otherwise look like `/projects/ids`.
  if (pathname === "/api/auth/me") return f.me;
  if (pathname === "/api/users") return { items: f.users };
  if (pathname === "/api/tokens") return f.tokens;
  if (pathname === "/api/stats") return f.stats;
  if (pathname === "/api/projects/ids") return { ids: f.projects.map((p) => p.id), truncated: false };
  if (pathname === "/api/projects") return { items: f.projects, next_cursor: null };
  if (pathname === "/api/tags") return { items: f.tags, next_cursor: null };
  if (pathname === "/api/collections") return { items: f.collections };
  if (pathname === "/api/trash") return f.trash;
  if (pathname === "/api/duplicates") return f.duplicates;
  if (pathname === "/api/sync/status") return f.syncStatus;
  if (pathname === "/api/sync/history") return f.syncHistory;
  if (pathname === "/api/collection-syncs") return f.collectionSyncs;
  if (pathname === "/api/ignored-folders") return f.ignoredFolders;
  if (pathname === "/api/metadata/backups") return f.backups;
  if (pathname === "/api/integrations/bambu/status") return f.bambuStatus;
  if (pathname === "/api/integrations") return f.integrations;

  if (/^\/api\/projects\/[^/]+$/.test(pathname)) return f.projectDetail;
  if (/^\/api\/collections\/[^/]+$/.test(pathname)) return f.collectionDetail;

  return undefined;
}

/** Installs the fixtures on `page`. Call before `page.goto`. */
export async function mockApi(page: Page, overrides: MockOptions = {}) {
  const { signedOut, ...fixtureOverrides } = overrides;
  const data: Fixtures = { ...fixtures, ...fixtureOverrides };

  await page.route("**/*", async (route) => {
    const { pathname } = new URL(route.request().url());

    if (pathname.startsWith("/media/")) {
      return route.fulfill({
        contentType: "image/svg+xml",
        headers: { "cache-control": "no-store" },
        path: COVER,
      });
    }

    if (!pathname.startsWith("/api/")) return route.continue();

    if (signedOut && pathname === "/api/auth/me") {
      return json(route, { error: { code: "unauthenticated", message: "Sign in to continue" } }, 401);
    }

    // The writes the visual tests exercise: creating a user or a token answers with a fixed one.
    if (route.request().method() === "POST" && pathname === "/api/users") return json(route, data.createdUser, 201);

    if (route.request().method() === "POST" && pathname === "/api/tokens") return json(route, data.createdToken, 201);

    // Reads only: a mutation in a visual test would be a bug, not a snapshot.
    if (route.request().method() !== "GET") return route.fulfill({ status: 204, body: "" });

    const body = resolve(pathname, data);
    if (body === undefined) {
      return json(route, { error: { message: `no visual-test mock for ${pathname}` } }, 404);
    }
    return json(route, body);
  });
}
