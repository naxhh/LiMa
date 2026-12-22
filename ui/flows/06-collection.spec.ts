import { expect, test } from "@playwright/test";

import { adminApi, pngFile, projectCard, uid } from "./helpers";

test("creating a collection and adding a project to it", async ({ page }, testInfo) => {
  const run = uid();
  const name = `Flow member ${run}`;
  const collection = `Flow collection ${run}`;
  const api = await adminApi(testInfo);
  const id = await api.project(name, { files: [pngFile()] });
  await api.dispose();

  await page.goto("/collections");
  await page.getByRole("button", { name: "Create", exact: true }).click();
  await page.getByRole("menuitem", { name: /New collection/ }).click();
  const form = page.getByRole("dialog", { name: "New collection" });
  await form.getByPlaceholder(/^Desk toys/).fill(collection);
  await form.getByRole("button", { name: "Create collection" }).click();
  await expect(page).toHaveURL(/\/collections\/[0-9a-f-]+$/);
  await expect(page.getByRole("heading", { name: collection, level: 1 })).toBeVisible();

  await page.goto(`/projects/${id}`);
  await page.getByRole("button", { name: "Add to collection" }).click();
  const picker = page.getByRole("dialog", { name: "Collections" });
  await picker.getByPlaceholder("Search or create a collection…").fill(collection);
  await picker.getByRole("option", { name: new RegExp(collection) }).click();
  await expect(picker.getByRole("option", { name: new RegExp(collection) })).toHaveAttribute("data-checked", "true");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("link", { name: collection })).toBeVisible();

  await page.getByRole("link", { name: collection }).click();
  await expect(projectCard(page, name)).toBeVisible();
});
