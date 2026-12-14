import { describe, expect, it } from "vitest";
import { cloneBlocked, profileForDest } from "./cloneRules";
import type { Profile } from "./api";

const prof = (id: string, folders: string[], isDefault = false): Profile => ({
  id,
  displayPath: id,
  label: id.replace("~/.gitconfig-", ""),
  userName: null,
  userEmail: null,
  accounts: [],
  folders,
  otherConditions: [],
  writable: true,
  isDefault,
});

const profiles = [
  prof("~/.gitconfig", [], true),
  prof("~/.gitconfig-jesus", ["/w/JesusProject"]),
  prof("~/.gitconfig-zenova", ["/w/Zenova"]),
];

describe("clone rules (mirror of the backend)", () => {
  it("finds the profile a folder belongs to", () => {
    expect(profileForDest(profiles, "/w/JesusProject/a")?.label).toBe("jesus");
    expect(profileForDest(profiles, "/w/elsewhere/a")?.isDefault).toBe(true);
  });

  it("an account clones only into its own profile's folders", () => {
    expect(cloneBlocked(profiles, "~/.gitconfig-jesus", "j", "/w/JesusProject/engine")).toBeNull();
    for (const dest of ["/w/Zenova/x", "/w/other/x", "/w/JesusProjectX/x"]) {
      expect(cloneBlocked(profiles, "~/.gitconfig-jesus", "j", dest)).toContain("/w/JesusProject");
    }
  });

  it("Default accounts clone outside every profile's folders", () => {
    expect(cloneBlocked(profiles, "~/.gitconfig", "me", "/w/other/x")).toBeNull();
    expect(cloneBlocked(profiles, "~/.gitconfig", "me", "/w/Zenova/x")).toContain("zenova");
    expect(cloneBlocked(profiles, "~/.gitconfig-gone", "me", "/w/other/x")).toContain("no longer exists");
  });
});
