import { describe, expect, it } from "vitest";

import { currentToken, filtersByMembership, hasFreeWords, hasToken, quote, replaceToken, searchType, stripType, toggleToken } from "./search-syntax";

describe("currentToken", () => {
  it("reads a plain word", () => {
    expect(currentToken("benchy")).toEqual({ key: null, value: "benchy", negated: false, start: 0 });
  });

  it("reads #tag as a tag filter and lower-cases the value", () => {
    expect(currentToken("boat #PLA")).toMatchObject({ key: "tag", value: "pla", start: 5 });
  });

  it("resolves filter aliases", () => {
    expect(currentToken("collection:desk")).toMatchObject({ key: "in", value: "desk" });
    expect(currentToken("ext:3mf")).toMatchObject({ key: "format", value: "3mf" });
    expect(currentToken("no:image")).toMatchObject({ key: "has", value: "image" });
  });

  it("treats an unknown prefix as a plain word", () => {
    expect(currentToken("nope:thing")).toMatchObject({ key: null, value: "nope:thing" });
  });

  it("keeps a quoted value together across spaces", () => {
    expect(currentToken('in:"my desk')).toMatchObject({ key: "in", value: "my desk", start: 0 });
  });

  it("reads a leading minus as negation, but a lone minus as a word", () => {
    expect(currentToken("-#gift")).toMatchObject({ key: "tag", value: "gift", negated: true });
    expect(currentToken("-")).toMatchObject({ key: null, negated: false });
  });

  it("looks at the last token only", () => {
    expect(currentToken("in:desk ")).toMatchObject({ key: null, value: "", start: 8 });
  });
});

describe("replaceToken", () => {
  it("swaps the token being typed and keeps the negation", () => {
    const input = "boat -#gi";
    expect(replaceToken(input, currentToken(input), "#gift")).toBe("boat -#gift ");
  });
});

describe("quote", () => {
  it("quotes names with spaces only", () => {
    expect(quote("desk")).toBe("desk");
    expect(quote("my desk")).toBe('"my desk"');
  });
});

describe("hasFreeWords", () => {
  it("is false for filters alone", () => {
    expect(hasFreeWords("#pla in:desk is:fav -format:stl")).toBe(false);
    expect(hasFreeWords("")).toBe(false);
  });

  it("is true once a plain word is present, including a quoted phrase", () => {
    expect(hasFreeWords("#pla benchy")).toBe(true);
    expect(hasFreeWords('"3d boat" is:fav')).toBe(true);
  });
});

describe("filtersByMembership", () => {
  it("is true for in: and is: filters, negated or not", () => {
    expect(filtersByMembership("in:desk")).toBe(true);
    expect(filtersByMembership("-is:fav boat")).toBe(true);
    expect(filtersByMembership('col:"my desk"')).toBe(true);
  });

  it("is false for words, tags and other filters", () => {
    expect(filtersByMembership("in boat #pla format:stl")).toBe(false);
  });
});

describe("hasToken / toggleToken", () => {
  it("matches whole tokens, ignoring case and quotes", () => {
    expect(hasToken("boat IS:FAV", "is:fav")).toBe(true);
    expect(hasToken('in:"my desk"', "in:my desk")).toBe(true);
    expect(hasToken("is:favourite", "is:fav")).toBe(false);
    expect(hasToken("boat", "")).toBe(false);
  });

  it("does not count a negated token as present", () => {
    expect(hasToken("-is:fav", "is:fav")).toBe(false);
  });

  it("adds a missing token and removes a present one, keeping spacing tidy", () => {
    expect(toggleToken("boat", "is:fav")).toBe("boat is:fav");
    expect(toggleToken("boat   is:fav  #pla", "is:fav")).toBe("boat #pla");
    expect(toggleToken("", "is:fav")).toBe("is:fav");
  });

  it("adds the positive token next to a negated one instead of removing it", () => {
    expect(toggleToken("-is:fav", "is:fav")).toBe("-is:fav is:fav");
  });
});

describe("searchType / stripType", () => {
  it("defaults to projects", () => {
    expect(searchType("boat")).toBe("project");
  });

  it("uses the last type: token and accepts plurals", () => {
    expect(searchType("type:tag")).toBe("tag");
    expect(searchType("type:collections")).toBe("collection");
    expect(searchType("type:tag type:project")).toBe("project");
  });

  it("ignores an unknown type value", () => {
    expect(searchType("type:tag type:nonsense")).toBe("tag");
  });

  it("removes only the type: tokens", () => {
    expect(stripType("type:tag  pla  -type:x #foo")).toBe("pla #foo");
  });
});
