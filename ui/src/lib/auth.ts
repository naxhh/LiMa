import * as React from "react";
import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import type { components } from "@/gen/openapi";
import { ApiError, AUTH_INVALID_EVENT, apiGet, apiJson } from "@/lib/api";

export type AuthUser = components["schemas"]["UserResponse"];

export const ME_QUERY_KEY = ["auth", "me"] as const;

/** The signed-in user, or `null` when there is no session. */
export function useMe() {
  return useQuery({
    queryKey: ME_QUERY_KEY,
    queryFn: async () => {
      try {
        return await apiGet<AuthUser>("/auth/me");
      } catch (e) {
        if (e instanceof ApiError && e.status === 401) return null;
        throw e;
      }
    },
    retry: false,
    staleTime: Infinity,
  });
}

/** Re-reads the session whenever an API call finds it is gone. */
export function useAuthInvalidation() {
  const qc = useQueryClient();
  React.useEffect(() => {
    const onInvalid = () => void qc.invalidateQueries({ queryKey: ME_QUERY_KEY });
    window.addEventListener(AUTH_INVALID_EVENT, onInvalid);
    return () => window.removeEventListener(AUTH_INVALID_EVENT, onInvalid);
  }, [qc]);
}

export const AuthUserContext = React.createContext<AuthUser | null>(null);

/** The signed-in user. Only usable below the auth gate. */
export function useAuthUser(): AuthUser {
  const user = React.useContext(AuthUserContext);
  if (!user) throw new Error("useAuthUser needs a signed-in user");
  return user;
}

/** Changes the password and refreshes the user (the forced-change flag clears). */
export function useChangePassword() {
  const qc = useQueryClient();
  return async (currentPassword: string, newPassword: string) => {
    await apiJson<void>("POST", "/auth/change-password", { current_password: currentPassword, new_password: newPassword });
    await qc.invalidateQueries({ queryKey: ME_QUERY_KEY });
  };
}

/** Forgets everything fetched for the previous user. */
function dropUserData(qc: QueryClient) {
  qc.removeQueries({ predicate: (q) => q.queryKey[0] !== ME_QUERY_KEY[0] });
}

/** Signs in and makes the user the current one. */
export function useLogin() {
  const qc = useQueryClient();
  return async (username: string, password: string) => {
    const user = await apiJson<AuthUser>("POST", "/auth/login", { username, password });
    dropUserData(qc);
    qc.setQueryData(ME_QUERY_KEY, user);
  };
}

/** Signs out and drops everything cached for this user. */
export function useLogout() {
  const qc = useQueryClient();
  return async () => {
    try {
      await apiJson<void>("POST", "/auth/logout");
    } finally {
      dropUserData(qc);
      qc.setQueryData(ME_QUERY_KEY, null);
    }
  };
}

export const MIN_PASSWORD_LENGTH = 10;
