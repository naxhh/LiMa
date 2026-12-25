import { ChevronDown, LogOut, Moon, Sun, UserRound, Users } from "lucide-react";
import { useTheme } from "next-themes";
import { Link } from "react-router-dom";

import { cn } from "@/lib/utils";
import { useAuthUser, useCan, useLogout } from "@/lib/auth";
import { usePreferences } from "@/lib/preferences";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";

/** The round initial used for a person in the header and on the profile page. */
export function Avatar({ username, className }: { username: string; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "flex size-8 shrink-0 items-center justify-center rounded-full border border-signal/35 bg-signal-soft font-display text-sm font-semibold text-signal uppercase select-none",
        className,
      )}
    >
      {username.charAt(0)}
    </span>
  );
}

/**
 * Who is signed in, and everything that is about you rather than the library: profile, users
 * (admins), the theme and sign out. Sits next to the `+ New` button for every role.
 */
export function UserMenu() {
  const user = useAuthUser();
  const isAdmin = useCan()("admin");
  const logout = useLogout();
  const { resolvedTheme, setTheme } = useTheme();
  const [, savePreferences] = usePreferences();
  const dark = resolvedTheme !== "light";
  const switchTheme = () => {
    const theme = dark ? "light" : "dark";
    setTheme(theme);
    savePreferences({ theme });
  };
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          aria-label={`Account menu, signed in as ${user.username}`}
          title={`${user.username} · ${user.role}`}
          className="flex h-10 cursor-pointer items-center gap-2 rounded-full border border-input bg-card p-1 outline-none transition-colors hover:border-line-strong hover:bg-muted focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 data-[state=open]:border-line-strong data-[state=open]:bg-muted lg:pr-3"
        >
          <Avatar username={user.username} />
          <span className="hidden max-w-32 truncate font-mono text-[13px] lg:inline">{user.username}</span>
          <ChevronDown className="hidden size-3.5 text-dim lg:block" aria-hidden />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-60">
        <DropdownMenuLabel className="flex flex-col gap-0.5 pb-2">
          <span className="truncate font-mono text-sm tracking-normal text-foreground normal-case">{user.username}</span>
          <span>{user.role}</span>
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuItem asChild>
          <Link to="/profile">
            <UserRound />
            Profile
          </Link>
        </DropdownMenuItem>
        {isAdmin ? (
          <DropdownMenuItem asChild>
            <Link to="/admin/users">
              <Users />
              Users
            </Link>
          </DropdownMenuItem>
        ) : null}
        <DropdownMenuItem onSelect={switchTheme}>
          {dark ? <Sun /> : <Moon />}
          {dark ? "Switch to light theme" : "Switch to dark theme"}
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => void logout()}>
          <LogOut />
          Sign out
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
