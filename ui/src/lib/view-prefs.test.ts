import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { COLLECTION_SORTS, LIBRARY_SORTS, useViewPrefs } from "./view-prefs";

const prefsFor = (params: string, key = "lima.test", options = LIBRARY_SORTS) =>
  renderHook(() => useViewPrefs(key, options, new URLSearchParams(params))).result;

describe("useViewPrefs", () => {
  it("starts on the first sort", () => {
    expect(prefsFor("").current.sort.id).toBe("updated-desc");
  });

  it("lets the URL win over the stored choice", () => {
    localStorage.setItem("lima.test", JSON.stringify({ sortId: "size-desc" }));
    expect(prefsFor("sort=name&order=asc").current.sort.id).toBe("name-asc");
  });

  it("uses the stored choice when the URL has none", () => {
    localStorage.setItem("lima.test", JSON.stringify({ sortId: "size-desc" }));
    expect(prefsFor("").current.sort.id).toBe("size-desc");
  });

  it("falls back to the default for a URL sort that does not exist, not to the stored one", () => {
    localStorage.setItem("lima.test", JSON.stringify({ sortId: "size-desc" }));
    expect(prefsFor("sort=bogus&order=asc").current.sort.id).toBe("updated-desc");
  });

  it("ignores a stored sort the page does not offer", () => {
    localStorage.setItem("lima.test", JSON.stringify({ sortId: "added-desc" }));
    expect(prefsFor("").current.sort.id).toBe("updated-desc");
    expect(prefsFor("", "lima.test", COLLECTION_SORTS).current.sort.id).toBe("added-desc");
  });

  it("chooseSort returns URL changes, clears them for the default, and remembers the pick", () => {
    const result = prefsFor("");
    let changes: Record<string, string | null> = {};
    act(() => {
      changes = result.current.chooseSort("name-desc");
    });
    expect(changes).toEqual({ sort: "name", order: "desc" });
    expect(JSON.parse(localStorage.getItem("lima.test")!)).toEqual({ sortId: "name-desc" });

    act(() => {
      changes = result.current.chooseSort("updated-desc");
    });
    expect(changes).toEqual({ sort: null, order: null });
    expect(JSON.parse(localStorage.getItem("lima.test")!)).toEqual({ sortId: "updated-desc" });
  });

  it("keeps each page's choice separate", () => {
    const a = prefsFor("", "lima.a");
    act(() => {
      a.current.chooseSort("size-asc");
    });
    expect(prefsFor("", "lima.b").current.sort.id).toBe("updated-desc");
    expect(prefsFor("", "lima.a").current.sort.id).toBe("size-asc");
  });
});
