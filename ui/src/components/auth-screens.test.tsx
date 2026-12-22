import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { json, mockApi } from "@/test/api";
import { renderApp, user } from "@/test/render";
import { ME_QUERY_KEY } from "@/lib/auth";
import { ChangePasswordScreen, LoginScreen } from "./auth-screens";

describe("LoginScreen", () => {
  const fill = async (ev: ReturnType<typeof userEvent.setup>, name: string, password: string) => {
    if (name) await ev.type(screen.getByLabelText("Username"), name);
    if (password) await ev.type(screen.getByLabelText("Password"), password);
  };

  it("cannot be submitted until both fields have something", async () => {
    mockApi({});
    renderApp(<LoginScreen />);
    const ev = userEvent.setup();
    const submit = screen.getByRole("button", { name: "Sign in" });
    expect(submit).toBeDisabled();
    await fill(ev, "ada", "");
    expect(submit).toBeDisabled();
    await fill(ev, "", "secret");
    expect(submit).toBeEnabled();
  });

  it("a blank username (only spaces) is not enough", async () => {
    mockApi({});
    renderApp(<LoginScreen />);
    const ev = userEvent.setup();
    await fill(ev, "   ", "secret");
    expect(screen.getByRole("button", { name: "Sign in" })).toBeDisabled();
  });

  it("signs in with the credentials and makes the user the current one", async () => {
    const api = mockApi({ "POST /api/auth/login": user("member") });
    const { qc } = renderApp(<LoginScreen />);
    const ev = userEvent.setup();
    await fill(ev, "ada", "secret");
    await ev.click(screen.getByRole("button", { name: "Sign in" }));
    await waitFor(() => expect(qc.getQueryData(ME_QUERY_KEY)).toMatchObject({ id: "u1" }));
    expect(api.calls[0]).toMatchObject({ method: "POST", path: "/api/auth/login", body: { username: "ada", password: "secret" } });
  });

  it("Enter in the password field submits", async () => {
    const api = mockApi({ "POST /api/auth/login": user("member") });
    renderApp(<LoginScreen />);
    const ev = userEvent.setup();
    await fill(ev, "ada", "secret{Enter}");
    await waitFor(() => expect(api.calls).toHaveLength(1));
  });

  it("shows the server's reason when sign in fails, and lets the user try again", async () => {
    mockApi({ "POST /api/auth/login": () => json({ error: { code: "invalid_credentials", message: "Wrong username or password" } }, 401) });
    const { qc } = renderApp(<LoginScreen />);
    const ev = userEvent.setup();
    await fill(ev, "ada", "nope");
    await ev.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Wrong username or password");
    expect(qc.getQueryData(ME_QUERY_KEY)).toBeUndefined();
    expect(screen.getByRole("button", { name: "Sign in" })).toBeEnabled();
  });
});

describe("ChangePasswordScreen", () => {
  const setup = () => {
    const api = mockApi({ "POST /api/auth/change-password": () => new Response(null, { status: 204 }), "GET /api/auth/me": user() });
    renderApp(<ChangePasswordScreen user={user()} />);
    return { api, ev: userEvent.setup() };
  };
  const button = () => screen.getByRole("button", { name: "Change password" });

  it("says who is signed in", () => {
    setup();
    expect(screen.getByText(/Signed in as ada/)).toBeInTheDocument();
  });

  it("needs a current password, a new one of at least 10 characters, and a matching repeat", async () => {
    const { ev } = setup();
    expect(button()).toBeDisabled();
    await ev.type(screen.getByLabelText("Current password"), "old");
    await ev.type(screen.getByLabelText("New password"), "short");
    await ev.type(screen.getByLabelText("Repeat the new password"), "short");
    expect(button()).toBeDisabled();

    await ev.type(screen.getByLabelText("New password"), "123456");
    expect(button()).toBeDisabled(); // the repeat no longer matches
    await ev.type(screen.getByLabelText("Repeat the new password"), "123456");
    expect(button()).toBeEnabled();
  });

  it("points out a repeat that does not match", async () => {
    const { ev } = setup();
    await ev.type(screen.getByLabelText("New password"), "longenough1");
    await ev.type(screen.getByLabelText("Repeat the new password"), "longenough");
    expect(screen.getByText("The passwords don’t match.")).toBeInTheDocument();
  });

  it("sends both passwords", async () => {
    const { api, ev } = setup();
    await ev.type(screen.getByLabelText("Current password"), "old-password");
    await ev.type(screen.getByLabelText("New password"), "a-new-password");
    await ev.type(screen.getByLabelText("Repeat the new password"), "a-new-password");
    await ev.click(button());
    await waitFor(() => expect(api.called("POST", "/api/auth/change-password")).toHaveLength(1));
    expect(api.calls[0].body).toEqual({ current_password: "old-password", new_password: "a-new-password" });
  });
});
