import { expect, it } from "vitest";

import { shouldRetry } from "./uploads";

it("retries what may pass, not a refusal or a full disk", () => {
  for (const status of [0, 409, 423, 500, 502, 503]) expect(shouldRetry(status), String(status)).toBe(true);
  for (const status of [400, 404, 413, 507]) expect(shouldRetry(status), String(status)).toBe(false);
});
