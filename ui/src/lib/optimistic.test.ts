import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";

import { patchProjects, restoreSnapshot, takeSnapshot, type ProjectLike } from "./optimistic";

const project = (id: string, extra: Partial<ProjectLike> = {}): ProjectLike => ({
  id,
  name: `Project ${id}`,
  description: "",
  tags: [],
  collections: [],
  is_favourite: false,
  ...extra,
});

function seeded() {
  const qc = new QueryClient();
  qc.setQueryData(["project", "a"], project("a"));
  qc.setQueryData(["project", "b"], project("b"));
  qc.setQueryData(["projects", { query: "" }], { pages: [{ items: [project("a"), project("b")] }, { items: [project("c")] }], pageParams: [null, "p2"] });
  qc.setQueryData(["collection", "col1", "default"], { id: "col1", projects: [project("a"), project("c")], project_count: 2 });
  return qc;
}

const favourite = <T extends ProjectLike>(p: T): T => ({ ...p, is_favourite: true });

describe("patchProjects", () => {
  it("changes every cached copy of every project: detail, infinite lists and collection pages", () => {
    const qc = seeded();
    patchProjects(qc, favourite);
    expect(qc.getQueryData<ProjectLike>(["project", "a"])?.is_favourite).toBe(true);
    expect(qc.getQueryData<ProjectLike>(["project", "b"])?.is_favourite).toBe(true);
    const list = qc.getQueryData<{ pages: { items: ProjectLike[] }[] }>(["projects", { query: "" }])!;
    expect(list.pages.flatMap((p) => p.items).every((p) => p.is_favourite)).toBe(true);
    const col = qc.getQueryData<{ projects: ProjectLike[] }>(["collection", "col1", "default"])!;
    expect(col.projects.every((p) => p.is_favourite)).toBe(true);
  });

  it("with a project id, leaves the other projects alone", () => {
    const qc = seeded();
    patchProjects(qc, favourite, "a");
    expect(qc.getQueryData<ProjectLike>(["project", "a"])?.is_favourite).toBe(true);
    expect(qc.getQueryData<ProjectLike>(["project", "b"])?.is_favourite).toBe(false);
    const list = qc.getQueryData<{ pages: { items: ProjectLike[] }[] }>(["projects", { query: "" }])!;
    expect(list.pages.flatMap((p) => p.items).map((p) => p.is_favourite)).toEqual([true, false, false]);
  });

  it("returning null removes the project from lists and collection pages and fixes the count", () => {
    const qc = seeded();
    patchProjects(qc, () => null, "a");
    const list = qc.getQueryData<{ pages: { items: ProjectLike[] }[] }>(["projects", { query: "" }])!;
    expect(list.pages.flatMap((p) => p.items).map((p) => p.id)).toEqual(["b", "c"]);
    const col = qc.getQueryData<{ projects: ProjectLike[]; project_count: number }>(["collection", "col1", "default"])!;
    expect(col.projects.map((p) => p.id)).toEqual(["c"]);
    expect(col.project_count).toBe(1);
    // The detail page keeps its data: there is nothing to show instead.
    expect(qc.getQueryData<ProjectLike>(["project", "a"])?.id).toBe("a");
  });

  it("keeps the age of a list it patched, so a patch does not look like a fresh fetch", () => {
    const qc = seeded();
    const before = qc.getQueryState(["projects", { query: "" }])!.dataUpdatedAt;
    patchProjects(qc, favourite);
    expect(qc.getQueryState(["projects", { query: "" }])!.dataUpdatedAt).toBe(before);
  });

  it("leaves a list that is not yet loaded alone", () => {
    const qc = new QueryClient();
    qc.setQueryData(["projects", {}], "not pages");
    expect(() => patchProjects(qc, favourite)).not.toThrow();
  });
});

describe("snapshots", () => {
  it("restoring puts back what an optimistic change overwrote", async () => {
    const qc = seeded();
    const snap = await takeSnapshot(qc, [["project"], ["projects"]]);
    patchProjects(qc, favourite);
    restoreSnapshot(qc, snap);
    expect(qc.getQueryData<ProjectLike>(["project", "a"])?.is_favourite).toBe(false);
    const list = qc.getQueryData<{ pages: { items: ProjectLike[] }[] }>(["projects", { query: "" }])!;
    expect(list.pages.flatMap((p) => p.items).some((p) => p.is_favourite)).toBe(false);
  });
});
