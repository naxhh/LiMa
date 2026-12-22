import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useLocation } from "react-router-dom";
import { describe, expect, it, vi } from "vitest";

import { mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import { ProjectCard, type ProjectListItem } from "./project-card";

vi.mock("sonner", () => ({ toast: Object.assign(vi.fn(), { error: vi.fn(), success: vi.fn(), loading: vi.fn() }) }));

const tag = (n: number) => ({ id: `t${n}`, name: `tag${n}`, color: "#336699" });

const project = (extra: Partial<ProjectListItem> = {}): ProjectListItem => ({
  id: "p1",
  name: "Benchy",
  description: "",
  folder_path: "benchy",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: new Date(Date.now() - 3 * 3600_000).toISOString(),
  main_image_id: null,
  preview_id: null,
  asset_count: 3,
  image_count: 2,
  model_count: 1,
  model_formats: ["STL", "3MF"],
  total_bytes: 1536,
  is_favourite: false,
  tags: [],
  collections: [],
  ...extra,
});

function Where() {
  const l = useLocation();
  return <output data-testid="where">{l.pathname}</output>;
}

function setup(p: ProjectListItem, props: Partial<React.ComponentProps<typeof ProjectCard>> = {}, role: "viewer" | "member" | "admin" = "member") {
  const api = mockApi({ "PUT /api/projects/p1/favourite": () => new Response(null, { status: 204 }), "DELETE /api/projects/p1/favourite": () => new Response(null, { status: 204 }), "GET /api/projects": { items: [] } });
  renderApp(
    <>
      <ProjectCard project={p} {...props} />
      <Where />
    </>,
    { role },
  );
  return { api, ev: userEvent.setup() };
}

/** The tile itself; the download button is a link too. */
const cardLink = () => screen.getByRole("heading", { name: "Benchy" }).closest("a")!;

describe("ProjectCard", () => {
  it("shows the name, formats, file count and size, and links to the project", () => {
    setup(project());
    expect(screen.getByRole("heading", { name: "Benchy" })).toBeInTheDocument();
    expect(screen.getByText("STL")).toBeInTheDocument();
    expect(screen.getByText("3MF")).toBeInTheDocument();
    expect(screen.getByText("3 files · 1.5 KB")).toBeInTheDocument();
    expect(screen.getByText("3 h ago")).toBeInTheDocument();
    expect(cardLink()).toHaveAttribute("href", "/projects/p1");
  });

  it("uses the singular for one file and one image", () => {
    setup(project({ asset_count: 1, image_count: 1 }));
    expect(screen.getByText(/^1 file ·/)).toBeInTheDocument();
    expect(screen.getByText("1 image")).toBeInTheDocument();
  });

  it("shows three tags and a +N for the rest", () => {
    setup(project({ tags: [1, 2, 3, 4, 5].map(tag) }));
    expect(screen.getAllByText(/^tag\d$/).map((e) => e.textContent)).toEqual(["tag1", "tag2", "tag3"]);
    expect(screen.getByText("+2")).toBeInTheDocument();
  });

  it("a click opens the project and tells the list, so j/k can step through it", async () => {
    const onOpen = vi.fn();
    const { ev } = setup(project(), { onOpen });
    await ev.click(cardLink());
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("where")).toHaveTextContent("/projects/p1");
  });

  it("while selecting, a click toggles instead of opening, and shift asks for a range", async () => {
    const onToggle = vi.fn();
    const onOpen = vi.fn();
    const { ev } = setup(project(), { selection: { selected: false, onToggle }, onOpen });
    const link = cardLink();
    expect(link).toHaveAttribute("aria-pressed", "false");
    await ev.click(link);
    expect(onToggle).toHaveBeenLastCalledWith(false);
    await ev.keyboard("{Shift>}");
    await ev.click(link);
    await ev.keyboard("{/Shift}");
    expect(onToggle).toHaveBeenLastCalledWith(true);
    expect(onOpen).not.toHaveBeenCalled();
    expect(screen.getByTestId("where")).toHaveTextContent("/");
    expect(screen.getByTestId("where")).not.toHaveTextContent("/projects");
  });

  it("while selecting, the quick actions are gone and the selected state is exposed", () => {
    setup(project({ asset_count: 2 }), { selection: { selected: true, onToggle: vi.fn() } });
    expect(cardLink()).toHaveAttribute("aria-pressed", "true");
    // hidden with CSS, so check the class rather than presence
    expect(screen.getByRole("button", { name: "Add to favourites" }).closest(".pointer-events-none")).toHaveClass("hidden");
  });

  it("the star sends a favourite request and does not open the project", async () => {
    const { api, ev } = setup(project());
    await ev.click(screen.getByRole("button", { name: "Add to favourites" }));
    await waitFor(() => expect(api.called("PUT", "/api/projects/p1/favourite")).toHaveLength(1));
    expect(screen.getByTestId("where")).not.toHaveTextContent("/projects");
  });

  it("a starred project offers to unstar", async () => {
    const { api, ev } = setup(project({ is_favourite: true }));
    await ev.click(screen.getByRole("button", { name: "Remove from favourites" }));
    await waitFor(() => expect(api.called("DELETE", "/api/projects/p1/favourite")).toHaveLength(1));
  });

  it("members get the tags and collections buttons, viewers do not", () => {
    setup(project(), {}, "viewer");
    expect(screen.queryByRole("button", { name: /^Tags for/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Collections for/ })).not.toBeInTheDocument();
  });

  it("the tags button opens the tag picker", async () => {
    mockApi({ "GET /api/tags": { items: [], next_cursor: null } });
    const { ev } = setup(project());
    await ev.click(screen.getByRole("button", { name: "Tags for Benchy" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("offers the zip download only when the project has files", () => {
    setup(project({ asset_count: 0 }));
    expect(screen.queryByRole("link", { name: /Download all files/ })).not.toBeInTheDocument();
  });

  it("links the download to the project's zip", () => {
    setup(project());
    expect(screen.getByRole("link", { name: "Download all files of Benchy" })).toHaveAttribute("href", "/api/projects/p1/download");
  });

  it("the remove button appears only when asked for, with its label, and calls back", async () => {
    const onRemove = vi.fn();
    const { ev } = setup(project(), { onRemove, removeLabel: "Remove from collection" });
    await ev.click(screen.getByRole("button", { name: "Remove from collection: Benchy" }));
    expect(onRemove).toHaveBeenCalledTimes(1);
  });

  it("has no remove button by default", () => {
    setup(project());
    expect(screen.queryByRole("button", { name: /^Remove:/ })).not.toBeInTheDocument();
  });

  it("falls back to a placeholder when the project has no image and no model preview", () => {
    setup(project({ image_count: 0 }));
    expect(screen.getByText("no image")).toBeInTheDocument();
    expect(document.querySelector("img")).toBeNull();
  });

  it("shows a model preview as the cover when there is no image", () => {
    setup(project({ image_count: 0, preview_id: "a9" }));
    expect(screen.getByText("model preview")).toBeInTheDocument();
  });
});
