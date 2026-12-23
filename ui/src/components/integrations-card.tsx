import * as React from "react";
import { toast } from "sonner";

import { useAuthUser } from "@/lib/auth";
import {
  useIntegrationActions,
  useIntegrations,
  type IntegrationStatus,
  type PastedProvider,
  type Provider,
} from "@/lib/integrations";
import { useBambuStatus } from "@/lib/bambu";
import { apiErrorMessage } from "@/lib/tags";
import { BambuLogin } from "@/components/bambu-login";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

const formatDate = (unixSeconds: number) =>
  new Date(unixSeconds * 1000).toLocaleDateString("en-US", { year: "numeric", month: "short", day: "numeric" });

const PROVIDERS: { id: Provider; name: string; what: string }[] = [
  {
    id: "bambu",
    name: "MakerWorld (Bambu Lab)",
    what: "Needed to download files from MakerWorld. Collections you keep in sync use it in the background.",
  },
  {
    id: "thingiverse",
    name: "Thingiverse",
    what: "An app token from thingiverse.com/apps/create. Needed to import from Thingiverse.",
  },
  {
    id: "printables",
    name: "Printables",
    what: "Printables only gives files to signed-in users. Paste the auth.access_token cookie of a logged-in printables.com tab (dev tools → Application → Cookies). It expires, so a fresh one is needed now and then.",
  },
];

/** The logins LiMa keeps for you on the sites it imports from. Only you can use them, and syncs of your collections. */
export function IntegrationsCard() {
  const { role } = useAuthUser();
  // Viewers can't import, so they have nothing to log in for.
  const canImport = role !== "viewer";
  const integrationsQ = useIntegrations(canImport);
  const actions = useIntegrationActions();
  // Logging in from the import dialog only leaves a cookie in this browser: imports work, syncs don't.
  const bambuQ = useBambuStatus(integrationsQ.data?.bambu.configured === false);
  const [editing, setEditing] = React.useState<Provider | null>(null);

  if (!canImport) return null;
  const data = integrationsQ.data;

  const remove = async (provider: Provider, name: string) => {
    try {
      await actions.remove(provider);
      toast.success(`Removed your ${name} login`);
    } catch (err) {
      toast.error("Couldn’t remove it", { description: apiErrorMessage(err) });
    }
  };

  return (
    <section aria-labelledby="integrations-h" className="flex flex-col gap-4 rounded-xl border bg-card p-4.5 md:col-span-2">
      <div>
        <h2 id="integrations-h" className="font-display text-[17px] font-semibold">
          Site logins
        </h2>
        <p className="mt-1 text-sm text-muted-foreground">
          Your own account on each site, for your imports and for syncing your collections. Nobody else’s imports use it, and it is never shown again.
        </p>
      </div>

      {integrationsQ.isLoading ? <div className="text-sm text-muted-foreground">Loading…</div> : null}
      {integrationsQ.isError ? <div role="alert" className="text-sm text-destructive">{apiErrorMessage(integrationsQ.error)}</div> : null}

      {data ? (
        <ul className="divide-y rounded-lg border">
          {PROVIDERS.map((p) => (
            <li key={p.id} className="flex flex-col gap-3 p-3.5">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <h3 className="text-sm font-medium">{p.name}</h3>
                    <StatusLine status={data[p.id]} browserOnly={p.id === "bambu" && bambuQ.data?.logged_in === true} />
                  </div>
                  <p className="mt-1 max-w-xl text-xs text-muted-foreground">{p.what}</p>
                </div>
                <div className="flex shrink-0 gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label={`${data[p.id].configured ? "Replace" : "Add"} ${p.name} login`}
                    onClick={() => setEditing(editing === p.id ? null : p.id)}
                  >
                    {data[p.id].configured ? "Replace" : "Add"}
                  </Button>
                  {data[p.id].configured ? (
                    <Button variant="ghost" size="sm" aria-label={`Remove ${p.name} login`} onClick={() => void remove(p.id, p.name)}>
                      Remove
                    </Button>
                  ) : null}
                </div>
              </div>
              {editing === p.id ? (
                p.id === "bambu" ? (
                  <BambuLogin
                    onLoggedIn={() => {
                      void actions
                        .saveBambu()
                        .then(() => {
                          setEditing(null);
                          toast.success("Your MakerWorld login is saved");
                        })
                        .catch((err: unknown) => toast.error("Couldn’t save the login", { description: apiErrorMessage(err) }));
                    }}
                  />
                ) : (
                  <PasteToken
                    provider={p.id}
                    name={p.name}
                    onDone={() => setEditing(null)}
                    save={(token) => actions.setToken(p.id as PastedProvider, token)}
                  />
                )
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}

function StatusLine({ status, browserOnly }: { status: IntegrationStatus; browserOnly: boolean }) {
  if (!status.configured) {
    return <span className="text-xs text-muted-foreground">{browserOnly ? "Signed in on this browser only" : "Not connected"}</span>;
  }
  const { expired } = status;
  return (
    <span className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
      <span className={expired ? "text-destructive" : "text-foreground"}>{expired ? "Expired" : "Connected"}</span>
      {status.hint ? <span className="font-mono">…{status.hint}</span> : null}
      {status.expires_at != null ? <span>{expired ? "since" : "until"} {formatDate(status.expires_at)}</span> : null}
    </span>
  );
}

function PasteToken({ provider, name, save, onDone }: { provider: PastedProvider; name: string; save: (token: string) => Promise<void>; onDone: () => void }) {
  const [token, setToken] = React.useState("");
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setPending(true);
    setError(null);
    try {
      await save(token);
      toast.success(`Your ${name} login is saved`);
      onDone();
    } catch (err) {
      setError(apiErrorMessage(err));
    } finally {
      setPending(false);
    }
  };

  return (
    <form className="flex flex-col gap-2 sm:flex-row sm:items-start" onSubmit={(e) => void submit(e)}>
      <div className="flex-1 space-y-1">
        <Input
          type="password"
          autoComplete="off"
          aria-label={`${name} token`}
          placeholder={provider === "thingiverse" ? "Thingiverse app token" : "auth.access_token value"}
          value={token}
          onChange={(e) => setToken(e.target.value)}
          aria-invalid={error != null}
        />
        {error ? <div role="alert" className="text-xs text-destructive">{error}</div> : null}
      </div>
      <div className="flex gap-2">
        <Button type="submit" size="sm" disabled={pending || token.trim().length === 0}>
          {pending ? "Checking…" : "Save"}
        </Button>
        <Button type="button" variant="ghost" size="sm" onClick={onDone}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
