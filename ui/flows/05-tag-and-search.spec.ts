import { expect, test } from "@playwright/test";

import { adminApi, pngFile, projectCard, uid } from "./helpers";

test("tagging a project and finding it by the tag", async ({ page }, testInfo) => {
  const run = uid();
  const name = `Flow tagged ${run}`;
  const other = `Flow untagged ${run}`;
  const tag = `flowtag-${run}`;
  const api = await adminApi(testInfo);
  const id = await api.project(name, { files: [pngFile()] });
  await api.project(other, { files: [pngFile()] });
  await api.dispose();

  await page.goto(`/projects/${id}`);
  await page.getByRole("button", { name: "Add tag" }).click();
  const picker = page.getByRole("dialog", { name: "Tags" });
  await picker.getByPlaceholder("Search or create a tag…").fill(tag);
  // Typing a new name selects "Create ..." (cmdk renders that row hidden, so it is not clicked).
  await page.keyboard.press("Enter");
  await expect(picker.getByRole("option", { name: new RegExp(tag) })).toHaveAttribute("data-checked", "true");
  await page.keyboard.press("Escape");
  await expect(picker).toBeHidden();
  await expect(page.getByText(tag, { exact: true })).toBeVisible();

  // The tag is a filter word in the search palette.
  await page.goto("/");
  await page.getByRole("search", { name: "Search projects" }).click();
  const palette = page.getByRole("dialog", { name: "Search" });
  await palette.getByPlaceholder(/^Search, or filter/).fill(`#${tag}`);
  await palette.getByRole("option", { name: new RegExp(`^${tag}`) }).click(); // completes the filter word
  await palette.getByRole("option", { name: /^Search the library for/ }).click();

  await expect(page).toHaveURL(/query=/);
  await expect(projectCard(page, name)).toBeVisible();
  await expect(projectCard(page, other)).toHaveCount(0);
});
