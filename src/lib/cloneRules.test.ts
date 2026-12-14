import { describe, expect, it } from "vitest";
import { cloneBlocked, ownerProfile } from "./cloneRules";
import type { Profile } from "./api";

const prof = (id: string, folders: string[], accounts: [string, string][], isDefault = false): Profile => ({
  id,
  displayPath: id,
  label: id.replace("~/.gitconfig-", ""),
  userName: null,
  userEmail: null,
  accounts: accounts.map(([host, username]) => ({ host, username })),
  folders,
  otherConditions: [],
  writable: true,
  isDefault,
});

const profiles = [
  prof("~/.gitconfig", [], [], true),
  prof("~/.gitconfig-jesus", ["/w/JesusProject"], [["github.com", "jesuswork95"]]),
  prof("~/.gitconfig-zenova", ["/w/Zenova"], [["github.com", "dev-zenova"]]),
  prof("~/.gitconfig-revenue", ["/w/RevenueProject"], []),
];

describe("clone rules (mirror of the backend)", () => {
  it("finds the profile an account belongs to", () => {
    expect(ownerProfile(profiles, "github.com", "jesuswork95")?.label).toBe("jesus");
    expect(ownerProfile(profiles, "github.com", "tdjunwei")).toBeUndefined();
  });

  it("an account clones only into its own profile's folders", () => {
    expect(cloneBlocked(profiles, "github.com", "jesuswork95", "/w/JesusProject/engine")).toBeNull();
    for (const dest of ["/w/Zenova/x", "/w/RevenueProject/x", "/w/other/x", "/w/JesusProjectX/x"]) {
      expect(cloneBlocked(profiles, "github.com", "jesuswork95", dest)).toContain("/w/JesusProject");
    }
  });

  it("a folder pinned to another account refuses others", () => {
    expect(cloneBlocked(profiles, "github.com", "tdjunwei", "/w/Zenova/x")).toContain("dev-zenova");
    expect(cloneBlocked(profiles, "github.com", "tdjunwei", "/w/RevenueProject/x")).toBeNull();
    expect(cloneBlocked(profiles, "gitlab.com", "someone", "/w/Zenova/x")).toBeNull();
  });
});
