import { useQuery, useQueryClient } from "@tanstack/react-query";

import type { components } from "@/gen/openapi";
import { apiGet, apiJson, apiNoBody } from "@/lib/api";

export type ApiToken = components["schemas"]["TokenResponse"];
export type CreatedToken = components["schemas"]["CreateTokenResponse"];

export const TOKENS_KEY = ["tokens"] as const;

/** How long a new token lasts. */
export const EXPIRIES: { days: number | null; label: string }[] = [
  { days: null, label: "Never" },
  { days: 30, label: "30 days" },
  { days: 90, label: "90 days" },
  { days: 365, label: "1 year" },
];

/** The signed-in user's API tokens (never their values). */
export function useTokens() {
  return useQuery({ queryKey: TOKENS_KEY, queryFn: () => apiGet<{ items: ApiToken[] }>("/tokens").then((r) => r.items) });
}

/** The calls the Profile page makes; each refreshes the list. */
export function useTokenActions() {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: TOKENS_KEY });
  return {
    create: async (name: string, expiresInDays: number | null) => {
      const created = await apiJson<CreatedToken>("POST", "/tokens", { name, expires_in_days: expiresInDays });
      await refresh();
      return created;
    },
    revoke: async (id: string) => {
      await apiNoBody("DELETE", `/tokens/${encodeURIComponent(id)}`);
      await refresh();
    },
  };
}
