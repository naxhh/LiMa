import { LogOut } from "lucide-react";
import { Link } from "react-router-dom";

import { useAuthUser, useLogout } from "@/lib/auth";
import { Button } from "@/components/ui/button";
import { MicroLabel } from "@/components/layout";

/** Who is signed in, and the way out. The name opens the profile unless `link` is off. */
export function AccountCard({ link = true }: { link?: boolean }) {
  const user = useAuthUser();
  const logout = useLogout();
  return (
    <section aria-labelledby="account-h" className="flex items-center justify-between gap-3 rounded-xl border bg-card px-4.5 py-3.5">
      <div className="flex min-w-0 flex-col gap-1">
        <MicroLabel>Signed in</MicroLabel>
        <h2 id="account-h" className="truncate font-mono text-sm">
          {link ? (
            <Link to="/profile" className="hover:underline" title="Your profile and password">
              {user.username}
            </Link>
          ) : (
            user.username
          )}{" "}
          <span className="text-muted-foreground">· {user.role}</span>
        </h2>
      </div>
      <Button variant="outline" size="sm" onClick={() => void logout()}>
        <LogOut />
        Sign out
      </Button>
    </section>
  );
}
