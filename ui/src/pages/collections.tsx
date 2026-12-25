import * as React from "react";
import { Link, useNavigate } from "react-router-dom";
import { Lock, Plus, Star } from "lucide-react";

import { useAuthUser, useCan } from "@/lib/auth";
import { useCollections, useMineOnly } from "@/lib/collections";
import { timeAgo } from "@/lib/format";
import { apiErrorMessage } from "@/lib/tags";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { PageBody, PageHero } from "@/components/layout";
import { CollectionMosaic } from "@/components/collection-mosaic";
import { CollectionFormDialog } from "@/components/collection-form-dialog";

export function CollectionsPage() {
  const collectionsQ = useCollections();
  const navigate = useNavigate();
  const canEdit = useCan()("edit");
  const me = useAuthUser();
  const [creating, setCreating] = React.useState(false);
  const [mineOnly, setMineOnly] = useMineOnly();
  const all = collectionsQ.data ?? [];
  const mine = all.filter((c) => c.owner_id === me.id);
  const collections = mineOnly ? mine : all;

  return (
    <div>
      <PageHero
        index="03"
        label="Collections"
        title="Collections"
        subtitle={`${collections.length} collection${collections.length === 1 ? "" : "s"} · hand-picked groups of projects`}
      />

      <PageBody className="pt-7 pb-16">
        {collectionsQ.isError ? (
          <div className="text-sm text-destructive">Failed to load collections: {apiErrorMessage(collectionsQ.error)}</div>
        ) : null}

        {!collectionsQ.isLoading && !collectionsQ.isError && all.length === 0 ? (
          <div className="bg-dots rounded-xl border border-dashed p-10 text-center">
            <div className="font-display text-xl font-semibold">No collections yet</div>
            <p className="mt-2 text-sm text-muted-foreground">
              Group projects however you like: a gift list, printer upgrades, things to print next.
            </p>
            {canEdit ? (
              <Button className="mt-5" onClick={() => setCreating(true)}>
                <Plus strokeWidth={2.4} />
                Create your first collection
              </Button>
            ) : null}
          </div>
        ) : null}

        {mine.length < all.length ? (
          <div role="group" aria-label="Show collections" className="mb-5 flex gap-2">
            {[
              { label: "All", value: false },
              { label: "Mine", value: true },
            ].map((o) => (
              <button
                key={o.label}
                type="button"
                aria-pressed={mineOnly === o.value}
                onClick={() => setMineOnly(o.value)}
                className={cn(
                  "h-8 cursor-pointer rounded-full border px-3 text-[13px] transition-colors",
                  mineOnly === o.value ? "border-signal bg-signal-soft" : "border-input bg-card hover:border-dim",
                )}
              >
                {o.label}
              </button>
            ))}
          </div>
        ) : null}

        <div className="grid grid-cols-2 gap-3 sm:grid-cols-[repeat(auto-fill,minmax(280px,1fr))] sm:gap-5">
          {collectionsQ.isLoading
            ? Array.from({ length: 4 }, (_, i) => (
                <div key={i} className="bg-dots aspect-[4/3] animate-pulse rounded-xl border bg-card" aria-hidden />
              ))
            : collections.map((c) => (
                <Link
                  key={c.id}
                  to={`/collections/${c.id}`}
                  className="group flex flex-col overflow-hidden rounded-xl border bg-card transition hover:-translate-y-0.5 hover:border-line-strong focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                >
                  <div className="corners relative border-b">
                    <CollectionMosaic covers={c.covers} className="aspect-[4/3]" />
                    <span className="absolute bottom-2.5 left-3 z-[3] rounded bg-black/65 px-1.5 py-0.5 font-mono text-[10px] text-white/85">
                      {c.project_count} project{c.project_count === 1 ? "" : "s"}
                    </span>
                  </div>
                  <div className="flex flex-1 flex-col gap-1.5 px-4 pt-3.5 pb-4">
                    <h2 className="font-display line-clamp-2 flex items-center gap-1.5 text-[17px] leading-tight font-semibold tracking-tight">
                      {c.is_favourites ? <Star className="size-4 shrink-0 fill-warn text-warn" aria-hidden /> : null}
                      {c.name}
                      {c.visibility === "private" && !c.is_favourites ? <Lock className="size-3.5 shrink-0 text-dim" aria-label="Private" /> : null}
                    </h2>
                    {c.description || c.is_favourites ? (
                      <p className="line-clamp-2 text-sm text-muted-foreground">
                        {c.description || "Projects you starred"}
                      </p>
                    ) : null}
                    <span className="mt-auto pt-2 font-mono text-[11px] text-dim">
                      {/* Two columns on phones: no room for the owner, the collection's page has it. */}
                      <span className="hidden sm:inline">by {c.owner_id === me.id ? "me" : c.owner} · </span>
                      updated {timeAgo(c.updated_at)}
                    </span>
                  </div>
                </Link>
              ))}
        </div>
      </PageBody>

      <CollectionFormDialog open={creating} onOpenChange={setCreating} onSaved={(c) => navigate(`/collections/${c.id}`)} />
    </div>
  );
}
