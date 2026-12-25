import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import { CreateProjectDialog } from "./create-project-dialog";
import { ImportAssetsDialog } from "./import-assets-dialog";

/** What the server answers per file name: an error body, or null for no answer at all. Others upload fine. */
const refused = vi.hoisted(() => new Map<string, string | null>());
/** Uploads told to delete what they had stored. */
const terminated = vi.hoisted(() => [] as string[]);

vi.mock("tus-js-client", () => {
  class DetailedError extends Error {
    originalResponse: unknown;
    aborted = false;
    constructor(body: string | null) {
      super("tus");
      this.originalResponse =
        body === null ? null : { getBody: () => (this.aborted ? "" : body), getStatus: () => (this.aborted ? 0 : 413) };
    }
  }
  class Upload {
    file: File;
    error?: DetailedError;
    options: { onSuccess: () => void; onError: (e: Error) => void };
    constructor(file: File, options: Upload["options"]) {
      this.file = file;
      this.options = options;
    }
    /** Like the real one, it takes the response away with the request. */
    abort(terminate: boolean) {
      if (this.error) this.error.aborted = true;
      if (terminate) terminated.push(this.file.name);
      return Promise.resolve();
    }
    findPreviousUploads = () => Promise.resolve([]);
    start() {
      const answer = refused.get(this.file.name);
      if (answer === undefined) this.options.onSuccess();
      else this.options.onError((this.error = new DetailedError(answer)));
    }
  }
  return { DetailedError, Upload };
});

const tooLarge = JSON.stringify({ error: { message: "The upload is larger than this server accepts." } });

async function pick(...names: string[]) {
  const input = document.querySelector<HTMLInputElement>('input[type="file"]')!;
  await userEvent.upload(input, names.map((n) => new File(["x"], n, { type: n.endsWith(".jpg") ? "image/jpeg" : "" })));
}

beforeEach(() => {
  refused.clear();
  terminated.length = 0;
  mockApi({ "POST /api/bundles/new": { id: "b1" }, "GET /api/tags": { items: [] } });
});

describe("failed uploads", () => {
  it("names the files that failed and still imports the rest", async () => {
    refused.set("big.stl", tooLarge).set("cover.jpg", null).set("proxied.stl", "<html>");
    renderApp(<ImportAssetsDialog projectId="p1" onImported={() => {}} open />);
    await pick("ok.stl", "big.stl", "cover.jpg", "proxied.stl");

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("won't be imported");
    expect(alert).toHaveTextContent("big.stl: The upload is larger than this server accepts.");
    expect(alert).toHaveTextContent("cover.jpg: The connection failed.");
    expect(alert).toHaveTextContent("proxied.stl: Request failed (413)");
    expect(alert).not.toHaveTextContent("ok.stl");
    // A cover that never arrived isn't sent as the cover.
    expect(screen.getByRole("combobox")).toHaveValue("");
    expect(screen.getByRole("button", { name: "Import" })).toBeEnabled();
  });

  it("doesn't import when nothing arrived", async () => {
    refused.set("big.stl", tooLarge);
    renderApp(<ImportAssetsDialog projectId="p1" onImported={() => {}} open />);
    await pick("big.stl");
    expect(await screen.findByRole("alert")).toHaveTextContent("Upload failed:");
    expect(screen.getByRole("button", { name: "Import" })).toBeDisabled();
  });

  it("says how much is missing on a full disk, and drops the partial upload", async () => {
    const error = { code: "insufficient_storage", message: "Full.", details: { needed_bytes: 4 * 1024 ** 3, available_bytes: 1024 ** 3 } };
    refused.set("big.stl", JSON.stringify({ error }));
    renderApp(<ImportAssetsDialog projectId="p1" onImported={() => {}} open />);
    await pick("big.stl");
    expect(await screen.findByRole("alert")).toHaveTextContent("this needs 4.0 GB and 1.0 GB is available");
    expect(terminated).toEqual(["big.stl"]);
  });

  it("doesn't create a project when nothing arrived", async () => {
    refused.set("big.stl", tooLarge);
    renderApp(<CreateProjectDialog open />);
    await userEvent.type(screen.getAllByRole("textbox")[0], "Boat");
    await pick("big.stl");
    expect(await screen.findByRole("alert")).toHaveTextContent("big.stl: The upload is larger");
    expect(screen.getByRole("button", { name: "Create" })).toBeDisabled();
  });

  it("says nothing when every file arrived", async () => {
    renderApp(<ImportAssetsDialog projectId="p1" onImported={() => {}} open />);
    await pick("ok.stl");
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Import" })).toBeEnabled());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
