import type { ReactElement } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import { AuthUserContext, type AuthUser } from "@/lib/auth";

export const user = (role: AuthUser["role"] = "member"): AuthUser =>
  ({ id: "u1", username: "ada", role, must_change_password: false, preferences: {} }) as AuthUser;

export function newQueryClient() {
  return new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: Infinity }, mutations: { retry: false } } });
}

/** Renders inside the providers the app has: query cache, router and a signed-in user. */
export function renderApp(ui: ReactElement, { role = "member", route = "/", qc = newQueryClient() }: { role?: AuthUser["role"]; route?: string; qc?: QueryClient } = {}) {
  return {
    qc,
    ...render(
      <QueryClientProvider client={qc}>
        <AuthUserContext.Provider value={user(role)}>
          <MemoryRouter initialEntries={[route]}>{ui}</MemoryRouter>
        </AuthUserContext.Provider>
      </QueryClientProvider>,
    ),
  };
}
