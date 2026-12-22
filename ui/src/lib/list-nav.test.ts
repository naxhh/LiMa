import { describe, expect, it, vi } from "vitest";

import { lastList, rememberList } from "./list-nav";

describe("list navigation memory", () => {
  it("returns what was remembered", () => {
    rememberList("/?query=boat", ["a", "b"]);
    expect(lastList()).toEqual({ url: "/?query=boat", ids: ["a", "b"] });
  });

  it("is null before anything was remembered", () => {
    expect(lastList()).toBeNull();
  });

  it("ignores stored data of the wrong shape or that is not JSON", () => {
    sessionStorage.setItem("lima.list-nav", JSON.stringify({ url: 1, ids: "x" }));
    expect(lastList()).toBeNull();
    sessionStorage.setItem("lima.list-nav", "{oops");
    expect(lastList()).toBeNull();
  });

  it("survives storage that throws", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(() => rememberList("/", ["a"])).not.toThrow();
    expect(lastList()).toBeNull();
  });
});
