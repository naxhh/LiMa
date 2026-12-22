import { expect, test } from "@playwright/test";

import { pngFile, projectCard, searchUrl, uid } from "./helpers";

test("creating a project from the New menu", async ({ page }) => {
  const name = `Flow create ${uid()}`;
  await page.goto("/");
  await page.getByRole("button", { name: "Create", exact: true }).click();
  await page.getByRole("menuitem", { name: /New project/ }).click();

  const dialog = page.getByRole("dialog", { name: "Create project" });
  await dialog.locator("input").first().fill(name);
  await dialog.locator("textarea").fill("Made by a flow.");
  // The files go up as soon as they are chosen; Create waits for them.
  await dialog.locator('input[type="file"]:not([webkitdirectory])').setInputFiles(pngFile());
  await expect(dialog.getByText(/^Bundle ready/)).toBeVisible();
  await dialog.getByRole("button", { name: "Create", exact: true }).click();

  // It lands on the new project, with the name, description and the uploaded file.
  await expect(page.getByRole("heading", { name, level: 1 })).toBeVisible();
  await expect(page.getByText("Made by a flow.")).toBeVisible();
  await expect(page.getByText("cover.png").first()).toBeVisible();

  // And it is in the library.
  await page.goto(searchUrl(name));
  await expect(projectCard(page, name)).toBeVisible();
});
