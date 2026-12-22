import { expect, test } from "@playwright/test";

import { adminApi, pngFile, projectCard, searchUrl, stlFile, uid } from "./helpers";

test("uploading files into a project with tus", async ({ page }, testInfo) => {
  const name = `Flow upload ${uid()}`;
  const api = await adminApi(testInfo);
  const id = await api.project(name);
  await api.dispose();

  // The library shows the project empty ...
  await page.goto(searchUrl(name));
  const card = projectCard(page, name);
  await expect(card).toContainText("0 files");

  // ... until two files are added from its page.
  await page.goto(`/projects/${id}`);
  await page.getByRole("button", { name: "Add files" }).click();
  const dialog = page.getByRole("dialog", { name: "Import files" });
  await dialog.locator('input[type="file"]:not([webkitdirectory])').setInputFiles([pngFile("flow-upload.png"), stlFile("flow-upload.stl")]);
  await expect(dialog.getByText(/^Bundle ready/)).toBeVisible();
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("flow-upload.stl").first()).toBeVisible();
  await expect(page.getByText("flow-upload.png").first()).toBeVisible();

  await page.goto(searchUrl(name));
  await expect(card).toContainText("2 files");
});
