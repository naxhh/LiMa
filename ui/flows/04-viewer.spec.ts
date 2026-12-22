import { expect, test } from "@playwright/test";

import { adminApi, expectPainted, stlFile, uid } from "./helpers";

test("the 3D viewer draws the model", async ({ page, browserName }, testInfo) => {
  // Chromium is given software GL (see the config) and must have WebGL. Headless Firefox on a
  // machine without a GPU or Mesa has none, and then there is no viewer to draw.
  if (browserName === "firefox") {
    await page.goto("/");
    const webgl = await page.evaluate(() => !!document.createElement("canvas").getContext("webgl2"));
    test.skip(!webgl, "this Firefox has no WebGL");
  }

  const api = await adminApi(testInfo);
  const id = await api.project(`Flow viewer ${uid()}`, { files: [stlFile("viewer.stl")] });
  await api.dispose();

  await page.goto(`/projects/${id}`);
  const canvas = page.locator("canvas").first();
  await expect(canvas).toBeVisible();
  await expectPainted(page, canvas);
});
