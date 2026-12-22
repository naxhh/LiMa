/**
 * Signs in as the admin once and saves the session for every flow.
 *
 * A fresh server makes the admin change the first password (`LIMA_ADMIN_PASSWORD` of the server)
 * before anything else works. This changes it to `LIMA_ADMIN_NEW_PASSWORD` the first time, and
 * every later run (the server keeps its data) signs in with that one.
 */
import { mkdirSync } from "node:fs";
import { request, type FullConfig } from "@playwright/test";

export const AUTH_FILE = "flows/.auth/admin.json";

export default async function globalSetup(config: FullConfig) {
  const baseURL = process.env.LIMA_URL ?? config.projects[0].use.baseURL ?? "http://127.0.0.1:6767";
  const username = process.env.LIMA_ADMIN_USER ?? "admin";
  const first = process.env.LIMA_ADMIN_PASSWORD;
  const changed = process.env.LIMA_ADMIN_NEW_PASSWORD ?? "flows-admin-password-2";
  if (!first) throw new Error("Set LIMA_ADMIN_PASSWORD (the admin password of the server under test)");

  const ctx = await request.newContext({ baseURL, extraHTTPHeaders: { Origin: new URL(baseURL).origin } });
  const login = (password: string) => ctx.post("/api/auth/login", { data: { username, password } });

  let res = await login(first);
  if (res.ok() && (await res.json()).must_change_password) {
    const change = await ctx.post("/api/auth/change-password", { data: { current_password: first, new_password: changed } });
    if (!change.ok()) throw new Error(`Could not change the admin password: ${change.status()} ${await change.text()}`);
  } else if (!res.ok()) {
    res = await login(changed);
  }
  if (!res.ok()) throw new Error(`Cannot sign in as ${username} at ${baseURL}: ${res.status()} ${await res.text()}`);

  mkdirSync("flows/.auth", { recursive: true });
  await ctx.storageState({ path: AUTH_FILE });
  await ctx.dispose();
}
