import * as React from "react";
import { Check, ChevronDown, Copy, LogOut, Plus, UserCheck, UserX } from "lucide-react";
import { toast } from "sonner";

import { useAuthUser, type Role } from "@/lib/auth";
import { timeAgo } from "@/lib/format";
import { apiErrorMessage } from "@/lib/tags";
import { ROLES, useUserActions, useUsers, type CreatedUser, type UserSummary } from "@/lib/users";
import { adminIndex } from "@/lib/admin";
import { cn } from "@/lib/utils";
import { AdminNav } from "@/components/admin-nav";
import { Field } from "@/components/auth-screens";
import { PageBody, PageHero } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";

const roleLabel = (role: Role) => ROLES.find((r) => r.role === role)?.label ?? role;

export function AdminUsersPage() {
  const me = useAuthUser();
  const usersQ = useUsers();
  const actions = useUserActions();
  const [creating, setCreating] = React.useState(false);
  const [created, setCreated] = React.useState<CreatedUser | null>(null);
  const users = usersQ.data ?? [];

  /** Runs one user action and reports how it went. */
  const run = async (fn: () => Promise<string>, failure: string) => {
    try {
      toast.success(await fn());
    } catch (err) {
      toast.error(failure, { description: apiErrorMessage(err) });
    }
  };

  return (
    <div>
      <PageHero
        index={adminIndex("/admin/users")}
        label="Users"
        title="Users"
        subtitle="Who can sign in, and what each person can do · accounts are disabled, never deleted"
      />
      <PageBody className="flex flex-col gap-6 pt-7 pb-16">
        <AdminNav
          actions={
            <Button size="sm" onClick={() => setCreating(true)}>
              <Plus strokeWidth={2.4} />
              New user
            </Button>
          }
        />
        {usersQ.isError ? <div className="text-sm text-destructive">{apiErrorMessage(usersQ.error)}</div> : null}
        <section aria-label="Users" className="overflow-hidden rounded-xl border bg-card">
          <ul>
            {users.map((u) => (
              <UserRow
                key={u.id}
                user={u}
                isMe={u.id === me.id}
                onRole={(role) => run(async () => (await actions.update(u.id, { role }), `${u.username} is now ${roleLabel(role).toLowerCase()}`), "Couldn’t change the role")}
                onDisabled={(disabled) =>
                  run(async () => (await actions.update(u.id, { disabled }), disabled ? `${u.username} is disabled and signed out` : `${u.username} can sign in again`), disabled ? "Couldn’t disable" : "Couldn’t enable")
                }
                onRevoke={() =>
                  run(async () => {
                    const n = await actions.revokeSessions(u.id);
                    return n === 1 ? "Signed out 1 session" : `Signed out ${n} sessions`;
                  }, "Couldn’t sign out")
                }
              />
            ))}
          </ul>
        </section>
      </PageBody>

      <NewUserDialog
        open={creating}
        onOpenChange={setCreating}
        onCreate={async (username, role) => {
          const result = await actions.create(username, role);
          setCreating(false);
          setCreated(result);
        }}
      />
      <TemporaryPasswordDialog created={created} onClose={() => setCreated(null)} />
    </div>
  );
}

function UserRow({
  user: u,
  isMe,
  onRole,
  onDisabled,
  onRevoke,
}: {
  user: UserSummary;
  isMe: boolean;
  onRole: (role: Role) => void;
  onDisabled: (disabled: boolean) => void;
  onRevoke: () => void;
}) {
  return (
    <li className="flex flex-wrap items-center gap-3 border-b px-4.5 py-3 last:border-b-0">
      <div className="min-w-0 basis-full sm:flex-1 sm:basis-auto">
        <div className={cn("flex min-w-0 items-center gap-2 font-mono text-sm", u.disabled && "text-muted-foreground line-through")}>
          <span className="truncate">{u.username}</span>
          {isMe ? <span className="rounded-full border border-input px-1.5 py-px font-mono text-[10px] text-muted-foreground no-underline">you</span> : null}
        </div>
        <div className="font-mono text-[11px] text-dim">
          {u.disabled
            ? "disabled"
            : u.must_change_password
              ? "must choose a password at first sign in"
              : u.last_seen_at
                ? `last seen ${timeAgo(u.last_seen_at)}`
                : "not signed in"}
          {u.active_sessions > 0 ? ` · ${u.active_sessions} session${u.active_sessions === 1 ? "" : "s"}` : ""}
        </div>
      </div>
      <div className="ml-auto flex flex-wrap items-center gap-2">
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="outline" size="sm" disabled={isMe} aria-label={`Role of ${u.username}`} title={isMe ? "Ask another admin to change your role" : undefined}>
              {roleLabel(u.role)}
              <ChevronDown />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {ROLES.map((r) => (
              <DropdownMenuItem key={r.role} onClick={() => r.role !== u.role && onRole(r.role)}>
                {r.role === u.role ? <Check /> : <span className="size-4" />}
                {r.label}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
        <Button variant="ghost" size="sm" onClick={onRevoke} disabled={u.active_sessions === 0 || (isMe && u.active_sessions <= 1)} title={isMe ? "Signs out your other sessions" : undefined}>
          <LogOut />
          Sign out everywhere
        </Button>
        {u.disabled ? (
          <Button variant="outline" size="sm" onClick={() => onDisabled(false)}>
            <UserCheck />
            Enable
          </Button>
        ) : (
          <Button variant="ghost" size="sm" className="text-destructive hover:text-destructive" disabled={isMe} onClick={() => onDisabled(true)} title={isMe ? "Ask another admin to disable you" : undefined}>
            <UserX />
            Disable
          </Button>
        )}
      </div>
    </li>
  );
}

function NewUserDialog({
  open,
  onOpenChange,
  onCreate,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCreate: (username: string, role: Role) => Promise<void>;
}) {
  const [username, setUsername] = React.useState("");
  const [role, setRole] = React.useState<Role>("member");
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  React.useEffect(() => {
    if (open) {
      setUsername("");
      setRole("member");
      setError(null);
    }
  }, [open]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setPending(true);
    setError(null);
    try {
      await onCreate(username.trim(), role);
    } catch (err) {
      setError(apiErrorMessage(err));
    } finally {
      setPending(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <form className="grid gap-4" onSubmit={submit}>
          <DialogHeader>
            <DialogTitle>New user</DialogTitle>
            <DialogDescription>A temporary password is generated and shown once. They choose their own at first sign in.</DialogDescription>
          </DialogHeader>
          <Field id="new-username" label="Username">
            <Input id="new-username" value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="off" autoCapitalize="none" spellCheck={false} autoFocus />
            <p className="text-xs text-muted-foreground">3 to 32 characters: letters, digits, dots, dashes and underscores.</p>
          </Field>
          <fieldset className="space-y-1.5">
            <legend className="text-sm font-medium">Role</legend>
            <div className="grid gap-2">
              {ROLES.map((r) => (
                <label
                  key={r.role}
                  className={cn("flex cursor-pointer items-start gap-3 rounded-lg border px-3 py-2.5 text-sm", role === r.role ? "border-signal bg-signal-soft" : "hover:border-line-strong")}
                >
                  <input type="radio" name="new-role" className="mt-1 accent-[var(--signal)]" checked={role === r.role} onChange={() => setRole(r.role)} />
                  <span>
                    <span className="font-medium">{r.label}</span>
                    <span className="block text-xs text-muted-foreground">{r.hint}</span>
                  </span>
                </label>
              ))}
            </div>
          </fieldset>
          {error ? <div role="alert" className="text-sm text-destructive">{error}</div> : null}
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={pending || username.trim().length < 3}>
              {pending ? "Creating…" : "Create user"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** The password is only in this response: closing the dialog loses it. */
function TemporaryPasswordDialog({ created, onClose }: { created: CreatedUser | null; onClose: () => void }) {
  const inputRef = React.useRef<HTMLInputElement>(null);
  const [copied, setCopied] = React.useState(false);
  React.useEffect(() => setCopied(false), [created]);

  const copy = async () => {
    const input = inputRef.current;
    if (!created || !input) return;
    try {
      await navigator.clipboard.writeText(created.temporary_password);
      setCopied(true);
    } catch {
      // Clipboard access needs HTTPS; select the text so Ctrl+C works.
      input.select();
      toast("Press Ctrl+C to copy");
    }
  };

  return (
    <Dialog open={created !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent onInteractOutside={(e) => e.preventDefault()}>
        <DialogHeader>
          <DialogTitle>{created ? `${created.user.username} can sign in` : "User created"}</DialogTitle>
          <DialogDescription>
            This temporary password is shown only once. Send it to them; they must choose their own password at first sign in.
          </DialogDescription>
        </DialogHeader>
        <div className="flex gap-2">
          <Input ref={inputRef} readOnly aria-label="Temporary password" value={created?.temporary_password ?? ""} className="font-mono" onFocus={(e) => e.currentTarget.select()} />
          <Button type="button" variant="outline" onClick={() => void copy()}>
            {copied ? <Check /> : <Copy />}
            {copied ? "Copied" : "Copy"}
          </Button>
        </div>
        <DialogFooter>
          <Button onClick={onClose}>I’ve saved it</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
