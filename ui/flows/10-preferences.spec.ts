import { expect, request, test } from "@playwright/test";

import { adminApi, uid } from "./helpers";

// Its own user: the other flows share the admin, whose theme and sort must not change under them.
test.use({ storageState: { cookies: [], origins: [] }, colorScheme: "light" });

test("the theme and the sort follow the user to another browser", async ({ browser }, testInfo) => {
  const api = await adminApi(testInfo);
  const { username, password: temporary } = await api.user(`flow-${uid()}`);
  await api.dispose();

  // Choose the password through the API: the sign-in flow covers that screen.
  const baseURL = testInfo.project.use.baseURL!;
  const password = `a-new-password-${uid()}`;
  const ctx = await request.newContext({ baseURL, extraHTTPHeaders: { Origin: new URL(baseURL).origin } });
  expect((await ctx.post("/api/auth/login", { data: { username, password: temporary } })).ok()).toBe(true);
  expect((await ctx.post("/api/auth/change-password", { data: { current_password: temporary, new_password: password } })).ok()).toBe(true);
  await ctx.dispose();

  const signIn = async () => {
    const page = await (await browser.newContext()).newPage();
    await page.goto("/");
    await page.getByLabel("Username").fill(username);
    await page.getByLabel("Password").fill(password);
    await page.getByRole("button", { name: "Sign in" }).click();
    await expect(page.getByRole("heading", { name: "Your print bay" })).toBeVisible();
    return page;
  };
  const sort = (page: Awaited<ReturnType<typeof signIn>>) => page.getByRole("combobox", { name: "Sort projects" });

  const first = await signIn();
  await expect(first.locator("html")).toHaveAttribute("data-theme", "light");
  const saved = (body: string) => first.waitForResponse((r) => r.url().endsWith("/api/preferences") && r.ok() && r.request().postData() === body);
  const themeSaved = saved('{"theme":"dark"}');
  await first.getByRole("button", { name: /^Account menu/ }).click();
  await first.getByRole("menuitem", { name: "Switch to dark theme" }).click();
  await themeSaved;
  const sortSaved = saved('{"library_sort":"size-desc"}');
  await sort(first).selectOption("size-desc");
  await sortSaved;

  const second = await signIn();
  await expect(second.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(sort(second)).toHaveValue("size-desc");

  // Going back to the default sort sticks, also after a reload without the sort in the URL.
  await sort(second).selectOption("updated-desc");
  await expect(sort(second)).toHaveValue("updated-desc");
  await second.goto("/");
  await expect(sort(second)).toHaveValue("updated-desc");
});
