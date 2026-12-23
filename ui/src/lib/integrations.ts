import { useQuery, useQueryClient } from "@tanstack/react-query";

import type { components } from "@/gen/openapi";
import { apiGet, apiJson, apiNoBody } from "@/lib/api";
import { BAMBU_STATUS_KEY } from "@/lib/bambu";

export type IntegrationStatus = components["schemas"]["IntegrationStatus"];
export type Integrations = components["schemas"]["IntegrationsResponse"];
export type Provider = keyof Integrations;
/** The providers whose token is pasted: Bambu logs in instead. */
export type PastedProvider = Exclude<Provider, "bambu">;

export const INTEGRATIONS_KEY = ["integrations"] as const;

/** Which site tokens the server keeps for the signed-in user (never their values). */
export function useIntegrations(enabled = true) {
  return useQuery({ queryKey: INTEGRATIONS_KEY, queryFn: () => apiGet<Integrations>("/integrations"), enabled });
}

/** The calls the Profile page makes; each refreshes the list. */
export function useIntegrationActions() {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: INTEGRATIONS_KEY });
  return {
    /** Keeps this browser's Bambu login (the cookie its login set) on your account. */
    saveBambu: async () => {
      await apiJson<IntegrationStatus>("POST", "/integrations/bambu/save");
      await refresh();
    },
    setToken: async (provider: PastedProvider, token: string) => {
      await apiJson<IntegrationStatus>("PUT", `/integrations/${provider}/token`, { token });
      await refresh();
    },
    remove: async (provider: Provider) => {
      await apiNoBody("DELETE", `/integrations/${provider}/token`);
      // Removing Bambu also clears this browser's login.
      if (provider === "bambu") await qc.invalidateQueries({ queryKey: BAMBU_STATUS_KEY });
      await refresh();
    },
  };
}
