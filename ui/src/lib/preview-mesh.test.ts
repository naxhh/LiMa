import { describe, expect, it } from "vitest";

import { parsePreviewMesh } from "./preview-mesh";

/** A triangle in the server's format. `colours` is RGBA per vertex; leave it out for `LMP1`. */
function mesh(colours?: number[][]): Uint8Array {
  const vertices = 3;
  const colourBytes = colours ? vertices * 4 : 0;
  const bytes = new Uint8Array(12 + vertices * 24 + colourBytes + 3 * 4);
  const view = new DataView(bytes.buffer);
  bytes.set([...(colours ? "LMP2" : "LMP1")].map((c) => c.charCodeAt(0)));
  view.setUint32(4, vertices, true);
  view.setUint32(8, 3, true);
  [0, 0, 0, 10, 0, 0, 0, 10, 0].forEach((v, i) => view.setFloat32(12 + i * 4, v, true));
  [0, 0, 1, 0, 0, 1, 0, 0, 1].forEach((v, i) => view.setFloat32(12 + vertices * 12 + i * 4, v, true));
  const coloursAt = 12 + vertices * 24;
  colours?.forEach((rgba, v) => bytes.set(rgba, coloursAt + v * 4));
  [0, 1, 2].forEach((v, i) => view.setUint32(coloursAt + colourBytes + i * 4, v, true));
  return bytes;
}

describe("parsePreviewMesh", () => {
  it("reads a plain mesh", () => {
    const data = parsePreviewMesh(mesh());
    expect([...data.positions.slice(3, 6)]).toEqual([10, 0, 0]);
    expect([...data.indices]).toEqual([0, 1, 2]);
    expect(data.colours).toBeNull();
    expect(data.palette).toEqual([]);
  });

  it("reads colours as linear RGB and lists the palette, most used first", () => {
    const red = [255, 0, 0, 255];
    const grey = [128, 128, 128, 255];
    const data = parsePreviewMesh(mesh([red, grey, grey]));
    expect([...data.indices]).toEqual([0, 1, 2]);
    expect([...data.colours!.slice(0, 3)]).toEqual([1, 0, 0]);
    // sRGB 128 is about 0.216 in linear light.
    expect(data.colours![3]).toBeCloseTo(0.2158, 3);
    expect(data.palette).toEqual(["#808080", "#ff0000"]);
  });

  it("reads a mesh that is a view into a bigger buffer", () => {
    const inner = mesh([[0, 255, 0, 255], [0, 255, 0, 255], [0, 255, 0, 255]]);
    // The mesh starts at a 4-aligned offset, as when it is a slice of a bigger download.
    const outer = new Uint8Array(inner.length + 8);
    outer.set(inner, 8);
    const data = parsePreviewMesh(outer.subarray(8));
    expect([...data.indices]).toEqual([0, 1, 2]);
    expect(data.palette).toEqual(["#00ff00"]);
  });

  it("rejects other data and truncated meshes", () => {
    expect(() => parsePreviewMesh(new Uint8Array(4))).toThrow(/Unrecognised/);
    expect(() => parsePreviewMesh(new TextEncoder().encode("<html>not a mesh at all</html>"))).toThrow(/Unrecognised/);
    expect(() => parsePreviewMesh(mesh().subarray(0, 40))).toThrow(/Truncated/);
  });
});
