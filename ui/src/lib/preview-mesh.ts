/**
 * The server's decimated mesh (see `crates/indexer/src/preview_mesh.rs`), all little-endian:
 * `LMP1` or `LMP2`, vertex count (u32), index count (u32), positions (f32 × 3), normals (f32 × 3),
 * then for `LMP2` an RGBA colour per vertex (u8 × 4), then indices (u32).
 */
export type PreviewMeshData = {
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  /** Linear RGB per vertex, ready for a three.js colour attribute; null when the model has no colours. */
  colours: Float32Array | null;
  /** The colours in use as `#rrggbb`, most used first (at most `PALETTE_SIZE`). */
  palette: string[];
};

export const PALETTE_SIZE = 8;

/** sRGB byte -> linear float, for every byte value. */
const LINEAR = Float32Array.from({ length: 256 }, (_, i) => {
  const c = i / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
});

function magic(bytes: Uint8Array): string {
  return String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]);
}

export function parsePreviewMesh(bytes: Uint8Array): PreviewMeshData {
  const tag = bytes.length >= 12 ? magic(bytes) : "";
  if (tag !== "LMP1" && tag !== "LMP2") throw new Error("Unrecognised preview mesh");
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const vertexCount = view.getUint32(4, true);
  const indexCount = view.getUint32(8, true);
  const withColour = tag === "LMP2";

  const positionsAt = 12;
  const normalsAt = positionsAt + vertexCount * 12;
  const coloursAt = normalsAt + vertexCount * 12;
  const indicesAt = coloursAt + (withColour ? vertexCount * 4 : 0);
  if (indicesAt + indexCount * 4 > bytes.length) throw new Error("Truncated preview mesh");

  const at = (offset: number) => bytes.byteOffset + offset;
  const positions = new Float32Array(bytes.buffer, at(positionsAt), vertexCount * 3);
  const normals = new Float32Array(bytes.buffer, at(normalsAt), vertexCount * 3);
  const indices = new Uint32Array(bytes.buffer, at(indicesAt), indexCount);

  let colours: Float32Array | null = null;
  let palette: string[] = [];
  if (withColour) {
    colours = new Float32Array(vertexCount * 3);
    const used = new Map<number, number>();
    for (let v = 0; v < vertexCount; v++) {
      const [r, g, b] = [bytes[coloursAt + v * 4], bytes[coloursAt + v * 4 + 1], bytes[coloursAt + v * 4 + 2]];
      colours[v * 3] = LINEAR[r];
      colours[v * 3 + 1] = LINEAR[g];
      colours[v * 3 + 2] = LINEAR[b];
      const packed = (r << 16) | (g << 8) | b;
      used.set(packed, (used.get(packed) ?? 0) + 1);
    }
    palette = [...used]
      .sort((a, b) => b[1] - a[1])
      .slice(0, PALETTE_SIZE)
      .map(([packed]) => `#${packed.toString(16).padStart(6, "0")}`);
  }
  return { positions, normals, indices, colours, palette };
}
