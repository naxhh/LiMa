import * as React from "react";
import { Check, ChevronDown, Copy, LogOut, MoreHorizontal, Plus, UserCheck, UserX } from "lucide-react";
import { toast } from "sonner";

import { useAuthUser, type Role } from "@/lib/auth";
import { copyText } from "@/lib/clipboard";
import { timeAgo } from "@/lib/format";
import { apiErrorMessage } from "@/lib/tags";
import { ROLES, useUserActions, useUsers, type CreatedUser, type UserSummary } from "@/lib/users";
import { adminIndex } from "@/lib/admin";
import { cn } from "@/lib/utils";
import { AdminNav } from "@/components/admin-nav";
import { Field } from "@/components/auth-screens";
import { MicroLabel, PageBody, PageHero } from "@/components/layout";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";

const roleLabel = (role: Role) => ROLES.find((r) => r.role === role)?.label ?? role;

const formatDate = (iso: string) => new Date(iso).toLocaleDateString("en-US", { year: "numeric", month: "short", day: "numeric" });

/** Desktop columns: person, role, status, last seen, actions. Below `md` each row stacks. */
const COLUMNS = "md:grid md:grid-cols-[minmax(0,1.6fr)_8rem_7.5rem_minmax(0,1fr)_2rem] md:gap-x-4";

type Confirm = { kind: "revoke" | "disable"; user: UserSummary };

export function AdminUsersPage() {
  const me = useAuthUser();
  const usersQ = useUsers();
  const actions = useUserActions();
  // One dialog for the whole flow: the form, then the one-time password, over a single overlay.
  const [newUserOpen, setNewUserOpen] = React.useState(false);
  const [created, setCreated] = React.useState<CreatedUser | null>(null);
  const [confirm, setConfirm] = React.useState<Confirm | null>(null);
  const users = usersQ.data ?? [];

  /** Runs one user action and reports how it went. */
  const run = async (fn: () => Promise<string>, failure: string) => {
    try {
      toast.success(await fn());
    } catch (err) {
      toast.error(failure, { description: apiErrorMessage(err) });
    }
  };

  const setRole = (u: UserSummary, role: Role) =>
    run(async () => (await actions.update(u.id, { role }), `${u.username} is now ${roleLabel(role).toLowerCase()}`), "Couldn’t change the role");
  const setDisabled = (u: UserSummary, disabled: boolean) =>
    run(
      async () => (await actions.update(u.id, { disabled }), disabled ? `${u.username} is disabled and signed out` : `${u.username} can sign in again`),
      disabled ? "Couldn’t disable" : "Couldn’t enable",
    );
  const revoke = (u: UserSummary) =>
    run(async () => {
      const n = await actions.revokeSessions(u.id);
      return n === 1 ? "Signed out 1 session" : `Signed out ${n} sessions`;
    }, "Couldn’t sign out");

  const admins = users.filter((u) => u.role === "admin" && !u.disabled).length;
  const subtitle = usersQ.data
    ? `${users.length} ${users.length === 1 ? "user" : "users"} · ${admins} active ${admins === 1 ? "admin" : "admins"} · accounts are disabled, never deleted`
    : "Who can sign in, and what each person can do · accounts are disabled, never deleted";

  return (
    <div>
      <PageHero index={adminIndex("/admin/users")} label="Users" title="Users" subtitle={subtitle} />
      <PageBody className="flex flex-col gap-6 pt-7 pb-16">
        <AdminNav
          actions={
            <Button
              size="sm"
              onClick={() => {
                setCreated(null);
                setNewUserOpen(true);
              }}
            >
              <Plus strokeWidth={2.4} />
              New user
            </Button>
          }
        />
        <section aria-label="Users" className="overflow-hidden rounded-xl border bg-card">
          <div className={cn("hidden border-b bg-muted/40 px-4.5 py-2.5", COLUMNS)}>
            <MicroLabel>User</MicroLabel>
            <MicroLabel>Role</MicroLabel>
            <MicroLabel>Status</MicroLabel>
            <MicroLabel>Last seen</MicroLabel>
            <span className="sr-only">Actions</span>
          </div>
          {usersQ.isLoading ? (
            <div aria-busy className="divide-y">
              {[0, 1, 2].map((i) => (
                <div key={i} className="h-[72px] animate-pulse bg-muted/30" />
              ))}
            </div>
          ) : usersQ.isError ? (
            <div role="alert" className="flex flex-col items-start gap-3 p-5 text-sm sm:flex-row sm:items-center sm:justify-between">
              <span className="text-destructive">Couldn’t load the users: {apiErrorMessage(usersQ.error)}</span>
              <Button variant="outline" size="sm" onClick={() => void usersQ.refetch()}>
                Try again
              </Button>
            </div>
          ) : users.length === 0 ? (
            <div className="bg-dots flex items-center justify-center p-10 text-sm text-muted-foreground">No users yet. Create the first one.</div>
          ) : (
            <ul>
              {users.map((u) => (
                <UserRow
                  key={u.id}
                  user={u}
                  isMe={u.id === me.id}
                  onRole={(role) => void setRole(u, role)}
                  onEnable={() => void setDisabled(u, false)}
                  onConfirm={(kind) => setConfirm({ kind, user: u })}
                />
              ))}
            </ul>
          )}
        </section>
      </PageBody>

      <NewUserDialog
        open={newUserOpen}
        created={created}
        onClose={() => setNewUserOpen(false)}
        onCreate={async (username, role) => setCreated(await actions.create(username, role))}
      />
      <ConfirmDialog
        confirm={confirm}
        isMe={confirm?.user.id === me.id}
        onClose={() => setConfirm(null)}
        onConfirm={() => {
          if (!confirm) return;
          setConfirm(null);
          void (confirm.kind === "revoke" ? revoke(confirm.user) : setDisabled(confirm.user, true));
        }}
      />
    </div>
  );
}

function StatusBadge({ user: u }: { user: UserSummary }) {
  if (u.disabled) return <Badge variant="destructive" title="Can't sign in">Disabled</Badge>;
  if (u.must_change_password) return <Badge variant="warn" title="Has a temporary password and must choose their own at first sign in">Pending</Badge>;
  return <Badge variant="success">Active</Badge>;
}

function UserRow({
  user: u,
  isMe,
  onRole,
  onEnable,
  onConfirm,
}: {
  user: UserSummary;
  isMe: boolean;
  onRole: (role: Role) => void;
  onEnable: () => void;
  onConfirm: (kind: Confirm["kind"]) => void;
}) {
  const canRevoke = u.active_sessions > 0 && !(isMe && u.active_sessions <= 1);
  return (
    <li className={cn("flex flex-wrap items-center gap-x-3 gap-y-2.5 border-b px-4.5 py-3.5 last:border-b-0", COLUMNS)}>
      <div className="min-w-0 flex-1 md:col-start-1 md:row-start-1">
        <div className={cn("flex min-w-0 items-center gap-2 font-mono text-sm", u.disabled && "text-muted-foreground line-through")}>
          <span className="truncate">{u.username}</span>
          {isMe ? <Badge variant="outline" className="no-underline">you</Badge> : null}
        </div>
        <div className="mt-0.5 font-mono text-[11px] text-dim">added {formatDate(u.created_at)}</div>
      </div>
      <div className="shrink-0 md:col-start-5 md:row-start-1 md:justify-self-end">
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label={`Actions for ${u.username}`}>
              <MoreHorizontal />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem disabled={!canRevoke} onSelect={() => onConfirm("revoke")}>
              <LogOut />
              {isMe ? "Sign out other sessions" : "Sign out everywhere"}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            {u.disabled ? (
              <DropdownMenuItem onSelect={onEnable}>
                <UserCheck />
                Enable
              </DropdownMenuItem>
            ) : (
              <DropdownMenuItem variant="destructive" disabled={isMe} onSelect={() => onConfirm("disable")}>
                <UserX />
                Disable
              </DropdownMenuItem>
            )}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      <div className="flex basis-full flex-wrap items-center gap-x-3 gap-y-2 md:contents">
        <div className="md:col-start-2 md:row-start-1">
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="outline" size="sm" disabled={isMe} aria-label={`Role of ${u.username}`} title={isMe ? "Ask another admin to change your role" : undefined}>
                {roleLabel(u.role)}
                <ChevronDown />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              {ROLES.map((r) => (
                <DropdownMenuItem key={r.role} onSelect={() => r.role !== u.role && onRole(r.role)}>
                  {r.role === u.role ? <Check /> : <span className="size-4" />}
                  {r.label}
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        <div className="md:col-start-3 md:row-start-1">
          <StatusBadge user={u} />
        </div>
        <div className="min-w-0 font-mono text-xs text-muted-foreground md:col-start-4 md:row-start-1">
          <span className="md:hidden">last seen </span>
          {u.last_seen_at ? timeAgo(u.last_seen_at) : "never"}
          <span className="block text-[11px] text-dim md:mt-0.5">
            {u.active_sessions} {u.active_sessions === 1 ? "session" : "sessions"}
          </span>
        </div>
      </div>
    </li>
  );
}

function ConfirmDialog({
  confirm,
  isMe,
  onClose,
  onConfirm,
}: {
  confirm: Confirm | null;
  isMe: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const c = confirm;
  const revoke = c?.kind === "revoke";
  return (
    <Dialog open={confirm !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{revoke ? (isMe ? "Sign out your other sessions?" : `Sign out ${c?.user.username} everywhere?`) : `Disable ${c?.user.username}?`}</DialogTitle>
          <DialogDescription>
            {revoke
              ? isMe
                ? "Every other browser and device where you are signed in will have to sign in again. This one stays signed in."
                : "Every browser and device where they are signed in will have to sign in again. They can sign in right away with their password."
              : "They are signed out now and can’t sign in until you enable the account again. Their projects and collections stay."}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="destructive" onClick={onConfirm}>
            {revoke ? "Sign out" : "Disable"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * The form and, once the user exists, their one-time password. It is one dialog so that only one
 * overlay is ever mounted: swapping two dialogs in the same tick left two blurred overlays
 * stacked while the first faded out, and the password was unreadable.
 */
function NewUserDialog({
  open,
  created,
  onClose,
  onCreate,
}: {
  open: boolean;
  created: CreatedUser | null;
  onClose: () => void;
  onCreate: (username: string, role: Role) => Promise<void>;
}) {
  // The password is only in the create response: nothing but its own button closes it.
  const locked = created !== null;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && !locked && onClose()}>
      <DialogContent
        showCloseButton={!locked}
        onEscapeKeyDown={(e) => locked && e.preventDefault()}
        onInteractOutside={(e) => locked && e.preventDefault()}
      >
        {created ? <TemporaryPassword created={created} onClose={onClose} /> : <NewUserForm onCancel={onClose} onCreate={onCreate} />}
      </DialogContent>
    </Dialog>
  );
}

function NewUserForm({ onCancel, onCreate }: { onCancel: () => void; onCreate: (username: string, role: Role) => Promise<void> }) {
  const [username, setUsername] = React.useState("");
  const [role, setRole] = React.useState<Role>("member");
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setPending(true);
    setError(null);
    try {
      await onCreate(username.trim(), role);
    } catch (err) {
      setError(apiErrorMessage(err));
      setPending(false);
    }
  };

  return (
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
        <Button type="button" variant="outline" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" disabled={pending || username.trim().length < 3}>
          {pending ? "Creating…" : "Create user"}
        </Button>
      </DialogFooter>
    </form>
  );
}

/** The password is only in this response: closing the dialog loses it. */
function TemporaryPassword({ created, onClose }: { created: CreatedUser; onClose: () => void }) {
  const inputRef = React.useRef<HTMLInputElement>(null);
  const [copied, setCopied] = React.useState(false);

  const copy = async () => {
    if (await copyText(created.temporary_password, inputRef.current)) {
      setCopied(true);
    } else {
      // The text is selected already; the browser just won't let the page copy it.
      toast("Press Ctrl+C to copy");
    }
  };

  return (
    <>
      <DialogHeader>
        <DialogTitle>{`${created.user.username} can sign in`}</DialogTitle>
        <DialogDescription>
          This temporary password is shown only once. Send it to them; they must choose their own password at first sign in.
        </DialogDescription>
      </DialogHeader>
      <Field id="temporary-password" label="Temporary password">
        <div className="flex flex-col gap-2 sm:flex-row">
          <Input
            id="temporary-password"
            ref={inputRef}
            readOnly
            autoFocus
            value={created.temporary_password}
            className="font-mono"
            onFocus={(e) => e.currentTarget.select()}
          />
          <Button type="button" variant="outline" onClick={() => void copy()}>
            {copied ? <Check /> : <Copy />}
            {copied ? "Copied" : "Copy"}
          </Button>
        </div>
      </Field>
      <DialogFooter>
        <Button onClick={onClose}>I’ve saved it</Button>
      </DialogFooter>
    </>
  );
}
