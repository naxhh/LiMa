import * as React from "react";

import { MIN_PASSWORD_LENGTH, useChangePassword, useLogin, useLogout, type AuthUser } from "@/lib/auth";
import { apiErrorMessage } from "@/lib/tags";
import { LogoMark } from "@/components/layout";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

/** A centered card on the grid background, shared by the sign-in and password screens. */
function AuthCard({ title, description, children }: { title: string; description: string; children: React.ReactNode }) {
  return (
    <main className="bg-grid flex min-h-screen items-center justify-center px-4 py-10">
      <div className="w-full max-w-[400px] rounded-xl border bg-card p-6 shadow-[var(--shadow-overlay)] sm:p-8">
        <div className="mb-6 flex items-center gap-2.5">
          <LogoMark className="size-[30px]" />
          <span className="font-display text-xl font-bold tracking-tight">LiMa</span>
        </div>
        <h1 className="font-display text-2xl font-semibold tracking-tight">{title}</h1>
        <p className="mt-1.5 mb-5 text-sm text-muted-foreground">{description}</p>
        {children}
      </div>
    </main>
  );
}

function Field({ id, label, children }: { id: string; label: string; children: React.ReactNode }) {
  return (
    <div className="space-y-1.5">
      <label htmlFor={id} className="text-sm font-medium">
        {label}
      </label>
      {children}
    </div>
  );
}

/** Runs `action` and keeps its pending and error state for a form. */
function useSubmit(action: () => Promise<void>) {
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setPending(true);
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(apiErrorMessage(err));
    } finally {
      setPending(false);
    }
  };
  return { pending, error, submit };
}

export function LoginScreen() {
  const login = useLogin();
  const [username, setUsername] = React.useState("");
  const [password, setPassword] = React.useState("");
  const { pending, error, submit } = useSubmit(() => login(username, password));

  return (
    <AuthCard title="Sign in" description="Use the account you were given. On a new install, the first admin password is in the server log.">
      <form className="space-y-4" onSubmit={submit}>
        <Field id="login-username" label="Username">
          <Input id="login-username" value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" autoCapitalize="none" spellCheck={false} autoFocus />
        </Field>
        <Field id="login-password" label="Password">
          <Input id="login-password" type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" />
        </Field>
        {error ? <div role="alert" className="text-sm text-destructive">{error}</div> : null}
        <Button type="submit" className="w-full" disabled={pending || !username.trim() || !password}>
          {pending ? "Signing in…" : "Sign in"}
        </Button>
      </form>
    </AuthCard>
  );
}

/** Shown instead of the app while the account's password must be changed. */
export function ChangePasswordScreen({ user }: { user: AuthUser }) {
  const changePassword = useChangePassword();
  const logout = useLogout();
  const [current, setCurrent] = React.useState("");
  const [next, setNext] = React.useState("");
  const [confirm, setConfirm] = React.useState("");
  const { pending, error, submit } = useSubmit(() => changePassword(current, next));

  const tooShort = next.length > 0 && next.length < MIN_PASSWORD_LENGTH;
  const mismatch = confirm.length > 0 && confirm !== next;
  const canSubmit = !pending && current.length > 0 && next.length >= MIN_PASSWORD_LENGTH && confirm === next;

  return (
    <AuthCard title="Choose a new password" description={`Signed in as ${user.username}. Change the password you were given before you continue.`}>
      <form className="space-y-4" onSubmit={submit}>
        <Field id="current-password" label="Current password">
          <Input id="current-password" type="password" value={current} onChange={(e) => setCurrent(e.target.value)} autoComplete="current-password" autoFocus />
        </Field>
        <Field id="new-password" label="New password">
          <Input id="new-password" type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" aria-invalid={tooShort} />
          <p className={tooShort ? "text-xs text-destructive" : "text-xs text-muted-foreground"}>At least {MIN_PASSWORD_LENGTH} characters.</p>
        </Field>
        <Field id="confirm-password" label="Repeat the new password">
          <Input id="confirm-password" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" aria-invalid={mismatch} />
          {mismatch ? <p className="text-xs text-destructive">The passwords don’t match.</p> : null}
        </Field>
        {error ? <div role="alert" className="text-sm text-destructive">{error}</div> : null}
        <div className="flex gap-2">
          <Button type="button" variant="outline" onClick={() => void logout()}>
            Sign out
          </Button>
          <Button type="submit" className="flex-1" disabled={!canSubmit}>
            {pending ? "Saving…" : "Change password"}
          </Button>
        </div>
      </form>
    </AuthCard>
  );
}
