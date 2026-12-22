import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useLocation } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";

import { mockApi, type ApiCall } from "@/test/api";
import { renderApp } from "@/test/render";
import { SearchPalette } from "./search-palette";

const tag = (id: string, name: string) => ({ id, name, color: "#336699", created_at: "", updated_at: "", project_count: 2 });
const collection = (id: string, name: string, extra = {}) => ({ id, name, project_count: 4, is_favourites: false, can_edit: true, ...extra });

function Where() {
  const l = useLocation();
  return <output data-testid="where">{l.pathname + l.search}</output>;
}

function setup({ initial = "" } = {}) {
  const api = mockApi({
    "GET /api/tags": { items: [tag("t1", "PLA"), tag("t2", "Gift box")], next_cursor: null },
    "GET /api/collections": { items: [collection("c1", "Desk"), collection("c2", "Favourites", { is_favourites: true })] },
    "GET /api/projects": ({ path }: ApiCall) => ({
      items: path.includes("query=benchy") ? [{ id: "p1", name: "3DBenchy", model_formats: ["STL"], main_image_id: null, preview_id: null }] : [],
    }),
  });
  const onOpenChange = vi.fn();
  renderApp(
    <>
      <SearchPalette open onOpenChange={onOpenChange} initial={initial} />
      <Where />
    </>,
  );
  const input = screen.getByRole("combobox");
  return { api, onOpenChange, input, ev: userEvent.setup() };
}

const where = () => screen.getByTestId("where").textContent;

describe("SearchPalette", () => {
  it("Enter searches the library for the words typed and closes", async () => {
    const { ev, input, onOpenChange } = setup();
    await ev.type(input, "red boat{Enter}");
    expect(where()).toBe("/?query=red%20boat");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("Enter on an empty box shows the whole library", async () => {
    const { ev, input } = setup();
    await ev.type(input, "{Enter}");
    expect(where()).toBe("/");
  });

  it("starts from the current query, with a space so a filter can be added right away", () => {
    const { input } = setup({ initial: "boat" });
    expect(input).toHaveValue("boat ");
  });

  it("typing #pl suggests tags and picking one completes the token", async () => {
    const { ev, input } = setup();
    await ev.type(input, "boat #pl");
    const option = await screen.findByRole("option", { name: /PLA/ });
    await ev.click(option);
    expect(input).toHaveValue("boat #PLA ");
  });

  it("a tag with a space is quoted when completed", async () => {
    const { ev, input } = setup();
    await ev.type(input, "#gif");
    await ev.click(await screen.findByRole("option", { name: /Gift box/ }));
    expect(input).toHaveValue('#"Gift box" ');
  });

  it("in: suggests collections, and Favourites completes to in:favourites", async () => {
    const { ev, input } = setup();
    await ev.type(input, "in:");
    expect(await screen.findByRole("option", { name: /Desk/ })).toBeInTheDocument();
    await ev.click(screen.getByRole("option", { name: /Favourites/ }));
    expect(input).toHaveValue("in:favourites ");
  });

  it("format: suggests the model formats", async () => {
    const { ev, input } = setup();
    await ev.type(input, "format:3");
    await ev.click(await screen.findByRole("option", { name: /3MF/ }));
    expect(input).toHaveValue("format:3mf ");
  });

  it("type:tag lists tags and opens the chosen one as a tag search", async () => {
    const { ev, input } = setup();
    await ev.type(input, "type:tag");
    await ev.click(await screen.findByRole("option", { name: /PLA/ }));
    expect(where()).toBe(`/?query=${encodeURIComponent("#PLA")}`);
  });

  it("type:collection lists collections and opens the chosen one", async () => {
    const { ev, input } = setup();
    await ev.type(input, "type:collection des");
    await ev.click(await screen.findByRole("option", { name: /Desk/ }));
    expect(where()).toBe("/collections/c1");
  });

  it("shows matching projects (after a short pause) and opens one", async () => {
    const { ev, input, api } = setup();
    await ev.type(input, "benchy");
    const project = await screen.findByRole("option", { name: /3DBenchy/ });
    // typing did not fire a request per key: the pause waits for the last one
    expect(api.called("GET", "/api/projects").map((c) => c.path)).toEqual(["/api/projects?limit=6&query=benchy"]);
    await ev.click(project);
    expect(where()).toBe("/projects/p1");
  });

  it("with nothing typed, lists the filters; picking one inserts its prefix", async () => {
    const { ev, input } = setup({ initial: "boat" });
    await ev.click(await screen.findByRole("option", { name: /Tag/ }));
    expect(input).toHaveValue("boat #");
  });

  it("Enter on a filter value completes it instead of searching", async () => {
    const { ev, input } = setup();
    await ev.type(input, "is:{Enter}");
    expect(input).toHaveValue("is:fav ");
    expect(where()).toBe("/");
  });
});
