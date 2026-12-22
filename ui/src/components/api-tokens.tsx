import * as React from "react";
import { Check, Copy, KeyRound, Plus, Trash2 } from "lucide-react";
import { toast } from "sonner";

import { copyText } from "@/lib/clipboard";
import { timeAgo } from "@/lib/format";
import { apiErrorMessage } from "@/lib/tags";
import { EXPIRIES, useTokenActions, useTokens, type ApiToken, type CreatedToken } from "@/lib/tokens";
import { cn } from "@/lib/utils";
import { Field } from "@/components/auth-screens";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";

const formatDate = (iso: string) => new Date(iso).toLocaleDateString("en-US", { year: "numeric", month: "short", day: "numeric" });

/** Your API tokens: for the browser extension and scripts, which can't sign in with a password. */
export function ApiTokensCard() {
  const tokensQ = useTokens();
  const actions = useTokenActions();
  // One dialog for the whole flow: the form, then the one-time token, over a single overlay.
  const [newOpen, setNewOpen] = React.useState(false);
  const [created, setCreated] = React.useState<CreatedToken | null>(null);
  const [revoking, setRevoking] = React.useState<ApiToken | null>(null);
  const tokens = tokensQ.data ?? [];

  const revoke = async (t: ApiToken) => {
    try {
      await actions.revoke(t.id);
      toast.success(`Revoked “${t.name}”`, { description: "It stopped working at once." });
    } catch (err) {
      toast.error("Couldn’t revoke the token", { description: apiErrorMessage(err) });
    }
  };

  return (
    <section aria-labelledby="tokens-h" className="flex flex-col gap-4 rounded-xl border bg-card p-4.5 md:col-span-2">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 id="tokens-h" className="font-display text-[17px] font-semibold">
            API tokens
          </h2>
          <p className="mt-1 text-sm text-muted-foreground">
            For the browser extension and scripts. A token can do what you can do, and no more. Revoke it if it leaks.
          </p>
        </div>
        <Button
          size="sm"
          onClick={() => {
            setCreated(null);
            setNewOpen(true);
          }}
        >
          <Plus strokeWidth={2.4} />
          New token
        </Button>
      </div>

      {tokensQ.isLoading ? (
        <div aria-busy className="h-[72px] animate-pulse rounded-lg bg-muted/30" />
      ) : tokensQ.isError ? (
        <div role="alert" className="flex flex-col items-start gap-3 text-sm sm:flex-row sm:items-center sm:justify-between">
          <span className="text-destructive">Couldn’t load your tokens: {apiErrorMessage(tokensQ.error)}</span>
          <Button variant="outline" size="sm" onClick={() => void tokensQ.refetch()}>
            Try again
          </Button>
        </div>
      ) : tokens.length === 0 ? (
        <div className="bg-dots flex flex-col items-center justify-center gap-1 rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          <KeyRound className="size-5" aria-hidden />
          <p className="font-medium text-foreground">No API tokens yet</p>
          <p>Create one to connect the browser extension to this LiMa.</p>
        </div>
      ) : (
        <ul className="overflow-hidden rounded-lg border">
          {tokens.map((t) => (
            <TokenRow key={t.id} token={t} onRevoke={() => setRevoking(t)} />
          ))}
        </ul>
      )}

      <NewTokenDialog open={newOpen} created={created} onClose={() => setNewOpen(false)} onCreate={async (name, days) => setCreated(await actions.create(name, days))} />
      <Dialog open={revoking !== null} onOpenChange={(o) => !o && setRevoking(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{`Revoke “${revoking?.name}”?`}</DialogTitle>
            <DialogDescription>Whatever uses this token stops working at once. You can create a new one at any time.</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setRevoking(null)}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                const t = revoking;
                setRevoking(null);
                if (t) void revoke(t);
              }}
            >
              Revoke
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

function expiryText(t: ApiToken): string {
  if (!t.expires_at) return "never expires";
  return t.expired ? `expired ${formatDate(t.expires_at)}` : `expires ${formatDate(t.expires_at)}`;
}

function TokenRow({ token: t, onRevoke }: { token: ApiToken; onRevoke: () => void }) {
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b px-4 py-3 last:border-b-0">
      <div className="min-w-0 flex-1 basis-full sm:basis-48">
        <div className="flex min-w-0 items-center gap-2 text-sm">
          <span className={cn("truncate font-medium", t.expired && "text-muted-foreground line-through")}>{t.name}</span>
          {t.expired ? <Badge variant="destructive">Expired</Badge> : null}
        </div>
        <div className="mt-0.5 font-mono text-[11px] text-dim">
          {t.hint}… · created {formatDate(t.created_at)} · {expiryText(t)}
        </div>
      </div>
      <div className="font-mono text-xs text-muted-foreground">{t.last_used_at ? `used ${timeAgo(t.last_used_at)}` : "never used"}</div>
      <Button variant="outline" size="sm" onClick={onRevoke} aria-label={`Revoke ${t.name}`}>
        <Trash2 />
        Revoke
      </Button>
    </li>
  );
}

/** The form and, once the token exists, its one-time value (one overlay, like the new-user dialog). */
function NewTokenDialog({
  open,
  created,
  onClose,
  onCreate,
}: {
  open: boolean;
  created: CreatedToken | null;
  onClose: () => void;
  onCreate: (name: string, expiresInDays: number | null) => Promise<void>;
}) {
  // The token is only in the create response: nothing but its own button closes it.
  const locked = created !== null;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && !locked && onClose()}>
      <DialogContent
        showCloseButton={!locked}
        onEscapeKeyDown={(e) => locked && e.preventDefault()}
        onInteractOutside={(e) => locked && e.preventDefault()}
      >
        {created ? <TokenValue created={created} onClose={onClose} /> : <NewTokenForm onCancel={onClose} onCreate={onCreate} />}
      </DialogContent>
    </Dialog>
  );
}

function NewTokenForm({ onCancel, onCreate }: { onCancel: () => void; onCreate: (name: string, expiresInDays: number | null) => Promise<void> }) {
  const [name, setName] = React.useState("");
  const [days, setDays] = React.useState<number | null>(null);
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setPending(true);
    setError(null);
    try {
      await onCreate(name.trim(), days);
    } catch (err) {
      setError(apiErrorMessage(err));
      setPending(false);
    }
  };

  return (
    <form className="grid gap-4" onSubmit={submit}>
      <DialogHeader>
        <DialogTitle>New API token</DialogTitle>
        <DialogDescription>It is shown once. Anything that has it can act as you, so keep it as private as your password.</DialogDescription>
      </DialogHeader>
      <Field id="new-token-name" label="Name">
        <Input id="new-token-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Browser extension" maxLength={64} autoComplete="off" spellCheck={false} autoFocus />
        <p className="text-xs text-muted-foreground">What it is for, so you know which to revoke later.</p>
      </Field>
      <fieldset className="space-y-1.5">
        <legend className="text-sm font-medium">Expires</legend>
        <div className="flex flex-wrap gap-2">
          {EXPIRIES.map((x) => (
            <label
              key={x.label}
              className={cn("flex cursor-pointer items-center gap-2 rounded-lg border px-3 py-2 text-sm", days === x.days ? "border-signal bg-signal-soft" : "hover:border-line-strong")}
            >
              <input type="radio" name="new-token-expiry" className="accent-[var(--signal)]" checked={days === x.days} onChange={() => setDays(x.days)} />
              {x.label}
            </label>
          ))}
        </div>
      </fieldset>
      {error ? <div role="alert" className="text-sm text-destructive">{error}</div> : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" disabled={pending || name.trim().length === 0}>
          {pending ? "Creating…" : "Create token"}
        </Button>
      </DialogFooter>
    </form>
  );
}

/** The token is only in this response: closing the dialog loses it. */
function TokenValue({ created, onClose }: { created: CreatedToken; onClose: () => void }) {
  const inputRef = React.useRef<HTMLInputElement>(null);
  const [copied, setCopied] = React.useState(false);

  const copy = async () => {
    if (await copyText(created.token, inputRef.current)) {
      setCopied(true);
    } else {
      // The text is selected already; the browser just won't let the page copy it.
      toast("Press Ctrl+C to copy");
    }
  };

  return (
    <>
      <DialogHeader>
        <DialogTitle>{`Token “${created.item.name}” created`}</DialogTitle>
        <DialogDescription>Copy it now: this is the only time it is shown. In the browser extension, paste it in the options page.</DialogDescription>
      </DialogHeader>
      <Field id="api-token-value" label="API token">
        <div className="flex flex-col gap-2 sm:flex-row">
          <Input id="api-token-value" ref={inputRef} readOnly autoFocus value={created.token} className="font-mono" onFocus={(e) => e.currentTarget.select()} />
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
