import type { UploadBundleResponse } from "@/lib/uploads";

/** Names the files of an upload that didn't arrive, and why. Nothing when they all did. */
export function FailedUploads({ upload }: { upload: UploadBundleResponse | undefined }) {
  if (!upload || upload.failed.length === 0) return null;
  return (
    <div role="alert" className="space-y-1 text-sm text-destructive">
      <div>
        {upload.files.length === 0
          ? "Upload failed:"
          : "These files couldn't be uploaded and won't be imported:"}
      </div>
      <ul className="max-h-32 overflow-y-auto">
        {upload.failed.map((f, i) => (
          <li key={i} className="break-words">
            <span className="font-medium">{f.name}</span>: {f.reason}
          </li>
        ))}
      </ul>
    </div>
  );
}
