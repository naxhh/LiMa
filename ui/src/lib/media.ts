export function joinUrlSegments(...segs: string[]) {
  return segs
    .flatMap((s) => s.split("/"))
    .filter(Boolean)
    .map(encodeURIComponent)
    .join("/");
}

/** Bumped with the server's thumbnail format (see `crates/indexer/src/thumbnails.rs`).
 *  A new query string makes browsers fetch regenerated thumbnails instead of cached bytes. */
export const THUMB_FORMAT = 2;

export function thumbUrl(projectId: string, assetId: string) {
  return `/media/thumbs/${encodeURIComponent(projectId)}/${encodeURIComponent(assetId)}.jpg?v=${THUMB_FORMAT}`;
}

/** Bumped with the server's preview mesh format (see `crates/indexer/src/preview_mesh.rs`).
 *  The server lets browsers keep a mesh for a year, so a new query string is what makes them
 *  fetch meshes built with the newer format (v2: colours). */
export const PREVIEW_FORMAT = 2;

/** Decimated mesh built by the server for the 3D viewer (see `crates/indexer/src/preview_mesh.rs`). */
export function previewMeshUrl(projectId: string, assetId: string, opts: { colourOnly?: boolean } = {}) {
  const url = `/api/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/preview?v=${PREVIEW_FORMAT}`;
  // `colour=true`: the server answers 204 when the model has no colours.
  return opts.colourOnly ? `${url}&colour=true` : url;
}

export function libraryUrl(projectFolderPath: string, filePath: string) {
  return `/media/library/${joinUrlSegments(projectFolderPath, filePath)}`;
}

/** Zip of every file in the project (streamed by the server). */
export function projectDownloadUrl(projectId: string) {
  return `/api/projects/${encodeURIComponent(projectId)}/download`;
}

/** A file inside a zip asset, streamed out of the archive. */
export function zipEntryUrl(projectId: string, assetId: string, path: string, download = false) {
  const q = new URLSearchParams({ path });
  if (download) q.set("download", "true");
  return `/api/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/zip/entry?${q}`;
}
