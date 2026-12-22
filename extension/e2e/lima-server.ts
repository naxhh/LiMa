/**
 * `test/mock-lima.ts` behind a real HTTP port, so the extension's own `fetch` goes over a socket
 * (the background service worker's requests cannot be routed by Playwright). It listens on
 * 127.0.0.1 and has no CORS headers, like Lima: the extension's host permission is what lets the
 * call through.
 */
import { type IncomingMessage, type Server, createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { type LimaMock, type LimaMockOptions, createLimaMock } from '../test/mock-lima';

/** Every thumbnail is the same picture: the tests are about the extension, not the artwork. */
export const COVER = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96"><rect width="96" height="96" fill="#cfd8e3"/><circle cx="48" cy="42" r="20" fill="#8fa3bb"/><rect x="18" y="68" width="60" height="10" rx="5" fill="#8fa3bb"/></svg>`;

export interface RunningLima extends LimaMock {
  base: string;
  close: () => Promise<void>;
}

async function readBody(req: IncomingMessage): Promise<unknown> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) chunks.push(chunk as Buffer);
  const text = Buffer.concat(chunks).toString('utf8');
  return text ? JSON.parse(text) : undefined;
}

/** `port` 0 picks a free one; the visual tests fix it because the address is on screen. */
export async function startLima(options: LimaMockOptions = {}, port = 0): Promise<RunningLima> {
  const mock = createLimaMock(options);
  const server: Server = createServer(async (req, res) => {
    const url = new URL(req.url ?? '/', 'http://127.0.0.1');
    if (url.pathname.startsWith('/media/')) {
      res.writeHead(200, { 'content-type': 'image/svg+xml' }).end(COVER);
      return;
    }
    if (!url.pathname.startsWith('/api/')) {
      // Lima's web UI, which a tab opened by the extension lands on.
      res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Lima</title><h1>Lima</h1>');
      return;
    }
    const headers: Record<string, string> = {};
    for (const [k, v] of Object.entries(req.headers)) headers[k] = Array.isArray(v) ? v.join(',') : (v ?? '');
    const reply = mock.handle({ method: req.method ?? 'GET', path: url.pathname.slice('/api'.length), headers, body: await readBody(req) });
    res.writeHead(reply.status, { 'content-type': 'application/json' }).end(JSON.stringify(reply.body));
  });
  await new Promise<void>((resolve) => server.listen(port, '127.0.0.1', resolve));
  const { port: bound } = (server.address() as AddressInfo);
  return {
    ...mock,
    base: `http://127.0.0.1:${bound}`,
    close: () => new Promise((resolve) => server.close(() => resolve())),
  };
}
