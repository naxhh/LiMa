import type { ComponentType } from "react";
import { Copy, RefreshCw, Tags, Trash2, Users } from "lucide-react";

import type { Capability } from "@/lib/auth";

export type AdminSection = {
  to: string;
  label: string;
  icon: ComponentType<{ className?: string }>;
  index: string;
  /** Who gets the page: members and admins (`edit`) or admins only. */
  capability: Capability;
};

/** The admin sub-pages, in order, with their `// 04v…` section numbers. */
export const ADMIN_SECTIONS: AdminSection[] = [
  { to: "/admin/sync", label: "Sync", icon: RefreshCw, index: "04v1", capability: "admin" },
  { to: "/admin/trash", label: "Trash", icon: Trash2, index: "04v2", capability: "edit" },
  { to: "/admin/duplicates", label: "Duplicates", icon: Copy, index: "04v3", capability: "edit" },
  { to: "/admin/tags", label: "Tags", icon: Tags, index: "04v4", capability: "admin" },
];

/**
 * Users are managed from the profile page. The page shows its own tab, but the tab is not in
 * the strip of the other admin pages (adding it there changes every admin page's screenshot).
 */
export const USERS_SECTION: AdminSection = { to: "/admin/users", label: "Users", icon: Users, index: "04v5", capability: "admin" };

export function adminIndex(to: string): string {
  return [...ADMIN_SECTIONS, USERS_SECTION].find((s) => s.to === to)?.index ?? "04";
}
