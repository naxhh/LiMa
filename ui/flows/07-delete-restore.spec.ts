import { expect, test } from "@playwright/test";

import { adminApi, pngFile, projectCard, searchUrl, uid } from "./helpers";

test("deleting a project and restoring it from the trash", async ({ page }, testInfo) => {
  const name = `Flow trash ${uid()}`;
  const api = await adminApi(testInfo);
  const id = await api.project(name, { files: [pngFile()] });
  await api.dispose();

  await page.goto(`/projects/${id}`);
  await page.getByRole("button", { name: "More actions", exact: true }).click();
  await page.getByRole("menuitem", { name: /Remove project/ }).click();
  await page.getByRole("dialog").getByRole("button", { name: /Move to trash/ }).click();

  await expect(page).toHaveURL("/");
  await page.goto(searchUrl(name));
  await expect(page.getByText("Nothing matches")).toBeVisible();
  await expect(projectCard(page, name)).toHaveCount(0);

  await page.goto("/admin/trash");
  const row = page.getByText(name).locator("xpath=ancestor::*[.//button[normalize-space()='Restore']][1]");
  await row.getByRole("button", { name: "Restore" }).click();

  await page.goto(searchUrl(name));
  await expect(projectCard(page, name)).toBeVisible();
});
