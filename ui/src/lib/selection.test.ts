import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { useSelection } from "./selection";

const IDS = ["a", "b", "c", "d", "e"];

function setup(ids = IDS) {
  return renderHook(({ ids }) => useSelection(ids), { initialProps: { ids } });
}

describe("useSelection", () => {
  it("clicking toggles a card on and off", () => {
    const { result } = setup();
    act(() => result.current.toggle("b", false));
    expect(result.current.ids).toEqual(["b"]);
    expect(result.current.isSelected("b")).toBe(true);
    act(() => result.current.toggle("b", false));
    expect(result.current.ids).toEqual([]);
  });

  it("shift-click selects the range from the last clicked card, in either direction", () => {
    const { result } = setup();
    act(() => result.current.toggle("b", false));
    act(() => result.current.toggle("d", true));
    expect(result.current.ids).toEqual(["b", "c", "d"]);

    act(() => result.current.clear());
    act(() => result.current.toggle("d", false));
    act(() => result.current.toggle("a", true));
    expect(result.current.ids).toEqual(["a", "b", "c", "d"]);
  });

  it("shift-click without an anchor just selects that card", () => {
    const { result } = setup();
    act(() => result.current.toggle("c", true));
    expect(result.current.ids).toEqual(["c"]);
  });

  it("the ids come back in list order, not click order", () => {
    const { result } = setup();
    act(() => result.current.toggle("d", false));
    act(() => result.current.toggle("a", false));
    expect(result.current.ids).toEqual(["a", "d"]);
  });

  it("cards that left the list drop out of the selection", () => {
    const { result, rerender } = setup();
    act(() => result.current.toggle("b", false));
    act(() => result.current.toggle("c", false));
    rerender({ ids: ["a", "c", "d"] });
    expect(result.current.ids).toEqual(["c"]);
  });

  it("selectAll takes what is loaded; selectIds keeps ids that are not loaded yet", () => {
    const { result } = setup(["a", "b"]);
    act(() => result.current.selectAll());
    expect(result.current.ids).toEqual(["a", "b"]);

    act(() => result.current.selectIds(["a", "b", "z1", "z2"]));
    expect(result.current.ids).toEqual(["a", "b", "z1", "z2"]);

    // Picking something by hand afterwards goes back to "what is on screen" only if cleared.
    act(() => result.current.clear());
    expect(result.current.ids).toEqual([]);
  });

  it("exit leaves selection mode and forgets everything", () => {
    const { result } = setup();
    act(() => result.current.start());
    act(() => result.current.toggle("a", false));
    expect(result.current.active).toBe(true);
    act(() => result.current.exit());
    expect(result.current).toMatchObject({ active: false, ids: [] });
    // the anchor was reset too
    act(() => result.current.toggle("d", true));
    expect(result.current.ids).toEqual(["d"]);
  });
});
