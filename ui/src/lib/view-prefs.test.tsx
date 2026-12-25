import type { ReactNode } from "react";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { AuthUserContext } from "./auth";
import type { Preferences } from "./preferences";
import { COLLECTION_SORTS, LIBRARY_SORTS, useViewPrefs } from "./view-prefs";
import { mockApi } from "@/test/api";
import { newQueryClient, user } from "@/test/render";

function prefsFor(params: string, preferences: Preferences = {}, key: "library_sort" | "collection_sort" = "library_sort") {
  const qc = newQueryClient();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={qc}>
      <AuthUserContext.Provider value={{ ...user(), preferences }}>{children}</AuthUserContext.Provider>
    </QueryClientProvider>
  );
  const options = key === "library_sort" ? LIBRARY_SORTS : COLLECTION_SORTS;
  return renderHook(({ url }) => useViewPrefs(key, options, new URLSearchParams(url)), { wrapper, initialProps: { url: params } });
}

describe("useViewPrefs", () => {
  it("starts on the first sort", () => {
    expect(prefsFor("").result.current.sort.id).toBe("updated-desc");
  });

  it("lets the URL win over the user's choice", () => {
    expect(prefsFor("sort=name&order=asc", { library_sort: "size-desc" }).result.current.sort.id).toBe("name-asc");
  });

  it("uses the user's choice for that kind of page when the URL has none", () => {
    const preferences = { library_sort: "size-desc", collection_sort: "added-asc" };
    expect(prefsFor("", preferences).result.current.sort.id).toBe("size-desc");
    expect(prefsFor("", preferences, "collection_sort").result.current.sort.id).toBe("added-asc");
  });

  it("falls back to the default for a URL sort that does not exist, not to the user's choice", () => {
    expect(prefsFor("sort=bogus&order=asc", { library_sort: "size-desc" }).result.current.sort.id).toBe("updated-desc");
  });

  it("ignores a stored sort the page does not offer", () => {
    expect(prefsFor("", { library_sort: "added-desc" }).result.current.sort.id).toBe("updated-desc");
  });

  it("chooseSort saves the choice and applies it, also when going back to the default", async () => {
    const api = mockApi({ "PATCH /api/preferences": {} });
    const { result, rerender } = prefsFor("", { library_sort: "size-desc" });
    let changes: Record<string, string> = {};
    act(() => {
      changes = result.current.chooseSort("updated-desc");
    });
    rerender({ url: new URLSearchParams(changes).toString() });
    expect(result.current.sort.id).toBe("updated-desc");
    await waitFor(() => expect(api.calls.map((c) => c.body)).toEqual([{ library_sort: "updated-desc" }]));
  });
});
