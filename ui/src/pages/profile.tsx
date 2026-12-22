import * as React from "react";
import { Link } from "react-router-dom";
import { ChevronRight, Copy, Trash2, Users } from "lucide-react";
import { toast } from "sonner";

import { MIN_PASSWORD_LENGTH, useAuthUser, useCan, useChangePassword, useSubmit } from "@/lib/auth";
import { AccountCard } from "@/components/account-card";
import { Field } from "@/components/auth-screens";
import { PageBody, PageHero } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

/** Your account: who you are, your password, and the way out. */
export function ProfilePage() {
  const user = useAuthUser();
  const can = useCan();
  return (
    <div>
      <PageHero index="05" label="Profile" title="Profile" subtitle={`Signed in as ${user.username} · ${user.role}`} />
      <PageBody className="flex flex-col gap-6 pt-7 pb-16">
        <div className="flex max-w-xl flex-col gap-5">
          <AccountCard link={false} />
          <ChangePasswordCard />
          {can("edit") ? (
            <section aria-labelledby="tools-h" className="flex flex-col gap-1 rounded-xl border bg-card p-4.5">
              <h2 id="tools-h" className="mb-2 font-display text-[17px] font-semibold">
                Library tools
              </h2>
              <ToolLink to="/admin/trash" icon={<Trash2 className="size-4" />} label="Trash" hint="Restore deleted projects and files" />
              <ToolLink to="/admin/duplicates" icon={<Copy className="size-4" />} label="Duplicates" hint="Find and clean up copies" />
              {can("admin") ? <ToolLink to="/admin/users" icon={<Users className="size-4" />} label="Users" hint="Add people, change roles, disable accounts" /> : null}
            </section>
          ) : null}
        </div>
      </PageBody>
    </div>
  );
}

function ToolLink({ to, icon, label, hint }: { to: string; icon: React.ReactNode; label: string; hint: string }) {
  return (
    <Link to={to} className="-mx-2 flex items-center gap-3 rounded-lg px-2 py-2 hover:bg-secondary/60">
      <span className="text-muted-foreground">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="block text-sm font-medium">{label}</span>
        <span className="block text-xs text-muted-foreground">{hint}</span>
      </span>
      <ChevronRight className="size-4 text-dim" />
    </Link>
  );
}

function ChangePasswordCard() {
  const changePassword = useChangePassword();
  const [current, setCurrent] = React.useState("");
  const [next, setNext] = React.useState("");
  const [confirm, setConfirm] = React.useState("");
  const { pending, error, submit } = useSubmit(async () => {
    await changePassword(current, next);
    setCurrent("");
    setNext("");
    setConfirm("");
    toast.success("Password changed", { description: "Your other sessions were signed out." });
  });

  const tooShort = next.length > 0 && next.length < MIN_PASSWORD_LENGTH;
  const mismatch = confirm.length > 0 && confirm !== next;
  const canSubmit = !pending && current.length > 0 && next.length >= MIN_PASSWORD_LENGTH && confirm === next;

  return (
    <section aria-labelledby="password-h" className="flex flex-col gap-4 rounded-xl border bg-card p-4.5">
      <div>
        <h2 id="password-h" className="font-display text-[17px] font-semibold">
          Change password
        </h2>
        <p className="mt-1 text-sm text-muted-foreground">Changing it signs you out everywhere else.</p>
      </div>
      <form className="space-y-4" onSubmit={submit}>
        <Field id="profile-current-password" label="Current password">
          <Input id="profile-current-password" type="password" value={current} onChange={(e) => setCurrent(e.target.value)} autoComplete="current-password" />
        </Field>
        <Field id="profile-new-password" label="New password">
          <Input id="profile-new-password" type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" aria-invalid={tooShort} />
          <p className={tooShort ? "text-xs text-destructive" : "text-xs text-muted-foreground"}>At least {MIN_PASSWORD_LENGTH} characters.</p>
        </Field>
        <Field id="profile-confirm-password" label="Repeat the new password">
          <Input id="profile-confirm-password" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" aria-invalid={mismatch} />
          {mismatch ? <p className="text-xs text-destructive">The passwords don’t match.</p> : null}
        </Field>
        {error ? <div role="alert" className="text-sm text-destructive">{error}</div> : null}
        <Button type="submit" disabled={!canSubmit}>
          {pending ? "Saving…" : "Change password"}
        </Button>
      </form>
    </section>
  );
}
