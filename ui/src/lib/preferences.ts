import { useMutation, useQueryClient } from "@tanstack/react-query";

import type { components } from "@/gen/openapi";
import { apiJson } from "@/lib/api";
import { ME_QUERY_KEY, useAuthUser, type AuthUser } from "@/lib/auth";

export type Preferences = components["schemas"]["Preferences"];

/**
 * The signed-in user's choices, which follow them to other browsers, and a function that
 * changes some of them. A save that fails is not undone: the choice lasts until a reload.
 */
export function usePreferences(): [Preferences, (changes: Preferences) => void] {
  const { preferences } = useAuthUser();
  const qc = useQueryClient();
  const { mutate } = useMutation({
    mutationFn: (changes: Preferences) => apiJson<Preferences>("PATCH", "/preferences", changes),
    scope: { id: "preferences" }, // one at a time, so the last choice wins
  });
  const save = (changes: Preferences) => {
    qc.setQueryData<AuthUser | null>(ME_QUERY_KEY, (me) => me && { ...me, preferences: { ...me.preferences, ...changes } });
    mutate(changes);
  };
  return [preferences, save];
}
