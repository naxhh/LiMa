import { useQuery, useQueryClient } from "@tanstack/react-query";

import type { components } from "@/gen/openapi";
import { apiGet, apiJson } from "@/lib/api";
import type { Role } from "@/lib/auth";

export type UserSummary = components["schemas"]["UserSummaryResponse"];
export type CreatedUser = components["schemas"]["CreateUserResponse"];

export const USERS_KEY = ["users"] as const;

export const ROLES: { role: Role; label: string; hint: string }[] = [
  { role: "admin", label: "Admin", hint: "Everything, including users, sync and backups" },
  { role: "member", label: "Member", hint: "Import, upload and edit the library; delete to the trash" },
  { role: "viewer", label: "Viewer", hint: "Browse, search and download" },
];

/** Every user (admins only). */
export function useUsers() {
  return useQuery({ queryKey: USERS_KEY, queryFn: () => apiGet<{ items: UserSummary[] }>("/users").then((r) => r.items) });
}

/** The calls the Users page makes; each refreshes the list. */
export function useUserActions() {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: USERS_KEY });
  return {
    create: async (username: string, role: Role) => {
      const created = await apiJson<CreatedUser>("POST", "/users", { username, role });
      await refresh();
      return created;
    },
    update: async (id: string, change: { role?: Role; disabled?: boolean }) => {
      await apiJson<UserSummary>("PATCH", `/users/${id}`, change);
      await refresh();
    },
    revokeSessions: async (id: string) => {
      const { revoked } = await apiJson<{ revoked: number }>("POST", `/users/${id}/revoke-sessions`);
      await refresh();
      return revoked;
    },
  };
}
