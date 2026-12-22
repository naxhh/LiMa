import * as React from "react";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { mockApi } from "@/test/api";
import { renderApp } from "@/test/render";
import { TagChipInput } from "./tag-chip-input";

const tag = (id: string, name: string, color = "#336699") => ({ id, name, color, created_at: "", updated_at: "", project_count: 3 });

function Harness({ initial = [], onChange }: { initial?: string[]; onChange?: (v: string[]) => void }) {
  const [value, setValue] = React.useState(initial);
  return (
    <TagChipInput
      value={value}
      onChange={(next) => {
        setValue(next);
        onChange?.(next);
      }}
    />
  );
}

async function setup(initial: string[] = []) {
  mockApi({ "GET /api/tags": { items: [tag("1", "Benchy"), tag("2", "Desk organiser"), tag("3", "PLA"), tag("4", "Display")], next_cursor: null } });
  const onChange = vi.fn();
  const view = renderApp(<Harness initial={initial} onChange={onChange} />);
  const input = screen.getByRole("combobox");
  const ev = userEvent.setup();
  // Wait for the tag list so suggestions are real.
  await waitFor(() => expect(view.qc.getQueryData(["tags"])).toBeTruthy());
  return { ev, input, onChange };
}

const options = () => screen.queryAllByRole("option").map((o) => o.textContent);

describe("TagChipInput", () => {
  it("suggests matching tags, names that start with the text first", async () => {
    const { ev, input } = await setup();
    await ev.type(input, "d");
    expect(options()).toEqual(["Desk organiser3", "Display3", "Create “d”new"]);
  });

  it("does not suggest a tag that is already added", async () => {
    const { ev, input } = await setup(["pla"]);
    await ev.type(input, "pl");
    expect(options().join()).not.toContain("PLA3");
  });

  it("clicking a suggestion adds it with the existing tag's name", async () => {
    const { ev, input, onChange } = await setup();
    await ev.type(input, "ben");
    await ev.click(screen.getByRole("option", { name: /Benchy/ }));
    expect(onChange).toHaveBeenLastCalledWith(["Benchy"]);
    expect(input).toHaveValue("");
  });

  it("arrow keys move through the suggestions and Enter accepts the highlighted one", async () => {
    const { ev, input, onChange } = await setup();
    await ev.type(input, "d");
    await ev.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    expect(onChange).toHaveBeenLastCalledWith(["Display"]);
  });

  it("Tab accepts the first suggestion", async () => {
    const { ev, input, onChange } = await setup();
    await ev.type(input, "des{Tab}");
    expect(onChange).toHaveBeenLastCalledWith(["Desk organiser"]);
  });

  it("Enter on free text matching an existing tag reuses its spelling instead of making a second tag", async () => {
    const { ev, input, onChange } = await setup();
    await ev.type(input, "benchy{Enter}");
    expect(onChange).toHaveBeenLastCalledWith(["Benchy"]);
  });

  it("offers to create a name that does not exist and creates it on Enter", async () => {
    const { ev, input, onChange } = await setup();
    await ev.type(input, "Gift");
    expect(screen.getByRole("option", { name: /Create “Gift”/ })).toBeInTheDocument();
    await ev.keyboard("{Enter}");
    expect(onChange).toHaveBeenLastCalledWith(["Gift"]);
  });

  it("does not offer to create a name that exists", async () => {
    const { ev, input } = await setup();
    await ev.type(input, "pla");
    expect(screen.queryByRole("option", { name: /Create/ })).not.toBeInTheDocument();
  });

  it("a comma turns the text into a chip, and a duplicate (any case) is ignored", async () => {
    const { ev, input, onChange } = await setup(["Gift"]);
    await ev.type(input, "gift,");
    expect(onChange).not.toHaveBeenCalled();
    await ev.type(input, "toy,");
    expect(onChange).toHaveBeenLastCalledWith(["Gift", "toy"]);
  });

  it("pasting a list splits it into chips", async () => {
    const { ev, input, onChange } = await setup();
    await ev.click(input);
    await ev.paste("benchy, new one | PLA\nextra");
    expect(onChange).toHaveBeenLastCalledWith(["Benchy", "new one", "PLA", "extra"]);
  });

  it("Backspace in an empty field removes the last chip; the x button removes a chosen one", async () => {
    const { ev, input, onChange } = await setup(["a", "b", "c"]);
    await ev.click(input);
    await ev.keyboard("{Backspace}");
    expect(onChange).toHaveBeenLastCalledWith(["a", "b"]);
    await ev.click(screen.getByRole("button", { name: "Remove a" }));
    expect(onChange).toHaveBeenLastCalledWith(["b"]);
  });

  it("Escape closes the suggestions", async () => {
    const { ev, input } = await setup();
    await ev.type(input, "d");
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    await ev.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("refuses a name longer than the server accepts", async () => {
    const { ev, input, onChange } = await setup();
    await ev.click(input);
    await ev.paste(`${"x".repeat(65)}, ok`);
    expect(onChange).toHaveBeenLastCalledWith(["ok"]);
  });
});
