import type { Role } from "@/lib/auth";
import { Badge } from "@/components/ui/badge";

const VARIANT = { admin: "signal", member: "info", viewer: "default" } as const;

export function RoleBadge({ role }: { role: Role }) {
  return <Badge variant={VARIANT[role]}>{role}</Badge>;
}
