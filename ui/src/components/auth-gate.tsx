import * as React from "react";

import { AuthUserContext, useAuthInvalidation, useMe } from "@/lib/auth";
import { ChangePasswordScreen, LoginScreen } from "@/components/auth-screens";

/**
 * Everything below needs a session: signed out shows the login screen, a pending password
 * change shows the change screen, and only then the app (which can call `useAuthUser`).
 */
export function AuthGate({ children }: { children: React.ReactNode }) {
  useAuthInvalidation();
  const me = useMe();

  if (me.isPending) return null;
  if (me.isError) {
    return (
      <main className="flex min-h-screen items-center justify-center px-4 text-center text-sm text-muted-foreground">
        <p>
          LiMa can’t be reached.{" "}
          <button type="button" className="text-signal underline-offset-4 hover:underline" onClick={() => void me.refetch()}>
            Try again
          </button>
        </p>
      </main>
    );
  }
  const user = me.data;
  if (!user) return <LoginScreen />;
  if (user.must_change_password) return <ChangePasswordScreen user={user} />;
  return <AuthUserContext.Provider value={user}>{children}</AuthUserContext.Provider>;
}
