// @vitest-environment jsdom
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { App } from '../src/entrypoints/popup/App';
import type { Preview } from '../src/lib/lima';
import { BASE, setUp } from './env';
import { type ApiError, SITES, modelUrl, previewFixture } from './fixtures';
import { createLimaMock } from './mock-lima';

const TOKEN = 'lima_test_token';

describe('popup: getting connected', () => {
  it('asks a fresh install for the Lima address', async () => {
    await setUp({ base: null });
    render(<App />);
    expect(await screen.findByText('Connect to your Lima')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Open options' }));
  });

  it('asks the user to allow the address when the browser has not', async () => {
    await setUp({ granted: false });
    render(<App />);
    expect(await screen.findByText('The browser needs your OK')).toBeInTheDocument();
  });

  it('offers to try again when Lima does not answer', async () => {
    await setUp({ lima: null });
    render(<App />);
    expect(await screen.findByText("Lima isn't answering")).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Try again' })).toBeInTheDocument();
  });

  it('says to update an old Lima', async () => {
    await setUp({ lima: createLimaMock({ accounts: false, features: [] }), page: modelUrl('printables') });
    render(<App />);
    expect(await screen.findByText('Update your Lima server')).toBeInTheDocument();
    expect(screen.getByText(/bambu_token_header, import_lookup, printables_token_header/)).toBeInTheDocument();
  });
});

describe('popup: API token states', () => {
  it('asks for a token when Lima has accounts and none is saved, without importing anything', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ lima, page: modelUrl('printables') });
    render(<App />);
    expect(await screen.findByText('Add your API token')).toBeInTheDocument();
    // It stopped at health: no lookup went out without credentials.
    expect(lima.calls('/imports/lookup')).toEqual([]);
  });

  it('says a refused token is not valid', async () => {
    await setUp({ token: 'lima_revoked', lima: createLimaMock({ token: TOKEN }), page: modelUrl('printables') });
    render(<App />);
    expect(await screen.findByText("Your API token isn't valid")).toBeInTheDocument();
  });

  it("tells a viewer their account can't import", async () => {
    const lima = createLimaMock({ token: TOKEN, role: 'viewer' });
    await setUp({ token: TOKEN, lima, page: modelUrl('printables') });
    render(<App />);
    expect(await screen.findByText("Your account can't do this")).toBeInTheDocument();
    expect(screen.getByText(/Importing needs the member role/)).toBeInTheDocument();
    expect(lima.started).toEqual([]);
  });

  it('sends the token as a bearer token with every call', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ token: TOKEN, lima, page: modelUrl('printables') });
    render(<App />);
    await screen.findByText('3D BENCHY');
    expect(lima.requests.map((r) => r.path)).toEqual(['/health', '/imports/lookup', '/imports/preview']);
    expect(lima.requests.every((r) => r.headers.authorization === `Bearer ${TOKEN}`)).toBe(true);
  });

  it('does not send a token to a Lima without accounts', async () => {
    const lima = createLimaMock({ accounts: false });
    await setUp({ lima, page: modelUrl('printables') });
    render(<App />);
    await screen.findByText('3D BENCHY');
    expect(lima.requests.some((r) => 'authorization' in r.headers)).toBe(false);
  });
});

describe('popup: pages that are not a model', () => {
  it('previews a pasted link', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ token: TOKEN, lima, page: 'https://example.com/' });
    render(<App />);
    expect(await screen.findByText('Nothing to import on this page')).toBeInTheDocument();

    await userEvent.type(screen.getByLabelText('Or paste a model link'), modelUrl('makerworld'));
    await userEvent.click(screen.getByRole('button', { name: 'Preview' }));

    expect(await screen.findByText('Ender 3 - Ender 5 - CR10 - BMG + V6 - Direct extruder')).toBeInTheDocument();
    expect(lima.calls('/imports/lookup').map((r) => (r.body as { urls: string[] }).urls)).toEqual([['https://example.com/'], [modelUrl('makerworld')]]);
  });
});

describe.each(SITES)('popup: a %s model (recorded preview)', (site) => {
  const recorded = previewFixture(site);

  it('shows what Lima found, or why it could not', async () => {
    await setUp({ token: TOKEN, lima: createLimaMock({ token: TOKEN }), page: modelUrl(site) });
    render(<App />);

    if (recorded.status !== 200) {
      // A refusal is a screen of its own (Thingiverse without a token on the server).
      const { error } = recorded.body as ApiError;
      expect(await screen.findByRole('alert')).toHaveTextContent(error.message);
      return;
    }
    const preview = recorded.body as Preview;
    expect(await screen.findByRole('heading', { name: preview.name })).toBeInTheDocument();
    const list = within(screen.getByText('Files').closest('.stack') as HTMLElement);
    for (const file of preview.files) expect(list.getByText(file.name)).toBeInTheDocument();
    // Models are preselected, G-code and other files are not.
    for (const file of preview.files) {
      const box = list.getByText(file.name).closest('label')!.querySelector('input')!;
      expect(box.checked).toBe(file.kind === 'model');
    }
  });
});

describe('popup: importing a model', () => {
  it('imports the preselected files with the login of the site and follows the job to its end', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ token: TOKEN, lima, page: modelUrl('printables'), cookies: { 'auth.access_token': 'printables-login' } });
    render(<App />);

    expect(await screen.findByText('Using your printables.com login')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Import' }));

    expect(await screen.findByText('Added to your library')).toBeInTheDocument();
    expect(lima.started).toEqual([
      { url: modelUrl('printables'), file_ids: ['stl:49068'], include_images: true, cover_index: 0, extract_zips: false, force: false },
    ]);
    const start = lima.calls('/imports').find((r) => r.method === 'POST')!;
    expect(start.headers['x-printables-token']).toBe('printables-login');
    expect(start.headers.authorization).toBe(`Bearer ${TOKEN}`);
    expect(lima.calls('/imports/job-1').length).toBeGreaterThan(0);
  });

  it('sends the files the user picked, not the defaults', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ token: TOKEN, lima, page: modelUrl('printables'), cookies: { 'auth.access_token': 'printables-login' } });
    render(<App />);
    await screen.findByText('Using your printables.com login');

    await userEvent.click(screen.getByText('3dbenchy.stl'));
    await userEvent.click(screen.getByText('BenchyRules_PLA_14m.bgcode'));
    await userEvent.click(screen.getByLabelText(/Download images/));
    await userEvent.click(screen.getByLabelText(/Extract zip files/));
    expect(screen.getByText('1 file', { exact: false })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Import' }));

    await waitFor(() => expect(lima.started).toHaveLength(1));
    expect(lima.started[0]).toMatchObject({ file_ids: ['gcode:240957'], include_images: false, extract_zips: true });
  });

  it('will not import files from a site the user is not logged in to', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ token: TOKEN, lima, page: modelUrl('makerworld') });
    render(<App />);

    expect(await screen.findByText('Log in to download from MakerWorld')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Import' })).toBeDisabled();
    expect(lima.started).toEqual([]);
  });

  it('sends the Bambu login of makerworld.com in its own header', async () => {
    const lima = createLimaMock({ token: TOKEN });
    await setUp({ token: TOKEN, lima, page: modelUrl('makerworld'), cookies: { token: 'bambu-login' } });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Import' }));

    await screen.findByText('Added to your library');
    const start = lima.calls('/imports').find((r) => r.method === 'POST')!;
    expect(start.headers['x-bambu-token']).toBe('bambu-login');
    expect(start.headers['x-printables-token']).toBeUndefined();
  });

  it('shows a failed import', async () => {
    const lima = createLimaMock({ token: TOKEN, jobEnds: 'failed' });
    await setUp({ token: TOKEN, lima, page: modelUrl('printables'), cookies: { 'auth.access_token': 'printables-login' } });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Import' }));
    expect(await screen.findByText('The import failed')).toBeInTheDocument();
    expect(screen.getByText('The download failed.')).toBeInTheDocument();
  });
});

describe('popup: a model the library already has', () => {
  const url = modelUrl('printables');

  it('offers to update it instead of making a second copy', async () => {
    const lima = createLimaMock({ token: TOKEN, library: { [url]: { id: 'p-9', name: 'My Benchy' } } });
    await setUp({ token: TOKEN, lima, page: url, cookies: { 'auth.access_token': 'printables-login' } });
    render(<App />);

    expect(await screen.findByText('You already have this model')).toBeInTheDocument();
    expect(screen.getByText('My Benchy')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Update existing project' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Update project' }));

    await waitFor(() => expect(lima.started).toHaveLength(1));
    expect(lima.started[0]).toMatchObject({ url, update_project_id: 'p-9', force: false });
  });

  it('opens it in Lima', async () => {
    const lima = createLimaMock({ token: TOKEN, library: { [url]: { id: 'p-9', name: 'My Benchy' } } });
    const { tabCreate } = await setUp({ token: TOKEN, lima, page: url });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Open in Lima' }));
    expect(tabCreate).toHaveBeenCalledWith({ url: `${BASE}/projects/p-9` });
  });

  it('makes a second copy only when asked to', async () => {
    const lima = createLimaMock({ token: TOKEN, library: { [url]: { id: 'p-9', name: 'My Benchy' } } });
    await setUp({ token: TOKEN, lima, page: url, cookies: { 'auth.access_token': 'printables-login' } });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Import anyway' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Import' }));
    await waitFor(() => expect(lima.started).toHaveLength(1));
    expect(lima.started[0]).toMatchObject({ force: true });
    expect(lima.started[0]).not.toHaveProperty('update_project_id');
  });
});
