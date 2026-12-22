// @vitest-environment jsdom
// @vitest-environment-options { "url": "https://www.printables.com/model/3161-3d-benchy" }
import { waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { browser } from 'wxt/browser';
import content from '../src/entrypoints/content';
import { NO_TOKEN } from '../src/lib/lima';
import type { Message, PageStatus, QuickResult } from '../src/lib/messages';

type Reply = Partial<{ status: PageStatus; quick: QuickResult; job: unknown }>;

/** Starts the in-page button with a background that answers as `reply` says; returns its messages. */
function start(reply: Reply) {
  const sent: Message[] = [];
  vi.spyOn(browser.runtime, 'sendMessage').mockImplementation((async (m: Message) => {
    sent.push(m);
    if (m.type === 'page-status') return reply.status;
    if (m.type === 'quick-import') return reply.quick;
    if (m.type === 'job') return reply.job;
    return null;
  }) as never);
  void content.main({} as never);
  const button = () => document.documentElement.querySelector('div')?.shadowRoot?.querySelector('button') ?? null;
  return { sent, button };
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'setInterval'], shouldAdvanceTime: true });
});
afterEach(() => {
  vi.useRealTimers();
  document.documentElement.querySelectorAll(':scope > div').forEach((d) => d.remove());
});

describe('in-page button', () => {
  it('asks the background about the address of the page and offers to send the model', async () => {
    const { sent, button } = start({ status: { state: 'model', base: 'http://lima', project: null } });
    await waitFor(() => expect(button()).toHaveTextContent('Send to Lima'));
    expect(sent).toEqual([{ type: 'page-status', url: 'https://www.printables.com/model/3161-3d-benchy' }]);
  });

  it('shows nothing on a page that is not a model', async () => {
    const { sent, button } = start({ status: { state: 'other' } });
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(button()).toBeNull();
  });

  it('links to the project when the library already has the model', async () => {
    const { sent, button } = start({ status: { state: 'model', base: 'http://lima', project: { id: 'p-1', name: 'My Benchy' } } });
    await waitFor(() => expect(button()).toHaveTextContent('In Lima · Open'));
    expect(button()).toHaveAttribute('title', 'Open “My Benchy” in Lima');
    await userEvent.click(button()!);
    expect(sent).toContainEqual({ type: 'open-project', projectId: 'p-1' });
  });

  it('sends the model on a click and follows the import to its end', async () => {
    const { sent, button } = start({
      status: { state: 'model', base: 'http://lima', project: null },
      quick: { kind: 'started', jobId: 'j-1', name: 'Benchy' },
      job: { status: 'complete', done: 2, total: 2, projectId: 'p-2' },
    });
    await waitFor(() => expect(button()).toHaveTextContent('Send to Lima'));
    await userEvent.click(button()!);
    expect(button()).toHaveTextContent('Sending…');
    await vi.advanceTimersByTimeAsync(1600);
    await waitFor(() => expect(button()).toHaveTextContent('In Lima · Open'));
    expect(sent).toContainEqual({ type: 'quick-import', url: 'https://www.printables.com/model/3161-3d-benchy' });
    expect(sent).toContainEqual({ type: 'job', jobId: 'j-1' });
  });

  it('says why it could not send, and offers to retry', async () => {
    const { button } = start({
      status: { state: 'model', base: 'http://lima', project: null },
      quick: { kind: 'error', code: 'bambu_login_required', message: 'Log in to MakerWorld in this browser to download its files.' },
    });
    await waitFor(() => expect(button()).toHaveTextContent('Send to Lima'));
    await userEvent.click(button()!);
    await waitFor(() => expect(button()).toHaveTextContent("Couldn't import · Retry"));
    expect(button()).toHaveAttribute('title', 'Log in to MakerWorld in this browser to download its files.');
  });

  it('sends the user to the options when Lima wants an API token', async () => {
    const { sent, button } = start({ status: { state: 'auth', problem: NO_TOKEN() } });
    await waitFor(() => expect(button()).toHaveTextContent('Lima: add your API token'));
    await userEvent.click(button()!);
    expect(sent).toContainEqual({ type: 'open-options' });
  });

  it("shows, without a link to the options, that the account's role cannot import", async () => {
    const { button } = start({
      status: { state: 'auth', problem: { kind: 'forbidden', title: "Your account can't do this", message: 'Ask an admin.' } },
    });
    await waitFor(() => expect(button()).toHaveTextContent("Lima: Your account can't do this"));
    expect(button()).toBeDisabled();
  });
});
