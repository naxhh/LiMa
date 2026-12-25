import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AuthGate } from "./auth-gate";
import { ThemeProvider } from "./theme-provider";
import { UserMenu } from "./user-menu";
import type { Preferences } from "@/lib/preferences";
import { mockApi } from "@/test/api";
import { renderApp, user } from "@/test/render";

const shownTheme = () => document.documentElement.getAttribute("data-theme");

function open(preferences: Preferences) {
  const api = mockApi({ "GET /api/auth/me": { ...user(), preferences }, "PATCH /api/preferences": {} });
  renderApp(
    <ThemeProvider attribute="data-theme" enableSystem>
      <AuthGate>
        <UserMenu />
      </AuthGate>
    </ThemeProvider>,
  );
  return { api, ev: userEvent.setup() };
}

describe("the account's theme", () => {
  beforeEach(() => {
    vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {} }));
    localStorage.setItem("theme", "light");
  });

  it("replaces the theme this browser last used", async () => {
    open({ theme: "dark" });
    await waitFor(() => expect(shownTheme()).toBe("dark"));
  });

  it("leaves this browser's theme alone when the account has none", async () => {
    open({});
    await screen.findByRole("button", { name: /^Account menu/ });
    expect(shownTheme()).toBe("light");
  });

  it("can be switched back and forth, saving each choice", async () => {
    const { api, ev } = open({ theme: "dark" });
    for (const theme of ["light", "dark", "light"]) {
      await ev.click(await screen.findByRole("button", { name: /^Account menu/ }));
      await ev.click(screen.getByRole("menuitem", { name: `Switch to ${theme} theme` }));
      await waitFor(() => expect(api.calls.at(-1)?.body).toEqual({ theme }));
      expect(shownTheme()).toBe(theme);
    }
  });

  it("follows a switch made in another tab without undoing it", async () => {
    open({ theme: "dark" });
    await waitFor(() => expect(shownTheme()).toBe("dark"));
    localStorage.setItem("theme", "light");
    window.dispatchEvent(new StorageEvent("storage", { key: "theme", newValue: "light" }));
    await waitFor(() => expect(shownTheme()).toBe("light"));
    await new Promise((r) => setTimeout(r, 20));
    expect(shownTheme()).toBe("light");
  });
});
