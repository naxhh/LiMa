import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import { ImportUrlDialog } from "./import-url-dialog";

const url = "https://www.printables.com/model/1-boat";
const preview = {
  source: "printables",
  source_id: "1",
  url,
  name: "Boat",
  description: "",
  author: null,
  license: null,
  tags: [],
  images: [],
  files: [{ id: "stl:1", name: "boat.stl", size: 10, kind: "model", group: null }],
  login_required: true,
  logged_in: false,
};

async function fetchPreview(loggedIn: boolean) {
  mockApi({ "POST /api/imports/preview": { ...preview, logged_in: loggedIn } });
  renderApp(<ImportUrlDialog open />);
  const ev = userEvent.setup();
  await ev.type(screen.getByPlaceholderText(/model or collection link/), url);
  await ev.click(screen.getByRole("button", { name: "Fetch" }));
  await screen.findByText("boat.stl");
  return ev;
}

describe("ImportUrlDialog with a Printables model", () => {
  it("says where to add the login, only while files are ticked", async () => {
    const ev = await fetchPreview(false);
    expect(screen.getByRole("note")).toHaveTextContent("Printables needs your login");
    expect(screen.getByRole("link", { name: "Profile → Site logins" })).toHaveAttribute("href", "/profile");
    expect(screen.getByRole("button", { name: "Import" })).toBeEnabled();
    await ev.click(screen.getByLabelText(/boat.stl/));
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });

  it("says nothing when LiMa has a login", async () => {
    await fetchPreview(true);
    expect(screen.queryByRole("note")).not.toBeInTheDocument();
  });
});
