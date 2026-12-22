import { describe, expect, it } from "vitest";

import { mockApi, type ApiCall } from "@/test/api";
import { ApiError } from "./api";
import { apiErrorMessage, fetchAllTags, matchTags, tagTextColor, type Tag } from "./tags";

const tag = (name: string, id = name): Tag => ({ id, name, color: "#000000", created_at: "", updated_at: "", project_count: 1 });

describe("matchTags", () => {
  const tags = [tag("Benchy"), tag("Desk organiser"), tag("PLA"), tag("Display")];

  it("returns everything for a blank query", () => {
    expect(matchTags(tags, "  ")).toEqual(tags);
  });

  it("ranks names that start with the query before names that merely contain it", () => {
    expect(matchTags(tags, "d").map((t) => t.name)).toEqual(["Desk organiser", "Display"]);
    expect(matchTags(tags, "s").map((t) => t.name)).toEqual(["Desk organiser", "Display"]);
    expect(matchTags([tag("xpla"), tag("pla-fast")], "pla").map((t) => t.name)).toEqual(["pla-fast", "xpla"]);
  });

  it("is case-insensitive and drops non-matches", () => {
    expect(matchTags(tags, "PLA").map((t) => t.name)).toEqual(["PLA", "Display"]);
    expect(matchTags(tags, "zzz")).toEqual([]);
  });
});

describe("tagTextColor", () => {
  it("picks dark text on light colors and light text on dark colors", () => {
    expect(tagTextColor("#FFFFFF")).toBe("#111");
    expect(tagTextColor("#FFB547")).toBe("#111");
    expect(tagTextColor("#000000")).toBe("#fff");
    expect(tagTextColor("#6366F1")).toBe("#fff");
  });

  it("accepts a missing # and falls back to white text for garbage", () => {
    expect(tagTextColor("ffffff")).toBe("#111");
    expect(tagTextColor("red")).toBe("#fff");
  });
});

describe("apiErrorMessage", () => {
  it("prefers the server's message", () => {
    expect(apiErrorMessage(new ApiError(409, { error: { message: "Tag exists" } }))).toBe("Tag exists");
  });

  it("falls back to the status, then to a plain Error's message", () => {
    expect(apiErrorMessage(new ApiError(500, null))).toBe("Request failed (500)");
    expect(apiErrorMessage(new ApiError(502, "<html>"))).toBe("Request failed (502)");
    expect(apiErrorMessage(new Error("network down"))).toBe("network down");
    expect(apiErrorMessage("weird")).toBe("Request failed");
  });
});

describe("fetchAllTags", () => {
  it("follows the cursor until the last page and sorts by name ignoring case", async () => {
    const page = (names: string[]) => names.map((n) => tag(n));
    const first = Array.from({ length: 200 }, (_, i) => `t${String(i).padStart(3, "0")}`);
    const api = mockApi({
      "GET /api/tags": ({ path }: ApiCall) =>
        path.includes("cursor=c1") ? { items: page(["apple", "Zed"]), next_cursor: null } : { items: page(first), next_cursor: "c1" },
    });
    const all = await fetchAllTags();
    expect(api.calls).toHaveLength(2);
    expect(all).toHaveLength(202);
    expect(all[0].name).toBe("apple");
    expect(all[all.length - 1].name).toBe("Zed");
  });
});
