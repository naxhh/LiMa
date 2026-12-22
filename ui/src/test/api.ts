import { vi } from "vitest";

export type ApiCall = { method: string; path: string; body: unknown };
type Reply = unknown | Response | ((call: ApiCall) => unknown | Response);

/**
 * Replaces `fetch`, the only thing the UI talks to the network through. Routes are keyed
 * `"METHOD /api/path?query"` (the query is optional: `"GET /api/tags"` matches any query).
 * A reply is JSON, a ready `Response`, or a function of the call. Anything unrouted answers
 * 404 and is recorded in `unrouted`, so a test fails on a request it did not expect.
 */
export function mockApi(routes: Record<string, Reply>) {
  const calls: ApiCall[] = [];
  const unrouted: string[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, "http://localhost");
      const method = (init?.method ?? "GET").toUpperCase();
      const body = typeof init?.body === "string" ? JSON.parse(init.body) : (init?.body ?? undefined);
      const call: ApiCall = { method, path: url.pathname + url.search, body };
      calls.push(call);
      const key = [`${method} ${url.pathname}${url.search}`, `${method} ${url.pathname}`].find((k) => k in routes);
      if (!key) {
        unrouted.push(`${method} ${url.pathname}${url.search}`);
        return respond(new Response("not found", { status: 404 }), url);
      }
      const reply = routes[key];
      const out = await (typeof reply === "function" ? (reply as (c: ApiCall) => unknown)(call) : reply);
      return respond(out instanceof Response ? out : json(out), url);
    }),
  );
  return { calls, unrouted, called: (method: string, path: string) => calls.filter((c) => c.method === method && c.path.startsWith(path)) };
}

export const json = (data: unknown, status = 200) =>
  new Response(JSON.stringify(data), { status, headers: { "content-type": "application/json" } });

/** A Response built in code has no URL; the API client reads it to tell auth calls apart. */
function respond(res: Response, url: URL) {
  Object.defineProperty(res, "url", { value: url.href });
  return res;
}
