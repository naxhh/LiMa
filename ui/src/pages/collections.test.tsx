import { cleanup, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import type { AuthUser } from "@/lib/auth";
import { mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import { CollectionsPage } from "./collections";

// The signed-in user in renderApp is "u1".
const collection = (id: string, name: string, owner_id: string, extra = {}) => ({
  id, name, owner_id, owner: owner_id, description: "", visibility: "shared", is_favourites: false, can_edit: true,
  project_count: 1, covers: [], created_at: "", updated_at: "2026-01-01T00:00:00Z", ...extra,
});
const own = [collection("fav", "Favourites", "u1", { is_favourites: true, visibility: "private" }), collection("desk", "Desk", "u1")];
const others = [collection("upgrades", "Upgrades", "u2")];

async function setup(items: unknown[], role?: AuthUser["role"]) {
  mockApi({ "GET /api/collections": { items } });
  renderApp(<CollectionsPage />, { role });
  await screen.findByRole("heading", { name: "Desk" });
}

const names = () => screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
const toggle = (name: "All" | "Mine") => screen.getByRole("button", { name });

describe("CollectionsPage", () => {
  it("shows everything at first, and only my own (Favourites included) with Mine", async () => {
    await setup([...own, ...others]);
    expect(names()).toEqual(["Favourites", "Desk", "Upgrades"]);
    expect(toggle("All")).toHaveAttribute("aria-pressed", "true");

    await userEvent.click(toggle("Mine"));
    expect(names()).toEqual(["Favourites", "Desk"]);
    expect(screen.getByText(/^2 collections/)).toBeInTheDocument();

    await userEvent.click(toggle("All"));
    expect(names()).toEqual(["Favourites", "Desk", "Upgrades"]);
  });

  it("goes by owner, not edit rights: an admin's Mine leaves out collections they can only manage", async () => {
    await setup([...own, ...others], "admin");
    await userEvent.click(toggle("Mine"));
    expect(names()).toEqual(["Favourites", "Desk"]);
  });

  it("remembers the choice", async () => {
    await setup([...own, ...others]);
    await userEvent.click(toggle("Mine"));
    cleanup();

    await setup([...own, ...others]);
    expect(toggle("Mine")).toHaveAttribute("aria-pressed", "true");
    expect(names()).toEqual(["Favourites", "Desk"]);
  });

  it("has no toggle when every collection is mine", async () => {
    await setup(own);
    expect(screen.queryByRole("button", { name: "Mine" })).not.toBeInTheDocument();
  });
});
