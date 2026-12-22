import { act, renderHook, waitFor } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { toast } from "sonner";
import { describe, expect, it, vi } from "vitest";

import { json, mockApi } from "@/test/api";
import { newQueryClient } from "@/test/render";
import { useBulkAction } from "./bulk";
import type { ProjectLike } from "./optimistic";

vi.mock("sonner", () => ({ toast: Object.assign(vi.fn(), { error: vi.fn(), success: vi.fn(), loading: vi.fn() }) }));

const project = (id: string, extra: Partial<ProjectLike> = {}): ProjectLike => ({
  id,
  name: id,
  description: "",
  tags: [],
  collections: [],
  is_favourite: false,
  ...extra,
});

const ok = { affected: 2, trash_ids: [], failed: [] };

function setup() {
  const qc = newQueryClient();
  qc.setQueryData(["tags"], [{ id: "t1", name: "PLA", color: "#112233" }]);
  qc.setQueryData(["projects", { query: "" }], {
    pages: [{ items: [project("a", { tags: [{ id: "t1", name: "PLA", color: "#112233" }] }), project("b"), project("c")] }],
    pageParams: [null],
  });
  const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={qc}>{children}</QueryClientProvider>;
  const onDone = vi.fn();
  const { result } = renderHook(() => useBulkAction(onDone), { wrapper });
  const items = () => qc.getQueryData<{ pages: { items: ProjectLike[] }[] }>(["projects", { query: "" }])!.pages[0].items;
  return { qc, result, onDone, items };
}

describe("useBulkAction", () => {
  it("posts the ids with the action", async () => {
    const api = mockApi({ "POST /api/projects/bulk": ok });
    const { result } = setup();
    await act(() => result.current.mutateAsync({ action: "favourite", ids: ["a", "b"] }));
    expect(api.calls[0]).toMatchObject({ method: "POST", path: "/api/projects/bulk", body: { project_ids: ["a", "b"], action: "favourite" } });
  });

  it("shows the change in the list before the server answers", async () => {
    let release = () => {};
    const gate = new Promise<void>((r) => (release = r));
    mockApi({
      "POST /api/projects/bulk": async () => {
        await gate;
        return ok;
      },
      "GET /api/projects": { items: [] },
    });
    const { result, items } = setup();
    act(() => result.current.mutate({ action: "favourite", ids: ["b", "c"] }));
    await waitFor(() => expect(items().map((p) => p.is_favourite)).toEqual([false, true, true]));
    expect(result.current.isPending).toBe(true);
    release();
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
  });

  it("adding tags reuses a known tag's color, skips tags the project has, and gives new tags a placeholder", async () => {
    mockApi({ "POST /api/projects/bulk": ok });
    const { result, items } = setup();
    await act(() => result.current.mutateAsync({ action: "add_tags", tags: ["pla", "Gift"], ids: ["a", "b"] }));
    const [a, b] = items();
    expect(a.tags.map((t) => t.name)).toEqual(["PLA", "Gift"]);
    expect(b.tags).toEqual([
      { id: "t1", name: "PLA", color: "#112233" },
      { id: "pending:Gift", name: "Gift", color: "#64748B" },
    ]);
  });

  it("removing tags ignores case", async () => {
    mockApi({ "POST /api/projects/bulk": ok });
    const { result, items } = setup();
    await act(() => result.current.mutateAsync({ action: "remove_tags", tags: ["pla"], ids: ["a"] }));
    expect(items()[0].tags).toEqual([]);
  });

  it("deleting removes the projects from the list and offers Undo from the trash", async () => {
    mockApi({ "POST /api/projects/bulk": { affected: 2, trash_ids: ["x1", "x2"], failed: [] } });
    const { result, items, onDone } = setup();
    await act(() => result.current.mutateAsync({ action: "delete", ids: ["a", "c"] }));
    expect(items().map((p) => p.id)).toEqual(["b"]);
    expect(onDone).toHaveBeenCalled();
    expect(toast).toHaveBeenCalledWith("Moved 2 projects to the trash", expect.objectContaining({ action: expect.objectContaining({ label: "Undo" }) }));
  });

  it("puts the list back and says so when the server refuses", async () => {
    mockApi({ "POST /api/projects/bulk": () => json({ error: { message: "Not allowed" } }, 403), "GET /api/projects": { items: [] } });
    const { result, items, onDone } = setup();
    await act(async () => {
      await result.current.mutateAsync({ action: "delete", ids: ["a", "b"] }).catch(() => {});
    });
    expect(items().map((p) => p.id)).toEqual(["a", "b", "c"]);
    expect(toast.error).toHaveBeenCalledWith("Couldn't delete", { description: "Not allowed. The change was undone." });
    expect(onDone).not.toHaveBeenCalled();
  });

  it("reports the projects the server could not change", async () => {
    mockApi({ "POST /api/projects/bulk": { affected: 1, trash_ids: [], failed: ["b"] } });
    const { result } = setup();
    await act(() => result.current.mutateAsync({ action: "favourite", ids: ["a", "b"] }));
    expect(toast.error).toHaveBeenCalledWith("1 project couldn't be changed");
  });
});
