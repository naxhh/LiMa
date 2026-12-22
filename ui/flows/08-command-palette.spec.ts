import { expect, test } from "@playwright/test";

import { adminApi, pngFile, uid } from "./helpers";

test("the command palette opens with its shortcut and opens a project", async ({ page }, testInfo) => {
  const name = `Flow palette ${uid()}`;
  const api = await adminApi(testInfo);
  const id = await api.project(name, { files: [pngFile()] });
  await api.dispose();

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Your print bay" })).toBeVisible();
  await page.keyboard.press("Control+k");
  const palette = page.getByRole("dialog", { name: "Search" });
  await expect(palette).toBeVisible();

  await palette.getByPlaceholder(/^Search, or filter/).fill(name);
  await palette.getByRole("option", { name: new RegExp(`^${name}`) }).click();
  await expect(page).toHaveURL(new RegExp(`/projects/${id}$`));

  // It works from the project page too, and Escape closes it again.
  await expect(page.getByRole("heading", { name, level: 1 })).toBeVisible();
  await expect(palette).toBeHidden();
  await page.keyboard.press("Control+k");
  await expect(palette).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(palette).toBeHidden();
});
