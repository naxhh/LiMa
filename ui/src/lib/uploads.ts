import * as tus from "tus-js-client";

import { apiJson } from "@/lib/api";
import { formatBytes } from "@/lib/format";

const ENDPOINT = "/api/uploads";
const CHUNK_SIZE = 50 * 1024 * 1024;
const MAX_PARALLEL = 3;
const RETRY_DELAYS = [0, 1000, 3000, 5000, 10000];

export type UploadBundleResponse = {
  id: string;
  files: string[];
  failed: FailedUpload[];
};

export type FailedUpload = { name: string; reason: string };

/** Why the server (or the network) refused an upload, in words for the user. */
function failureReason(error: unknown): string {
  const response = error instanceof tus.DetailedError ? error.originalResponse : null;
  if (!response) return "The connection failed.";
  try {
    const { error: refusal } = JSON.parse(response.getBody()) as {
      error?: { code?: string; message?: string; details?: { needed_bytes: number; available_bytes: number } };
    };
    if (refusal?.code === "insufficient_storage" && refusal.details) {
      const { needed_bytes, available_bytes } = refusal.details;
      return `Not enough disk space on the server: this needs ${formatBytes(needed_bytes)} and ${formatBytes(available_bytes)} is available. Ask an admin to free some space.`;
    }
    if (refusal?.message) return refusal.message;
  } catch {
    // Not from LiMa: a proxy in front of it, for instance.
  }
  return `Request failed (${response.getStatus()})`;
}

/** As tus does by default (0 is no answer), but a full disk won't have room a few seconds later either. */
export function shouldRetry(status: number): boolean {
  if (status === 507) return false;
  return status < 400 || status >= 500 || status === 409 || status === 423;
}

function uploadFile(bundleId: string, file: File, onProgress: (sent: number) => void): Promise<void> {
  return new Promise((resolve, reject) => {
    const upload = new tus.Upload(file, {
      endpoint: ENDPOINT,
      chunkSize: CHUNK_SIZE,
      retryDelays: RETRY_DELAYS,
      removeFingerprintOnSuccess: true,
      metadata: {
        bundle_id: bundleId,
        filename: file.name,
        mtime: String(file.lastModified),
      },
      onShouldRetry: (error) => shouldRetry(error.originalResponse?.getStatus() ?? 0) && navigator.onLine,
      onError: (error) => {
        // Read before `abort`, which clears the response.
        const reason = failureReason(error);
        // Nothing resumes it after this, and its bytes would take up space for a day.
        void upload.abort(true).catch(() => {});
        reject(new Error(reason));
      },
      onProgress: (sent) => onProgress(sent),
      onSuccess: () => resolve(),
    });

    // Continue a partial upload of this file, but only into this bundle: a leftover from an
    // earlier attempt would finish in that attempt's bundle and be missing from this one.
    void upload.findPreviousUploads().then(
      (previous) => {
        const same = previous.find((p) => p.metadata?.bundle_id === bundleId);
        if (same) upload.resumeFromPreviousUpload(same);
        upload.start();
      },
      (error: unknown) => reject(new Error(failureReason(error))),
    );
  });
}

/**
 * Creates an empty bundle and uploads every file into it with tus, resuming partial
 * uploads from earlier attempts. Three files at a time; `onProgress` is the total across
 * all of them. Files that still fail land in `failed`.
 */
export async function uploadToBundle(
  files: File[],
  onProgress: (sent: number, total: number) => void,
): Promise<UploadBundleResponse> {
  const bundle = await apiJson<{ id: string }>("POST", "/bundles/new");
  const total = files.reduce((sum, file) => sum + file.size, 0);
  const sent = new Array<number>(files.length).fill(0);
  const report = () => onProgress(sent.reduce((sum, bytes) => sum + bytes, 0), total);
  report();

  const uploaded: string[] = [];
  const failed: FailedUpload[] = [];
  let next = 0;

  const worker = async () => {
    while (next < files.length) {
      const index = next++;
      const file = files[index];
      try {
        await uploadFile(bundle.id, file, (bytes) => {
          sent[index] = bytes;
          report();
        });
        uploaded.push(file.name);
      } catch (error) {
        failed.push({ name: file.name, reason: (error as Error).message });
      }
      report();
    }
  };

  await Promise.all(Array.from({ length: Math.min(MAX_PARALLEL, files.length) }, worker));

  return { id: bundle.id, files: uploaded, failed };
}
