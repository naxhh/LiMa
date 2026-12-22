import { modelUrl } from '../test/fixtures';
import { expect, logIn, openExtensionPage, test } from './fixtures';

const TOKEN = 'lima_e2e_token';

test.describe('in-page button on a Printables model', () => {
  const url = modelUrl('printables');

  test('imports the model with the saved defaults and the API token', async ({ context, startLima, connect, blocked }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, TOKEN);
    const login = await logIn(context, 'printables');

    const page = await context.newPage();
    await page.goto(url);
    await expect(page.getByRole('button', { name: 'Send to Lima' })).toBeVisible();
    await page.getByRole('button', { name: 'Send to Lima' }).click();

    await expect(page.getByRole('button', { name: 'In Lima · Open' })).toBeVisible({ timeout: 15_000 });

    expect(lima.started).toEqual([{ url, file_ids: ['stl:49068'], include_images: true, extract_zips: false }]);
    const start = lima.calls('/imports').find((r) => r.method === 'POST')!;
    expect(start.headers.authorization).toBe(`Bearer ${TOKEN}`);
    expect(start.headers['x-printables-token']).toBe(login);
    // The page was asked about first, with the address in the tab.
    expect(lima.calls('/imports/lookup')[0]!.body).toEqual({ urls: [url] });
    expect(blocked).toEqual([]);
  });

  test('says to log in to Printables when the browser has no login, and imports nothing', async ({ context, startLima, connect, blocked }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, TOKEN);

    const page = await context.newPage();
    await page.goto(url);
    await page.getByRole('button', { name: 'Send to Lima' }).click();

    const failed = page.getByRole('button', { name: "Couldn't import · Retry" });
    await expect(failed).toBeVisible();
    await expect(failed).toHaveAttribute('title', 'Log in to Printables in this browser to download its files.');
    expect(lima.started).toEqual([]);
    expect(blocked).toEqual([]);
  });

  test('shows a model the library already has and opens its project', async ({ context, startLima, connect }) => {
    const lima = await startLima({ token: TOKEN, library: { [url]: { id: 'p-9', name: 'My Benchy' } } });
    await connect(lima, TOKEN);

    const page = await context.newPage();
    await page.goto(url);
    const open = page.getByRole('button', { name: 'In Lima · Open' });
    await expect(open).toBeVisible();
    await expect(open).toHaveAttribute('title', 'Open “My Benchy” in Lima');

    const opened = context.waitForEvent('page');
    await open.click();
    await (await opened).waitForURL(`${lima.base}/projects/p-9`);
    expect(lima.started).toEqual([]);
  });
});

test.describe('in-page button: signing in to Lima with an API token', () => {
  const url = modelUrl('printables');

  test('asks for a token when Lima has accounts and none is saved, and opens the options', async ({ context, startLima, connect, extensionId }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima);

    const page = await context.newPage();
    await page.goto(url);
    const add = page.getByRole('button', { name: 'Lima: add your API token' });
    await expect(add).toBeVisible();
    // It stopped at the health check: nothing was looked up without credentials.
    expect(lima.calls('/imports/lookup')).toEqual([]);

    const opened = context.waitForEvent('page', (p) => p.url().startsWith(`chrome-extension://${extensionId}/options.html`));
    await add.click();
    await opened;
  });

  test('says a revoked token is not valid', async ({ context, startLima, connect }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, 'lima_revoked');

    const page = await context.newPage();
    await page.goto(url);
    const bad = page.getByRole('button', { name: 'Lima: add your API token' });
    await expect(bad).toBeVisible();
    await expect(bad).toHaveAttribute('title', /revoked/);
  });

  test("shows, without an action, that a viewer's account cannot import", async ({ context, startLima, connect }) => {
    const lima = await startLima({ token: TOKEN, role: 'viewer' });
    await connect(lima, TOKEN);

    const page = await context.newPage();
    await page.goto(url);
    const refused = page.getByRole('button', { name: "Lima: Your account can't do this" });
    await expect(refused).toBeVisible();
    await expect(refused).toBeDisabled();
  });

  test('needs no token on a Lima without accounts', async ({ context, startLima, connect }) => {
    const lima = await startLima({ accounts: false });
    await connect(lima);

    const page = await context.newPage();
    await page.goto(url);
    await expect(page.getByRole('button', { name: 'Send to Lima' })).toBeVisible();
    expect(lima.requests.some((r) => 'authorization' in r.headers)).toBe(false);
  });
});

test.describe('in-page button on the other sites', () => {
  test('MakerWorld sends the Bambu login in its own header', async ({ context, startLima, connect, blocked }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, TOKEN);
    const login = await logIn(context, 'makerworld');

    const page = await context.newPage();
    await page.goto(modelUrl('makerworld'));
    await page.getByRole('button', { name: 'Send to Lima' }).click();
    await expect(page.getByRole('button', { name: 'In Lima · Open' })).toBeVisible({ timeout: 15_000 });

    const start = lima.calls('/imports').find((r) => r.method === 'POST')!;
    expect(start.headers['x-bambu-token']).toBe(login);
    expect(start.headers['x-printables-token']).toBeUndefined();
    expect(blocked).toEqual([]);
  });

  test("Thingiverse shows Lima's refusal when the server has no Thingiverse token", async ({ context, startLima, connect }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, TOKEN);

    const page = await context.newPage();
    await page.goto(modelUrl('thingiverse'));
    await page.getByRole('button', { name: 'Send to Lima' }).click();
    const failed = page.getByRole('button', { name: "Couldn't import · Retry" });
    await expect(failed).toBeVisible();
    await expect(failed).toHaveAttribute('title', /Thingiverse imports need an app token/);
    expect(lima.started).toEqual([]);
  });

  test('stays away from pages that are not on the three sites', async ({ context, startLima, connect, blocked }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, TOKEN);
    const page = await context.newPage();
    await page.goto(`${lima.base}/media/x.svg`);
    await page.waitForTimeout(500);
    expect(await page.locator('div').count()).toBe(0);
    expect(lima.requests).toEqual([]);
    expect(blocked).toEqual([]);
  });
});

test.describe('popup', () => {
  test('previews a pasted link and imports it', async ({ context, startLima, connect, extensionId, blocked }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima, TOKEN);
    await logIn(context, 'printables');

    const popup = await openExtensionPage(context, extensionId, 'popup');
    await expect(popup.getByText('Nothing to import on this page')).toBeVisible();
    await popup.getByLabel('Or paste a model link').fill(modelUrl('printables'));
    await popup.getByRole('button', { name: 'Preview' }).click();

    await expect(popup.getByRole('heading', { name: '3D BENCHY' })).toBeVisible();
    await expect(popup.getByText('3dbenchy.stl')).toBeVisible();
    await popup.getByRole('button', { name: 'Import' }).click();

    await expect(popup.getByText('Added to your library')).toBeVisible();
    expect(lima.started).toHaveLength(1);
    expect(lima.started[0]).toMatchObject({ url: modelUrl('printables'), file_ids: ['stl:49068'], include_images: true });
    expect(lima.requests.every((r) => r.headers.authorization === `Bearer ${TOKEN}`)).toBe(true);
    expect(blocked).toEqual([]);
  });

  test('asks for an API token when Lima has accounts and none is saved', async ({ context, startLima, connect, extensionId }) => {
    const lima = await startLima({ token: TOKEN });
    await connect(lima);
    const popup = await openExtensionPage(context, extensionId, 'popup');
    await expect(popup.getByText('Add your API token')).toBeVisible();
  });
});

test.describe('options page', () => {
  test('signs in with an API token and keeps it', async ({ context, startLima, extensionId }) => {
    const lima = await startLima({ token: TOKEN, username: 'ana', role: 'member' });
    const options = await openExtensionPage(context, extensionId, 'options');

    await options.getByLabel('Lima address').fill(lima.base.replace('http://', ''));
    await options.getByLabel('API token').fill(TOKEN);
    await options.getByRole('button', { name: 'Save' }).click();
    await expect(options.getByRole('status')).toContainText('signed in as ana (member)');
    expect(lima.calls('/auth/me').map((r) => r.headers.authorization)).toEqual([`Bearer ${TOKEN}`]);

    // Reopening the page shows what was saved, and tests it again.
    await options.reload();
    await expect(options.getByLabel('Lima address')).toHaveValue(lima.base);
    await expect(options.getByLabel('API token')).toHaveValue(TOKEN);
    await expect(options.getByRole('status')).toContainText('signed in as ana (member)');
  });

  test('says when the token is not valid', async ({ context, startLima, extensionId }) => {
    const lima = await startLima({ token: TOKEN });
    const options = await openExtensionPage(context, extensionId, 'options');
    await options.getByLabel('Lima address').fill(lima.base);
    await options.getByLabel('API token').fill('lima_wrong');
    await options.getByRole('button', { name: 'Save' }).click();
    await expect(options.getByRole('status')).toContainText("Your API token isn't valid");
  });

  test('the content script button follows what the options page saved', async ({ context, startLima, extensionId }) => {
    const lima = await startLima({ token: TOKEN });
    const options = await openExtensionPage(context, extensionId, 'options');
    await options.getByLabel('Lima address').fill(lima.base);
    await options.getByLabel('API token').fill(TOKEN);
    await options.getByRole('button', { name: 'Save' }).click();
    await expect(options.getByRole('status')).toContainText('signed in as');

    const page = await context.newPage();
    await page.goto(modelUrl('printables'));
    await expect(page.getByRole('button', { name: 'Send to Lima' })).toBeVisible();
  });
});
