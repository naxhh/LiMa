/** Shown before a Printables import when LiMa has no login to download the files with. */
export function PrintablesLoginNotice() {
  return (
    <div role="note" className="space-y-1 rounded-xl border bg-secondary/30 p-3 text-sm">
      <div className="font-medium">Printables needs your login to download files</div>
      <div className="text-muted-foreground">
        LiMa can’t see that you are logged in on printables.com. Add your login in{" "}
        <a href="/profile" target="_blank" rel="noopener noreferrer" className="text-signal underline-offset-4 hover:underline">
          Profile → Site logins
        </a>
        , or import with the browser extension.
      </div>
    </div>
  );
}
