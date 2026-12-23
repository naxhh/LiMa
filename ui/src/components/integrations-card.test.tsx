import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { json, mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import type { Integrations } from "@/lib/integrations";
import { IntegrationsCard } from "./integrations-card";

const none = { configured: false, expires_at: null, expired: false, hint: null };
const nothingKept: Integrations = { bambu: none, thingiverse: none, printables: none };

describe("IntegrationsCard", () => {
  it("lists each site with whether a login is kept, never the token", async () => {
    mockApi({
      "GET /api/integrations": {
        ...nothingKept,
        thingiverse: { configured: true, expires_at: null, expired: false, hint: "9f3a" },
        printables: { configured: true, expires_at: 1_700_000_000, expired: true, hint: "x7Qz" },
      },
    });
    renderApp(<IntegrationsCard />);
    expect(await screen.findByText("…9f3a")).toBeInTheDocument();
    expect(screen.getByText("Expired")).toBeInTheDocument();
    expect(screen.getByText("Connected")).toBeInTheDocument();
    expect(screen.getByText("Not connected")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Replace Thingiverse login" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add MakerWorld (Bambu Lab) login" })).toBeInTheDocument();
  });

  it("says when the MakerWorld login is only in this browser", async () => {
    mockApi({
      "GET /api/integrations": nothingKept,
      "GET /api/integrations/bambu/status": { logged_in: true, expires_at: null },
    });
    renderApp(<IntegrationsCard />);
    expect(await screen.findByText("Signed in on this browser only")).toBeInTheDocument();
    expect(screen.getAllByText("Not connected")).toHaveLength(2);
  });

  it("saves a pasted Thingiverse token and clears the field", async () => {
    let kept = nothingKept;
    const api = mockApi({
      "GET /api/integrations": () => kept,
      "PUT /api/integrations/thingiverse/token": () => {
        kept = { ...nothingKept, thingiverse: { configured: true, expires_at: null, expired: false, hint: "abcd" } };
        return kept.thingiverse;
      },
    });
    renderApp(<IntegrationsCard />);
    const ev = userEvent.setup();
    await ev.click(await screen.findByRole("button", { name: "Add Thingiverse login" }));
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    await ev.type(screen.getByLabelText("Thingiverse token"), "my-app-token");
    await ev.click(save);
    await waitFor(() => expect(screen.getByText("…abcd")).toBeInTheDocument());
    expect(api.called("PUT", "/api/integrations/thingiverse/token")[0].body).toEqual({ token: "my-app-token" });
    expect(screen.queryByLabelText("Thingiverse token")).not.toBeInTheDocument();
  });

  it("shows why a token was refused and keeps the form open", async () => {
    mockApi({
      "GET /api/integrations": nothingKept,
      "PUT /api/integrations/printables/token": json({ error: { code: "printables_token_expired", message: "That Printables token has expired." } }, 400),
    });
    renderApp(<IntegrationsCard />);
    const ev = userEvent.setup();
    await ev.click(await screen.findByRole("button", { name: "Add Printables login" }));
    await ev.type(screen.getByLabelText("Printables token"), "old");
    await ev.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("That Printables token has expired.");
    expect(screen.getByLabelText("Printables token")).toBeInTheDocument();
  });

  it("removes a login", async () => {
    let kept: Integrations = { ...nothingKept, printables: { configured: true, expires_at: null, expired: false, hint: "x7Qz" } };
    const api = mockApi({
      "GET /api/integrations": () => kept,
      "DELETE /api/integrations/printables/token": () => {
        kept = nothingKept;
        return new Response(null, { status: 204 });
      },
    });
    renderApp(<IntegrationsCard />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Remove Printables login" }));
    await waitFor(() => expect(screen.queryByText("…x7Qz")).not.toBeInTheDocument());
    expect(api.called("DELETE", "/api/integrations/printables/token")).toHaveLength(1);
  });

  it("is not shown to viewers, who can't import", () => {
    const api = mockApi({});
    renderApp(<IntegrationsCard />, { role: "viewer" });
    expect(screen.queryByText("Site logins")).not.toBeInTheDocument();
    expect(api.calls).toHaveLength(0);
  });
});
