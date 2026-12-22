import { describe, expect, it } from "vitest";

import { imageBasename } from "./markdown-images";

describe("imageBasename", () => {
  it("takes the last path segment, lower-cased", () => {
    expect(imageBasename("https://cdn.example.com/a/b/Benchy.JPG")).toBe("benchy.jpg");
  });

  it("drops the query and the hash", () => {
    expect(imageBasename("https://x.test/img/pic.png?w=200#top")).toBe("pic.png");
    expect(imageBasename("pic.png#frag?x")).toBe("pic.png");
  });

  it("decodes percent escapes", () => {
    expect(imageBasename("/media/My%20Boat%20%C3%A9.png")).toBe("my boat é.png");
  });

  it("keeps a malformed escape instead of throwing", () => {
    expect(imageBasename("/media/100%.png")).toBe("100%.png");
  });

  it("ignores a trailing slash and handles an empty path", () => {
    expect(imageBasename("https://x.test/a/b/")).toBe("b");
    expect(imageBasename("")).toBe("");
  });
});
