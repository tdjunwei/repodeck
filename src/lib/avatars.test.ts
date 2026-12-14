import { describe, expect, it } from "vitest";
import { githubAvatar, initials, hue } from "./avatars";

describe("avatars", () => {
  it("takes initials from the name", () => {
    expect(initials("Jun Wei")).toBe("JW");
    expect(initials("root")).toBe("R");
    expect(initials("  ")).toBe("?");
    expect(initials("dev-zenova")).toBe("D");
  });

  it("gives each email a stable colour", () => {
    expect(hue("a@x")).toBe(hue("A@X "));
    expect(hue("a@x")).not.toBe(hue("b@x"));
    expect(hue("a@x")).toBeGreaterThanOrEqual(0);
    expect(hue("a@x")).toBeLessThan(360);
  });

  it("finds the GitHub picture for noreply emails", () => {
    expect(githubAvatar("27008347+tdjunwei@users.noreply.github.com")).toBe(
      "https://avatars.githubusercontent.com/u/27008347?s=80",
    );
    expect(githubAvatar("tdjunwei@users.noreply.github.com")).toBe("https://github.com/tdjunwei.png?size=80");
    expect(githubAvatar("me@example.com")).toBeNull();
  });
});
