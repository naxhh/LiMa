import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { hasZip, useZipPrefs, zipFields } from "./zip-prefs";

describe("hasZip / zipFields", () => {
  it("finds zip files regardless of case", () => {
    expect(hasZip(["a.stl", "Pack.ZIP"])).toBe(true);
    expect(hasZip(["a.stl", "zipper.stl"])).toBe(false);
  });

  it("adds the extract fields only when extracting is on and a zip is present", () => {
    expect(zipFields({ extract: true, keep: true }, ["a.zip"])).toEqual({ extract_zips: true, keep_zips: true });
    expect(zipFields({ extract: true, keep: false }, ["a.zip"])).toEqual({ extract_zips: true, keep_zips: false });
    expect(zipFields({ extract: false, keep: true }, ["a.zip"])).toEqual({});
    expect(zipFields({ extract: true, keep: true }, ["a.stl"])).toEqual({});
  });
});

describe("useZipPrefs", () => {
  it("defaults to off", () => {
    const { result } = renderHook(() => useZipPrefs());
    expect(result.current[0]).toEqual({ extract: false, keep: false });
  });

  it("remembers the choice for the next visit", () => {
    const first = renderHook(() => useZipPrefs());
    act(() => first.result.current[1]({ extract: true, keep: true }));
    expect(first.result.current[0]).toEqual({ extract: true, keep: true });

    const second = renderHook(() => useZipPrefs());
    expect(second.result.current[0]).toEqual({ extract: true, keep: true });
  });

  it("falls back to the defaults when the stored value is corrupt", () => {
    localStorage.setItem("lima.zipExtract", JSON.stringify({ extract: "yes" }));
    expect(renderHook(() => useZipPrefs()).result.current[0]).toEqual({ extract: false, keep: false });
    localStorage.setItem("lima.zipExtract", "not json");
    expect(renderHook(() => useZipPrefs()).result.current[0]).toEqual({ extract: false, keep: false });
  });
});
