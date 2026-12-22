// @vitest-environment jsdom
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { Options } from '../src/entrypoints/options/Options';
import { importDefaults, limaBase, notifyEnabled, tokenFor } from '../src/lib/settings';
import { BASE, setUp } from './env';
import { createLimaMock } from './mock-lima';

const TOKEN = 'lima_test_token';

async function fill(label: string, value: string) {
  const input = screen.getByLabelText(label);
  await userEvent.clear(input);
  if (value) await userEvent.type(input, value);
}

describe('options page: signing in with an API token', () => {
  it('saves the address and the token, and says who it signed in as', async () => {
    const lima = createLimaMock({ token: TOKEN, username: 'ana', role: 'member' });
    const { permissionRequest } = await setUp({ base: null, lima });
    render(<Options />);

    await fill('Lima address', 'lima.test:6767');
    await fill('API token', ` ${TOKEN} `);
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByRole('status')).toHaveTextContent('Connected · Lima 0.4.0 · signed in as ana (member)');
    // The browser is asked for this one address, with the port stripped (match patterns have none).
    expect(permissionRequest).toHaveBeenCalledWith({ origins: ['http://lima.test/*'] });
    expect(await limaBase.getValue()).toBe(BASE);
    expect(await tokenFor(BASE)).toBe(TOKEN);
    // `me` is called with the typed token as a bearer token.
    expect(lima.calls('/auth/me').map((r) => r.headers.authorization)).toEqual([`Bearer ${TOKEN}`]);
  });

  it('shows the saved address and token when it opens, and tests them', async () => {
    const lima = createLimaMock({ token: TOKEN, username: 'ana', role: 'admin' });
    await setUp({ token: TOKEN, lima });
    render(<Options />);

    expect(await screen.findByDisplayValue(BASE)).toBeInTheDocument();
    expect(await screen.findByDisplayValue(TOKEN)).toBeInTheDocument();
    expect(await screen.findByRole('status')).toHaveTextContent('signed in as ana (admin)');
  });

  it('asks for a token when Lima has accounts and none is saved', async () => {
    await setUp({ lima: createLimaMock({ token: TOKEN }) });
    render(<Options />);
    expect(await screen.findByRole('status')).toHaveTextContent('which has accounts: paste an API token to sign in');
  });

  it('does not need a token on a Lima without accounts', async () => {
    await setUp({ lima: createLimaMock({ accounts: false }) });
    render(<Options />);
    expect(await screen.findByRole('status')).toHaveTextContent('Connected · Lima 0.3.0 · no sign-in needed');
  });

  it('says a revoked or wrong token is not valid', async () => {
    await setUp({ token: 'lima_revoked', lima: createLimaMock({ token: TOKEN }) });
    render(<Options />);
    expect(await screen.findByRole('status')).toHaveTextContent("Your API token isn't valid");
  });

  it("warns that a viewer's token can browse but not import", async () => {
    await setUp({ token: TOKEN, lima: createLimaMock({ token: TOKEN, role: 'viewer', username: 'vic' }) });
    render(<Options />);
    expect(await screen.findByRole('status')).toHaveTextContent("Signed in as vic (viewer) · Lima 0.4.0. Viewers can't import");
  });

  it('says an old Lima is too old for the extension', async () => {
    await setUp({ lima: createLimaMock({ accounts: false, features: ['api_tokens'] }) });
    render(<Options />);
    expect(await screen.findByRole('status')).toHaveTextContent('too old for the extension (needs bambu_token_header, import_lookup, printables_token_header)');
  });

  it('reports a server that does not answer', async () => {
    await setUp({ lima: null });
    render(<Options />);
    expect(await screen.findByRole('status')).toHaveTextContent("Couldn't connect to http://lima.test:6767.");
  });

  it('refuses a missing address without calling anyone', async () => {
    const lima = createLimaMock();
    const { permissionRequest } = await setUp({ base: null, lima });
    render(<Options />);
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Enter an address like http://lima.local:6767.');
    expect(permissionRequest).not.toHaveBeenCalled();
    expect(lima.requests).toEqual([]);
  });

  it('keeps nothing when the browser denies access to the address', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ base: null, granted: false, lima });
    render(<Options />);
    await fill('Lima address', 'lima.test:6767');
    await fill('API token', TOKEN);
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Without access the extension cannot reach your Lima.');
    expect(await limaBase.getValue()).toBeNull();
    expect(lima.requests).toEqual([]);
  });
});

describe('options page: preferences', () => {
  it('saves what an import preselects', async () => {
    await setUp({ lima: createLimaMock({ accounts: false }) });
    render(<Options />);
    await screen.findByRole('status');

    await userEvent.click(screen.getByLabelText('G-code and other files'));
    await userEvent.click(screen.getByLabelText('Extract zip files'));
    await userEvent.click(screen.getByLabelText('Images'));
    await userEvent.click(screen.getByLabelText('Show a notification when an import ends'));

    await waitFor(async () => expect(await importDefaults.getValue()).toEqual({ models: true, otherFiles: true, images: false, extractZips: true }));
    expect(await notifyEnabled.getValue()).toBe(false);
  });
});
