import * as React from "react";
import { LogOut } from "lucide-react";
import { toast } from "sonner";

import { MIN_PASSWORD_LENGTH, useAuthUser, useChangePassword, useLogout, useSubmit } from "@/lib/auth";
import { ROLES } from "@/lib/users";
import { RoleBadge } from "@/components/role-badge";
import { Avatar } from "@/components/user-menu";
import { ApiTokensCard } from "@/components/api-tokens";
import { IntegrationsCard } from "@/components/integrations-card";
import { Field } from "@/components/auth-screens";
import { PageBody, PageHero } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

/** Your account: who you are, your password, and the way out. */
export function ProfilePage() {
  return (
    <div>
      <PageHero index="05" label="Profile" title="Profile" subtitle="Your account on this LiMa" />
      <PageBody className="pt-7 pb-16">
        <div className="grid max-w-4xl items-start gap-5 md:grid-cols-2">
          <IdentityCard />
          <ChangePasswordCard />
          <ApiTokensCard />
          <IntegrationsCard />
        </div>
      </PageBody>
    </div>
  );
}

function IdentityCard() {
  const user = useAuthUser();
  const logout = useLogout();
  const hint = ROLES.find((r) => r.role === user.role)?.hint;
  return (
    <section aria-labelledby="identity-h" className="flex flex-col gap-5 rounded-xl border bg-card p-4.5 sm:p-5">
      <div className="flex items-center gap-4">
        <Avatar username={user.username} className="size-14 text-2xl" />
        <div className="flex min-w-0 flex-col gap-1.5">
          <h2 id="identity-h" className="truncate font-mono text-base">
            {user.username}
          </h2>
          <RoleBadge role={user.role} />
        </div>
      </div>
      {hint ? <p className="text-sm text-muted-foreground">{hint}.</p> : null}
      <div>
        <Button variant="outline" onClick={() => void logout()}>
          <LogOut />
          Sign out
        </Button>
      </div>
    </section>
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
