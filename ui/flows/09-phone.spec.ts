import { expect, test } from "@playwright/test";

import { adminApi, pngFile, uid } from "./helpers";

// The phone layout: the bottom nav replaces the header nav, and nothing scrolls sideways.
test.use({ viewport: { width: 390, height: 844 } });

test("at phone width the bottom nav shows and pages do not overflow", async ({ page }, testInfo) => {
  const api = await adminApi(testInfo);
  const id = await api.project(`Flow phone ${uid()} with a name long enough to wrap onto more than one line`, { files: [pngFile()] });
  await api.dispose();

  for (const path of ["/", "/tags", "/collections", `/projects/${id}`]) {
    await page.goto(path);
    // Only one "Main" nav is visible: the fixed bar at the bottom.
    const nav = page.getByRole("navigation", { name: "Main" });
    await expect(nav).toBeVisible();
    await expect(nav.getByRole("link")).toHaveCount(4);
    const box = (await nav.boundingBox())!;
    expect(box.y + box.height).toBeGreaterThan(844 - 5);

    await page.waitForLoadState("networkidle");
    const { scrollWidth, clientWidth } = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
    }));
    expect(scrollWidth, `${path} scrolls sideways`).toBeLessThanOrEqual(clientWidth);
  }

  // The bottom nav works: Tags is one tap away.
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Tags" }).click();
  await expect(page).toHaveURL(/\/tags$/);
});
