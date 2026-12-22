import { describe, expect, it } from "vitest";

import { formatBytes, formatCount, timeAgo } from "./format";

describe("formatBytes", () => {
  it("shows whole bytes and one decimal above", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1023)).toBe("1023 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(5 * 1024 ** 2)).toBe("5.0 MB");
  });

  it("stops at TB", () => {
    expect(formatBytes(2048 * 1024 ** 4)).toBe("2048.0 TB");
  });

  it("shows a dash for values that are not sizes", () => {
    expect(formatBytes(-1)).toBe("-");
    expect(formatBytes(NaN)).toBe("-");
    expect(formatBytes(Infinity)).toBe("-");
  });
});

describe("timeAgo", () => {
  const now = Date.parse("2026-06-15T12:00:00Z");
  const ago = (ms: number) => new Date(now - ms).toISOString();
  const MIN = 60_000;
  const HOUR = 60 * MIN;
  const DAY = 24 * HOUR;

  it("handles missing and invalid input", () => {
    expect(timeAgo(null, now)).toBe("never");
    expect(timeAgo(undefined, now)).toBe("never");
    expect(timeAgo("not a date", now)).toBe("—");
  });

  it("walks from just now to days", () => {
    expect(timeAgo(ago(10_000), now)).toBe("just now");
    expect(timeAgo(ago(5 * MIN), now)).toBe("5 min ago");
    expect(timeAgo(ago(3 * HOUR), now)).toBe("3 h ago");
    expect(timeAgo(ago(DAY), now)).toBe("yesterday");
    expect(timeAgo(ago(4 * DAY), now)).toBe("4 days ago");
  });

  it("does not show negative time for a date in the future", () => {
    expect(timeAgo(ago(-HOUR), now)).toBe("just now");
  });

  it("falls back to a date after two weeks", () => {
    const old = ago(30 * DAY);
    expect(timeAgo(old, now)).toBe(new Date(old).toLocaleDateString());
  });
});

describe("formatCount", () => {
  it("pluralises and groups thousands", () => {
    expect(formatCount(1, "file")).toBe("1 file");
    expect(formatCount(0, "file")).toBe("0 files");
    expect(formatCount(1200, "file")).toBe(`${(1200).toLocaleString()} files`);
    expect(formatCount(2, "category", "categories")).toBe("2 categories");
  });
});
