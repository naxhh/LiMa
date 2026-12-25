/**
 * Stable data for the visual tests.
 *
 * Everything is mocked, so the snapshots never depend on the Rust server, a
 * database or real files. Keep the values fixed: changing one changes a
 * baseline on purpose, and that diff is the review signal.
 */
import type { components } from "../src/gen/openapi";

type S = components["schemas"];
type Project = S["ProjectListItem"];
type Tag = S["Tag"];

/** The clock the tests run at; every date below is relative to it. */
export const FROZEN_TIME = "2026-01-01T12:00:00.000Z";

const tag = (id: string, name: string, color: string, project_count: number): Tag => ({
  id,
  name,
  color,
  project_count,
  created_at: "2025-11-02T10:00:00.000Z",
  updated_at: "2025-12-20T10:00:00.000Z",
});

export const tags: Tag[] = [
  tag("tag-functional", "functional", "#5eead4", 3),
  tag("tag-garden", "garden", "#86efac", 2),
  tag("tag-office", "office", "#93c5fd", 1),
  tag("tag-prop", "prop", "#fca5a5", 1),
  tag("tag-tool", "tool", "#fcd34d", 1),
];

const project = (p: {
  id: string;
  name: string;
  description: string;
  folder: string;
  cover: string | null;
  preview?: string | null;
  tags: string[];
  formats: string[];
  assets: number;
  models: number;
  images: number;
  bytes: number;
  updated: string;
  favourite?: boolean;
  collections?: { id: string; name: string }[];
}): Project => ({
  id: p.id,
  name: p.name,
  description: p.description,
  folder_path: p.folder,
  main_image_id: p.cover,
  preview_id: p.preview ?? null,
  is_favourite: p.favourite ?? false,
  asset_count: p.assets,
  model_count: p.models,
  image_count: p.images,
  model_formats: p.formats,
  total_bytes: p.bytes,
  collections: p.collections ?? [],
  tags: p.tags.map((name) => {
    const t = tags.find((x) => x.name === name)!;
    return { id: t.id, name: t.name, color: t.color };
  }),
  created_at: "2025-11-10T09:00:00.000Z",
  updated_at: p.updated,
  last_scanned_at: "2025-12-31T22:10:00.000Z",
});

export const projects: Project[] = [
  project({
    id: "p-aeroponic",
    name: "Aeroponic tower",
    description: "Stackable growing tower with a 12 V pump housing.",
    folder: "aeroponic-tower",
    cover: "asset-cover-a",
    tags: ["functional", "garden"],
    formats: ["3MF", "STL"],
    assets: 6,
    models: 3,
    images: 3,
    bytes: 41_820_544,
    updated: "2025-12-30T18:30:00.000Z",
    favourite: true,
    collections: [
      { id: "col-favourites", name: "Favourites" },
      { id: "col-garden", name: "Garden" },
    ],
  }),
  project({
    id: "p-desk-tray",
    name: "Archivo desk tray",
    description: "Catch-all tray sized to a 220 mm print bed.",
    folder: "archivo-desk-tray",
    cover: null,
    preview: "asset-model-a",
    tags: ["office"],
    formats: ["STL"],
    assets: 2,
    models: 2,
    images: 0,
    bytes: 2_185_216,
    updated: "2025-12-29T11:05:00.000Z",
    collections: [{ id: "col-gifts", name: "Gifts" }],
  }),
  project({
    id: "p-spool-holder",
    name: "Bambu spool holder",
    description: "Wall mount, 608 bearings, no supports.",
    folder: "bambu-spool-holder",
    cover: "asset-cover-b",
    tags: ["functional", "tool"],
    formats: ["3MF"],
    assets: 4,
    models: 1,
    images: 3,
    bytes: 8_912_896,
    updated: "2025-12-28T08:40:00.000Z",
  }),
  project({
    id: "p-cable-clips",
    name: "Cable clip set",
    description: "Five sizes, snap fit, 0.2 mm clearance.",
    folder: "cable-clip-set",
    cover: "asset-cover-c",
    tags: ["functional", "office"],
    formats: ["STL"],
    assets: 3,
    models: 2,
    images: 1,
    bytes: 1_048_576,
    updated: "2025-12-24T16:20:00.000Z",
  }),
  project({
    id: "p-bookend",
    name: "Dragon bookend",
    description: "Two-part print, glued at the hip.",
    folder: "dragon-bookend",
    cover: "asset-cover-d",
    tags: ["prop"],
    formats: ["3MF", "STL"],
    assets: 5,
    models: 2,
    images: 3,
    bytes: 63_176_704,
    updated: "2025-12-19T20:15:00.000Z",
    favourite: true,
    collections: [
      { id: "col-favourites", name: "Favourites" },
      { id: "col-gifts", name: "Gifts" },
    ],
  }),
  project({
    id: "p-ender-feet",
    name: "Ender 3 feet",
    description: "Squash-ball feet that actually stay on.",
    folder: "ender-3-feet",
    cover: "asset-cover-e",
    tags: ["functional", "garden"],
    formats: ["STL"],
    assets: 2,
    models: 1,
    images: 1,
    bytes: 512_000,
    updated: "2025-12-11T07:55:00.000Z",
  }),
];

export const collections: S["Collection"][] = [
  {
    id: "col-favourites",
    name: "Favourites",
    description: "",
    is_favourites: true,
    owner_id: "user-admin",
    owner: "admin",
    visibility: "private",
    can_edit: true,
    project_count: 2,
    covers: [
      { project_id: "p-aeroponic", asset_id: "asset-cover-a" },
      { project_id: "p-bookend", asset_id: "asset-cover-d" },
    ],
    created_at: "2025-11-01T00:00:00.000Z",
    updated_at: "2025-12-30T18:30:00.000Z",
  },
  {
    id: "col-garden",
    name: "Garden",
    description: "Balcony and greenhouse prints.",
    is_favourites: false,
    owner_id: "user-admin",
    owner: "admin",
    visibility: "shared",
    can_edit: true,
    project_count: 2,
    covers: [
      { project_id: "p-aeroponic", asset_id: "asset-cover-a" },
      { project_id: "p-ender-feet", asset_id: "asset-cover-e" },
    ],
    created_at: "2025-11-08T00:00:00.000Z",
    updated_at: "2025-12-29T12:00:00.000Z",
  },
  {
    id: "col-gifts",
    name: "Gifts",
    description: "Things to print for other people.",
    is_favourites: false,
    owner_id: "user-admin",
    owner: "admin",
    visibility: "shared",
    can_edit: true,
    project_count: 2,
    covers: [{ project_id: "p-bookend", asset_id: "asset-cover-d" }],
    created_at: "2025-11-21T00:00:00.000Z",
    updated_at: "2025-12-19T21:00:00.000Z",
  },
];

const imageAsset = (id: string, file: string, bytes: number): S["ProjectAssetResponse"] => ({
  id,
  kind: "image",
  file_path: `images/${file}`,
  size_bytes: bytes,
  file_hash: "0".repeat(64),
});

export const projectDetail: S["ProjectDetailResponse"] = {
  id: "p-aeroponic",
  name: "Aeroponic tower",
  description:
    "Stackable growing tower with a 12 V pump housing.\n\nPrint the base in PETG, the baskets in PLA. The pump housing takes two M3 heat-set inserts.",
  folder_path: "aeroponic-tower",
  main_image_id: "asset-cover-a",
  is_favourite: true,
  source_url: "https://www.printables.com/model/123456-aeroponic-tower",
  source_author: "nax",
  source_license: "CC-BY-4.0",
  tags: [
    { id: "tag-functional", name: "functional", color: "#5eead4" },
    { id: "tag-garden", name: "garden", color: "#86efac" },
  ],
  collections: [{ id: "col-garden", name: "Garden" }],
  assets: [
    imageAsset("asset-cover-a", "front.jpg", 2_451_234),
    imageAsset("asset-side", "side.jpg", 2_048_100),
    imageAsset("asset-detail", "detail.jpg", 1_887_001),
  ],
  created_at: "2025-11-10T09:00:00.000Z",
  updated_at: "2025-12-30T18:30:00.000Z",
  last_scanned_at: "2025-12-31T22:10:00.000Z",
};

export const collectionDetail: S["CollectionDetailResponse"] = {
  ...collections[1],
  projects: projects.filter((p) => p.id === "p-aeroponic" || p.id === "p-ender-feet"),
};

export const stats: S["LibraryStatsResponse"] = {
  projects: projects.length,
  assets: 42,
  total_bytes: 117_704_448,
};

export const syncStatus: S["SyncStatusResponse"] = {
  running: false,
  run: null,
  watcher: {
    enabled: true,
    active: true,
    error: null,
    full_rescan_pending: false,
    last_event_at: "2025-12-31T22:10:00.000Z",
    last_triggered_at: "2025-12-31T22:10:05.000Z",
    pending_folders: [],
  },
};

export const trash: S["ListTrashResponse"] = {
  retention_days: 30,
  items: [
    {
      id: "trash-1",
      name: "Spool holder v1",
      folder_path: "spool-holder-v1",
      file_path: null,
      file_count: 4,
      size_bytes: 12_582_912,
      trashed_at: "2025-12-28T15:00:00.000Z",
      expires_at: "2026-01-27T15:00:00.000Z",
    },
    {
      id: "trash-2",
      name: "Dragon bookend",
      folder_path: "dragon-bookend",
      file_path: "wing-left.stl",
      file_count: 1,
      size_bytes: 4_194_304,
      trashed_at: "2025-12-31T09:30:00.000Z",
      expires_at: "2026-01-06T09:30:00.000Z",
    },
  ],
};

export const duplicates: S["DuplicatesResponse"] = {
  dismissed: 0,
  reclaimable_bytes: 8_388_608,
  shared_files: [],
  unhashed_files: 0,
  project_groups: [
    {
      key: "group-1",
      identical: true,
      shared_models: 2,
      reclaimable_bytes: 8_388_608,
      projects: [
        { ...projects[2], source_url: "https://www.printables.com/model/111-spool-holder" },
        {
          ...projects[2],
          id: "p-spool-holder-copy",
          name: "Bambu spool holder (copy)",
          folder_path: "bambu-spool-holder-copy",
          main_image_id: "asset-cover-b",
          tags: [],
          collections: [],
          is_favourite: false,
          updated_at: "2025-12-22T10:00:00.000Z",
        },
      ],
    },
  ],
};

export const backups: S["ListBackupsResponse"] = {
  directory: "/var/lib/lima/backups",
  interval_hours: 24,
  keep: 7,
  items: [
    { name: "lima-2026-01-01.json", size_bytes: 48_213, created_at: "2026-01-01T03:00:00.000Z" },
    { name: "lima-2025-12-31.json", size_bytes: 48_102, created_at: "2025-12-31T03:00:00.000Z" },
  ],
};

export const syncHistory: S["SyncHistoryResponse"] = { items: [], next_cursor: null };

export const collectionSyncs: S["CollectionSyncsResponse"] = { interval_hours: 24, items: [] };

export const ignoredFolders: S["ListIgnoredFoldersResponse"] = { items: [] };

export const bambuStatus: S["BambuStatusResponse"] = { logged_in: false, expires_at: null };

/** The site logins on the Profile page: one kept, one expired, one not set. */
export const integrations: S["IntegrationsResponse"] = {
  bambu: { configured: false, expires_at: null, expired: false, hint: null },
  thingiverse: { configured: true, expires_at: null, expired: false, hint: "9f3a" },
  printables: { configured: true, expires_at: 1767225600, expired: true, hint: "x7Qz" },
};

/** The signed-in user every page renders for. */
export const me: S["UserResponse"] = {
  id: "user-admin",
  username: "admin",
  email: null,
  role: "admin",
  must_change_password: false,
  preferences: {},
};

const user = (u: Pick<S["UserSummaryResponse"], "id" | "username" | "role"> & Partial<S["UserSummaryResponse"]>): S["UserSummaryResponse"] => ({
  email: null,
  disabled: false,
  must_change_password: false,
  active_sessions: 0,
  last_seen_at: null,
  created_at: "2025-11-01T08:00:00.000Z",
  ...u,
});

/** What the Users page lists: every status the page can show. */
export const users: S["UserSummaryResponse"][] = [
  user({ id: "user-admin", username: "admin", role: "admin", active_sessions: 2, last_seen_at: "2026-01-01T11:58:00.000Z" }),
  user({ id: "user-ana", username: "ana", role: "member", active_sessions: 1, last_seen_at: "2025-12-31T18:30:00.000Z", created_at: "2025-11-12T10:00:00.000Z" }),
  user({ id: "user-luis", username: "luis", role: "viewer", last_seen_at: "2025-12-20T09:15:00.000Z", created_at: "2025-11-20T10:00:00.000Z" }),
  user({ id: "user-marta", username: "marta", role: "member", must_change_password: true, created_at: "2025-12-31T16:00:00.000Z" }),
  user({ id: "user-pablo", username: "pablo", role: "member", disabled: true, last_seen_at: "2025-12-02T14:00:00.000Z", created_at: "2025-11-15T10:00:00.000Z" }),
];

/** What `POST /api/users` answers in the visual tests: a fixed user and a fixed fake password. */
export const createdUser: S["CreateUserResponse"] = {
  user: user({ id: "user-newbie", username: "newbie", role: "member", must_change_password: true, created_at: "2026-01-01T12:00:00.000Z" }),
  temporary_password: "tmp-pass-for-newbie",
};

const token = (t: Pick<S["TokenResponse"], "id" | "name" | "hint"> & Partial<S["TokenResponse"]>): S["TokenResponse"] => ({
  created_at: "2025-12-01T10:00:00.000Z",
  last_used_at: null,
  expires_at: null,
  expired: false,
  ...t,
});

/** What the Profile page lists: a token in use, one never used that expires, one past its expiry. */
export const tokens: { items: S["TokenResponse"][] } = {
  items: [
    token({ id: "tok-ext", name: "Browser extension", hint: "lima_Ab3", last_used_at: "2026-01-01T10:00:00.000Z" }),
    token({ id: "tok-script", name: "Backup script", hint: "lima_Zq8", created_at: "2025-12-20T09:00:00.000Z", expires_at: "2026-03-20T09:00:00.000Z" }),
    token({ id: "tok-old", name: "Old laptop", hint: "lima_K2x", created_at: "2025-09-01T10:00:00.000Z", last_used_at: "2025-11-02T08:00:00.000Z", expires_at: "2025-12-01T10:00:00.000Z", expired: true }),
  ],
};

/** What `POST /api/tokens` answers in the visual tests: a fixed token and a fixed fake value. */
export const createdToken: S["CreateTokenResponse"] = {
  token: "lima_FAKEtokenForVisualTestsOnly0123456789abcdefg",
  item: token({ id: "tok-new", name: "Laptop extension", hint: "lima_FAK", created_at: "2026-01-01T12:00:00.000Z" }),
};

const collection = (c: Pick<S["Collection"], "id" | "name" | "description" | "owner_id" | "owner" | "visibility" | "can_edit" | "updated_at"> & Partial<S["Collection"]>): S["Collection"] => ({
  is_favourites: false,
  project_count: 2,
  covers: [{ project_id: "p-aeroponic", asset_id: "asset-cover-a" }],
  created_at: "2025-11-01T00:00:00.000Z",
  ...c,
});

/**
 * The collections list as a member sees it: their own private collection (lock), their own
 * shared one, and another user's shared one (a "by marta" label, not editable).
 */
export const collectionsWithOwners: S["Collection"][] = [
  { ...collections[0], owner_id: "user-ana", owner: "ana" },
  collection({ id: "col-desk", name: "Desk toys", description: "Work in progress, not ready to share.", owner_id: "user-ana", owner: "ana", visibility: "private", can_edit: true, updated_at: "2025-12-30T09:00:00.000Z" }),
  { ...collections[1], owner_id: "user-ana", owner: "ana" },
  collection({ id: "col-upgrades", name: "Printer upgrades", description: "Mods for the shared printers.", owner_id: "user-marta", owner: "marta", visibility: "shared", can_edit: false, updated_at: "2025-12-28T15:00:00.000Z" }),
];

/** One of the member's own private collections, for the edit dialog. */
export const privateCollectionDetail: S["CollectionDetailResponse"] = {
  ...collectionsWithOwners[1],
  projects: projects.filter((p) => p.id === "p-aeroponic" || p.id === "p-ender-feet"),
};
