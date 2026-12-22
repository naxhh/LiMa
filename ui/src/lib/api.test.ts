import { afterEach, describe, expect, it, vi } from "vitest";

import { mockApi, json } from "@/test/api";
import { ApiError, AUTH_INVALID_EVENT, apiGet, apiJson, apiNoBody, bundleForm } from "./api";

function listenForAuthInvalid() {
  const handler = vi.fn();
  window.addEventListener(AUTH_INVALID_EVENT, handler);
  return { handler, stop: () => window.removeEventListener(AUTH_INVALID_EVENT, handler) };
}

describe("api client", () => {
  let stop = () => {};
  afterEach(() => stop());

  it("apiGet returns the JSON body under /api", async () => {
    const api = mockApi({ "GET /api/tags": { items: [] } });
    await expect(apiGet("/tags?limit=1")).resolves.toEqual({ items: [] });
    expect(api.calls[0].path).toBe("/api/tags?limit=1");
  });

  it("a failed request throws an ApiError with the status and parsed body", async () => {
    mockApi({ "GET /api/projects/x": () => json({ error: { code: "not_found", message: "No such project" } }, 404) });
    const err = await apiGet("/projects/x").catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect(err).toMatchObject({ status: 404, body: { error: { message: "No such project" } } });
  });

  it("keeps a plain-text error body", async () => {
    mockApi({ "GET /api/x": () => new Response("boom", { status: 500 }) });
    await expect(apiGet("/x")).rejects.toMatchObject({ status: 500, body: "boom" });
  });

  it("a 401 on a normal call tells the auth gate the session is gone", async () => {
    const l = listenForAuthInvalid();
    stop = l.stop;
    mockApi({ "GET /api/tags": () => json({}, 401) });
    await expect(apiGet("/tags")).rejects.toBeInstanceOf(ApiError);
    expect(l.handler).toHaveBeenCalledTimes(1);
  });

  it("a forced password change also invalidates the session, whatever the status", async () => {
    const l = listenForAuthInvalid();
    stop = l.stop;
    mockApi({ "GET /api/tags": () => json({ error: { code: "password_change_required" } }, 403) });
    await expect(apiGet("/tags")).rejects.toBeInstanceOf(ApiError);
    expect(l.handler).toHaveBeenCalledTimes(1);
  });

  it("a 401 from the auth endpoints themselves (wrong password, me while signed out) is not news", async () => {
    const l = listenForAuthInvalid();
    stop = l.stop;
    mockApi({ "POST /api/auth/login": () => json({ error: { code: "invalid_credentials" } }, 401) });
    await expect(apiJson("POST", "/auth/login", {})).rejects.toBeInstanceOf(ApiError);
    expect(l.handler).not.toHaveBeenCalled();
  });

  it("other errors do not touch the session", async () => {
    const l = listenForAuthInvalid();
    stop = l.stop;
    mockApi({ "GET /api/tags": () => json({}, 500) });
    await expect(apiGet("/tags")).rejects.toBeInstanceOf(ApiError);
    expect(l.handler).not.toHaveBeenCalled();
  });

  it("apiJson sends a JSON body and parses a JSON reply", async () => {
    const api = mockApi({ "POST /api/tags": { id: "t1" } });
    await expect(apiJson("POST", "/tags", { name: "pla" })).resolves.toEqual({ id: "t1" });
    expect(api.calls[0]).toMatchObject({ method: "POST", body: { name: "pla" } });
  });

  it("apiJson resolves to undefined for an empty or non-JSON reply", async () => {
    mockApi({
      "POST /api/a": () => new Response(null, { status: 204 }),
      "POST /api/b": () => new Response("", { status: 200, headers: { "content-type": "application/json" } }),
    });
    await expect(apiJson("POST", "/a")).resolves.toBeUndefined();
    await expect(apiJson("POST", "/b")).resolves.toBeUndefined();
  });

  it("apiNoBody only sends a body when given one", async () => {
    const api = mockApi({ "DELETE /api/x": () => new Response(null, { status: 204 }), "PUT /api/x": () => new Response(null, { status: 204 }) });
    await apiNoBody("DELETE", "/x");
    await apiNoBody("PUT", "/x", { a: 1 });
    expect(api.calls[0].body).toBeUndefined();
    expect(api.calls[1].body).toEqual({ a: 1 });
  });
});

describe("bundleForm", () => {
  it("sends each file with its original date first, so the date is kept", () => {
    const a = new File(["a"], "a.stl", { lastModified: 1000 });
    const b = new File(["b"], "b.stl", { lastModified: 0 });
    const form = bundleForm([a, b]);
    expect(form.getAll("mtime")).toEqual(["1000"]);
    expect(form.getAll("files[]").map((f) => (f as File).name)).toEqual(["a.stl", "b.stl"]);
    expect([...form.keys()]).toEqual(["mtime", "files[]", "files[]"]);
  });
});
