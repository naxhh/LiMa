/** Shared by the flows: unique names, tiny fixtures, and API calls that seed data quickly. */
import { randomBytes } from "node:crypto";
import { expect, request, type APIRequestContext, type Page, type TestInfo } from "@playwright/test";

/** A short random suffix, so flows can run in parallel and against a server that keeps its data. */
export const uid = () => randomBytes(3).toString("hex");

/** A 16x16 red PNG. */
export const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR42mO4o6FBEmIY1TCqYfhqAAAyBCwQhCQ/2gAAAABJRU5ErkJggg==",
  "base64",
);

/** A tetrahedron as ASCII STL. */
export const STL = Buffer.from(
  [
    "solid tetra",
    "facet normal 0 0 -1", "outer loop", "vertex 0 0 0", "vertex 0 10 0", "vertex 10 0 0", "endloop", "endfacet",
    "facet normal 0 -1 0", "outer loop", "vertex 0 0 0", "vertex 10 0 0", "vertex 0 0 10", "endloop", "endfacet",
    "facet normal -1 0 0", "outer loop", "vertex 0 0 0", "vertex 0 0 10", "vertex 0 10 0", "endloop", "endfacet",
    "facet normal 1 1 1", "outer loop", "vertex 10 0 0", "vertex 0 10 0", "vertex 0 0 10", "endloop", "endfacet",
    "endsolid tetra",
    "",
  ].join("\n"),
);

export const pngFile = (name = "cover.png") => ({ name, mimeType: "image/png", buffer: PNG });
export const stlFile = (name = "model.stl") => ({ name, mimeType: "model/stl", buffer: STL });

/** An API client with the admin's session. The server wants an Origin on writes, like a browser sends. */
export async function adminApi(testInfo: TestInfo): Promise<Api> {
  const baseURL = testInfo.project.use.baseURL!;
  const ctx = await request.newContext({
    baseURL,
    storageState: "flows/.auth/admin.json",
    extraHTTPHeaders: { Origin: new URL(baseURL).origin },
  });
  return new Api(ctx);
}

export class Api {
  readonly ctx: APIRequestContext;

  constructor(ctx: APIRequestContext) {
    this.ctx = ctx;
  }

  private async json<T>(res: Awaited<ReturnType<APIRequestContext["get"]>>): Promise<T> {
    if (!res.ok()) throw new Error(`${res.url()} answered ${res.status()}: ${await res.text()}`);
    return (await res.json()) as T;
  }

  /** Creates a project, optionally with files uploaded through tus and tags. Returns its id. */
  async project(name: string, opts: { files?: { name: string; buffer: Buffer }[]; tags?: string[] } = {}): Promise<string> {
    const { id } = await this.json<{ id: string }>(await this.ctx.post("/api/projects", { data: { name, tags: opts.tags ?? [] } }));
    if (opts.files?.length) {
      const bundle = await this.json<{ id: string }>(await this.ctx.post("/api/bundles/new"));
      for (const file of opts.files) await this.tus(bundle.id, file);
      const res = await this.ctx.post(`/api/projects/${id}/import`, { data: { bundle_id: bundle.id } });
      if (!res.ok()) throw new Error(`import answered ${res.status()}: ${await res.text()}`);
    }
    return id;
  }

  private async tus(bundleId: string, file: { name: string; buffer: Buffer }) {
    const b64 = (s: string) => Buffer.from(s).toString("base64");
    const created = await this.ctx.post("/api/uploads", {
      headers: {
        "Tus-Resumable": "1.0.0",
        "Upload-Length": String(file.buffer.length),
        "Upload-Metadata": `bundle_id ${b64(bundleId)},filename ${b64(file.name)}`,
      },
    });
    if (created.status() !== 201) throw new Error(`tus create answered ${created.status()}`);
    const patched = await this.ctx.patch(created.headers()["location"], {
      headers: { "Tus-Resumable": "1.0.0", "Content-Type": "application/offset+octet-stream", "Upload-Offset": "0" },
      data: file.buffer,
    });
    if (patched.status() !== 204) throw new Error(`tus patch answered ${patched.status()}`);
  }

  async collection(name: string): Promise<string> {
    return (await this.json<{ id: string }>(await this.ctx.post("/api/collections", { data: { name } }))).id;
  }

  /** A member with a temporary password that must be changed at the first sign in. */
  async user(username: string): Promise<{ username: string; password: string }> {
    const res = await this.json<{ temporary_password: string }>(await this.ctx.post("/api/users", { data: { username, role: "member" } }));
    return { username, password: res.temporary_password };
  }

  async dispose() {
    await this.ctx.dispose();
  }
}

/** A project's tile in a project grid (not its quick-action buttons, which are links too). */
export const projectCard = (page: Page, name: string) =>
  page.locator('a[href^="/projects/"]').filter({ has: page.getByRole("heading", { name, level: 2 }) });

/** Opens the library with a search that finds only this run's projects. */
export const searchUrl = (query: string) => `/?query=${encodeURIComponent(query)}`;

/**
 * Passes once the canvas shows something other than one flat colour. Reads the element's
 * screenshot, because a WebGL canvas that is not preserving its buffer reads back blank.
 */
export async function expectPainted(page: Page, canvas = page.locator("canvas").first()) {
  await expect
    .poll(
      async () => {
        const png = await canvas.screenshot();
        return page.evaluate(async (b64) => {
          const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
          const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
          const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d")!;
          ctx.drawImage(bitmap, 0, 0);
          const { data } = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
          const counts = new Map<number, number>();
          for (let i = 0; i < data.length; i += 4) {
            const key = (data[i] << 16) | (data[i + 1] << 8) | data[i + 2];
            counts.set(key, (counts.get(key) ?? 0) + 1);
          }
          const pixels = data.length / 4;
          const flat = Math.max(...counts.values());
          // The share of pixels that are not the dominant (background) colour.
          return Math.round(((pixels - flat) / pixels) * 1000) / 1000;
        }, png.toString("base64"));
      },
      { message: "the 3D viewer canvas stays blank", timeout: 30_000 },
    )
    .toBeGreaterThan(0.01);
}
