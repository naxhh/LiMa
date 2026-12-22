import * as React from "react";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import { useSelection } from "@/lib/selection";
import { BulkBar } from "./bulk-bar";

vi.mock("sonner", () => ({ toast: Object.assign(vi.fn(), { error: vi.fn(), success: vi.fn(), loading: vi.fn() }) }));

const IDS = ["a", "b", "c", "d"];
const ok = { affected: 1, trash_ids: [], failed: [] };

function routes(trashDays = 0) {
  return mockApi({
    "POST /api/projects/bulk": ok,
    "GET /api/projects": { items: [] },
    "GET /api/tags": { items: [{ id: "t1", name: "PLA", color: "#123456", created_at: "", updated_at: "", project_count: 1 }], next_cursor: null },
    "GET /api/collections": {
      items: [
        { id: "fav", name: "Favourites", is_favourites: true, can_edit: true, project_count: 0 },
        { id: "c1", name: "Desk", is_favourites: false, can_edit: true, project_count: 2 },
        { id: "c2", name: "Not mine", is_favourites: false, can_edit: false, project_count: 2 },
      ],
    },
    "GET /api/trash": { items: [], retention_days: trashDays },
  });
}

type Role = "viewer" | "member" | "admin";

/** The real selection hook drives the bar, the way the library page does; its state is shown for asserting. */
function Harness({ selected, total, start }: { selected: string[]; total: number | null; start: boolean }) {
  const selection = useSelection(IDS);
  React.useEffect(() => {
    if (!start) return;
    selection.start();
    for (const id of selected) selection.toggle(id, false);
    // once, on mount
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <>
      <BulkBar selection={selection} total={total} />
      <output data-testid="active">{String(selection.active)}</output>
      <output data-testid="ids">{selection.ids.join(",")}</output>
      <button type="button" onClick={() => selection.toggle("c", false)}>
        pick c
      </button>
    </>
  );
}

function setup({ selected = ["a", "b"], total = IDS.length as number | null, role = "member" as Role, trashDays = 0, start = true } = {}) {
  const api = routes(trashDays);
  renderApp(<Harness selected={selected} total={total} start={start} />, { role });
  return { api, ev: userEvent.setup() };
}

const ids = () => screen.getByTestId("ids").textContent;
const active = () => screen.getByTestId("active").textContent;
const bar = () => screen.getByRole("toolbar", { name: "Selected projects" });
const bulkBody = (api: ReturnType<typeof routes>) => api.calls.find((c) => c.path === "/api/projects/bulk")?.body;

describe("BulkBar", () => {
  it("is not shown outside selection mode", () => {
    setup({ start: false });
    expect(screen.queryByRole("toolbar")).not.toBeInTheDocument();
  });

  it("shows how many are selected and disables the actions at zero", async () => {
    const { ev } = setup({ selected: [] });
    expect(within(bar()).getByText("0")).toBeInTheDocument();
    for (const name of ["Tags", "Collection", "Favourite", "Download", "Delete"]) expect(screen.getByRole("button", { name })).toBeDisabled();
    await ev.click(screen.getByRole("button", { name: "pick c" }));
    expect(within(bar()).getByText("1")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tags" })).toBeEnabled();
  });

  it("the select-all button says how many it will select and turns into None once all are chosen", async () => {
    const { ev } = setup();
    await ev.click(screen.getByRole("button", { name: "Select all 4" }));
    expect(ids()).toBe("a,b,c,d");
    await ev.click(screen.getByRole("button", { name: "Select none" }));
    expect(ids()).toBe("");
  });

  it("a viewer only sees what they can do: no tags, collections or delete", () => {
    setup({ role: "viewer" });
    expect(screen.queryByRole("button", { name: "Tags" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Collection" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Favourite" })).toBeInTheDocument();
  });

  it("Favourite > Add to favourites sends the selected ids and leaves selection mode", async () => {
    const { api, ev } = setup({ selected: ["b", "d"] });
    await ev.click(screen.getByRole("button", { name: "Favourite" }));
    await ev.click(await screen.findByRole("menuitem", { name: "Add to favourites" }));
    await waitFor(() => expect(api.called("POST", "/api/projects/bulk")).toHaveLength(1));
    expect(bulkBody(api)).toEqual({ project_ids: ["b", "d"], action: "favourite" });
    await waitFor(() => expect(active()).toBe("false"));
  });

  it("the tags dialog parses the comma list and adds or removes those tags", async () => {
    const { api, ev } = setup();
    await ev.click(screen.getByRole("button", { name: "Tags" }));
    const dialog = await screen.findByRole("dialog", { name: "Tags for 2 projects" });
    const add = within(dialog).getByRole("button", { name: "Add" });
    expect(add).toBeDisabled();
    await ev.type(within(dialog).getByRole("textbox"), " PLA ,, gift ");
    await ev.click(add);
    await waitFor(() => expect(api.called("POST", "/api/projects/bulk")).toHaveLength(1));
    expect(bulkBody(api)).toEqual({ project_ids: ["a", "b"], action: "add_tags", tags: ["PLA", "gift"] });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("tag suggestions fill in the name being typed", async () => {
    const { ev } = setup();
    await ev.click(screen.getByRole("button", { name: "Tags" }));
    const dialog = await screen.findByRole("dialog");
    await ev.type(within(dialog).getByRole("textbox"), "gift, pl");
    await ev.click(await within(dialog).findByRole("button", { name: "PLA" }));
    expect(within(dialog).getByRole("textbox")).toHaveValue("gift, PLA, ");
  });

  it("the collections dialog lists only collections the user can edit, with Favourites first", async () => {
    const { api, ev } = setup();
    await ev.click(screen.getByRole("button", { name: "Collection" }));
    const dialog = await screen.findByRole("dialog", { name: "Collections for 2 projects" });
    await waitFor(() => expect(within(dialog).getByText("Desk")).toBeInTheDocument());
    expect(within(dialog).queryByText("Not mine")).not.toBeInTheDocument();
    const rows = within(dialog).getAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("Favourites");
    await ev.click(within(rows[1]).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(api.called("POST", "/api/projects/bulk")).toHaveLength(1));
    expect(bulkBody(api)).toMatchObject({ action: "add_to_collection", collection_id: "c1" });
  });

  it("a member can only move to the trash, and the dialog says for how long", async () => {
    const { api, ev } = setup({ trashDays: 30 });
    await ev.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog", { name: "Remove 2 projects?" });
    await waitFor(() => expect(within(dialog).getByText(/for 30 days/)).toBeInTheDocument());
    expect(within(dialog).queryByRole("button", { name: /Remove from LiMa/ })).not.toBeInTheDocument();
    await ev.click(within(dialog).getByRole("button", { name: /Move to trash/ }));
    await waitFor(() => expect(api.called("POST", "/api/projects/bulk")).toHaveLength(1));
    expect(bulkBody(api)).toMatchObject({ action: "delete", project_ids: ["a", "b"] });
  });

  it("with the trash off a member gets no way to delete for good", async () => {
    const { ev } = setup({ trashDays: 0 });
    await ev.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("button", { name: /Delete files|Move to trash|Remove from LiMa/ })).not.toBeInTheDocument();
  });

  it("an admin can also remove the projects from LiMa and keep the files", async () => {
    const { api, ev } = setup({ role: "admin" });
    await ev.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = await screen.findByRole("dialog");
    await ev.click(within(dialog).getByRole("button", { name: /Remove from LiMa/ }));
    await waitFor(() => expect(api.called("POST", "/api/projects/bulk")).toHaveLength(1));
    expect(bulkBody(api)).toMatchObject({ action: "remove_keep_files" });
  });

  it("Done leaves selection mode", async () => {
    const { ev } = setup();
    await ev.click(screen.getByRole("button", { name: "Done selecting" }));
    expect(active()).toBe("false");
    expect(screen.queryByRole("toolbar")).not.toBeInTheDocument();
  });
});
