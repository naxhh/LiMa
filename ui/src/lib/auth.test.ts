import { describe, expect, it } from "vitest";

import { can } from "./auth";

describe("can", () => {
  it("viewers can do nothing that changes content", () => {
    expect(can("viewer", "edit")).toBe(false);
    expect(can("viewer", "admin")).toBe(false);
  });

  it("members edit but do not administer", () => {
    expect(can("member", "edit")).toBe(true);
    expect(can("member", "admin")).toBe(false);
  });

  it("admins can do everything", () => {
    expect(can("admin", "edit")).toBe(true);
    expect(can("admin", "admin")).toBe(true);
  });
});
