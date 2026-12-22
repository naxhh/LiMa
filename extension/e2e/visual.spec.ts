/**
 * Screenshots of the popup and the options page against committed baselines (`e2e/__screenshots__`).
 *
 * What keeps them stable: Lima is the mock on a fixed port with fixed data, the clock is frozen,
 * the pictures are one local SVG, the fonts ship inside the extension, and the baselines are made
 * in the pinned Playwright image (`scripts/e2e.sh`), the one CI uses. Normal mode only: Chromium
 * at the popup's own width, and the options page at one desktop width.
 */
import type { BrowserContext, Page } from '@playwright/test';
import { modelUrl } from '../test/fixtures';
import { expect, logIn, openExtensionPage, test } from './fixtures';

const TOKEN = 'lima_visual_token';
const PORT = 6791;
const FROZEN = new Date('2026-01-15T10:00:00Z');

/** Everything painted: fonts, then every image (the first paint is the last). */
async function settle(page: Page) {
  await page.clock.setFixedTime(FROZEN);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForFunction(() => Array.from(document.images).every((img) => img.complete));
  await page.waitForLoadState('networkidle');
}

async function popup(context: BrowserContext, extensionId: string): Promise<Page> {
  const page = await openExtensionPage(context, extensionId, 'popup');
  await page.setViewportSize({ width: 380, height: 640 });
  return page;
}

async function paste(page: Page, url: string) {
  await page.getByLabel('Or paste a model link').fill(url);
  await page.getByRole('button', { name: 'Preview' }).click();
}

test.describe('popup', () => {
  test('first run', async ({ context, extensionId }) => {
    const page = await popup(context, extensionId);
    await expect(page.getByText('Connect to your Lima')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-first-run.png');
  });

  test('asks for an API token', async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN }, PORT));
    const page = await popup(context, extensionId);
    await expect(page.getByText('Add your API token')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-no-token.png');
  });

  test('nothing to import on this page', async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN }, PORT), TOKEN);
    const page = await popup(context, extensionId);
    await expect(page.getByText('Nothing to import on this page')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-unsupported.png');
  });

  test('a Printables model, signed in', async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN }, PORT), TOKEN);
    await logIn(context, 'printables');
    const page = await popup(context, extensionId);
    await paste(page, modelUrl('printables'));
    await expect(page.getByText('Using your printables.com login')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-model.png');
  });

  test('a MakerWorld model without a login', async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN }, PORT), TOKEN);
    const page = await popup(context, extensionId);
    await paste(page, modelUrl('makerworld'));
    await expect(page.getByText('Log in to download from MakerWorld')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-login-needed.png');
  });

  test('a model the library already has', async ({ context, startLima, connect, extensionId }) => {
    const url = modelUrl('printables');
    await connect(await startLima({ token: TOKEN, library: { [url]: { id: 'p-9', name: '3D Benchy' } } }, PORT), TOKEN);
    const page = await popup(context, extensionId);
    await paste(page, url);
    await expect(page.getByText('You already have this model')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-existing.png');
  });

  test("Lima's refusal (Thingiverse without a server token)", async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN }, PORT), TOKEN);
    const page = await popup(context, extensionId);
    await paste(page, modelUrl('thingiverse'));
    await expect(page.getByText('Thingiverse needs a token on your server')).toBeVisible();
    await settle(page);
    await expect(page.locator('.popup')).toHaveScreenshot('popup-refused.png');
  });
});

test.describe('options page', () => {
  test('first run', async ({ context, extensionId }) => {
    const page = await openExtensionPage(context, extensionId, 'options');
    await page.setViewportSize({ width: 800, height: 900 });
    await expect(page.getByLabel('Lima address')).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('options-first-run.png', { fullPage: true });
  });

  test('signed in with an API token', async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN, username: 'ana', role: 'member' }, PORT), TOKEN);
    const page = await openExtensionPage(context, extensionId, 'options');
    await page.setViewportSize({ width: 800, height: 900 });
    await expect(page.getByRole('status')).toContainText('signed in as ana (member)');
    await settle(page);
    await expect(page).toHaveScreenshot('options-signed-in.png', { fullPage: true });
  });

  test('a token that is not valid', async ({ context, startLima, connect, extensionId }) => {
    await connect(await startLima({ token: TOKEN }, PORT), 'lima_revoked');
    const page = await openExtensionPage(context, extensionId, 'options');
    await page.setViewportSize({ width: 800, height: 900 });
    await expect(page.getByRole('status')).toContainText("Your API token isn't valid");
    await settle(page);
    await expect(page).toHaveScreenshot('options-bad-token.png', { fullPage: true });
  });
});
