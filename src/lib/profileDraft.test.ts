import { describe, expect, it } from "vitest";
import type { Profile } from "./api";
import { draftOf, keepTyping } from "./profileDraft";

const profile = (over: Partial<Profile> = {}): Profile => ({
  id: "/h/.gitconfig-work", displayPath: "~/.gitconfig-work", label: "work", userName: "Alex", userEmail: "alex@old.example",
  accounts: [], folders: ["/code/work"], otherConditions: [], writable: true, isDefault: false, ...over,
});

describe("a profile saved while its form is open", () => {
  it("shows what was saved when nothing was typed meanwhile", () => {
    const sent = { ...draftOf(profile()), userEmail: " alex@new.example " };
    const saved = profile({ userEmail: "alex@new.example" });
    expect(keepTyping(sent, sent, saved)).toEqual(draftOf(saved));
  });

  it("keeps what was typed meanwhile, field by field", () => {
    const sent = { ...draftOf(profile()), userEmail: "alex@new.example" };
    const now = { ...sent, userName: "Alex R", folders: ["/code/work", "/code/more"] };
    const saved = profile({ userEmail: "alex@new.example" });
    expect(keepTyping(now, sent, saved)).toEqual({ ...draftOf(saved), userName: "Alex R", folders: ["/code/work", "/code/more"] });
  });

  it("takes the saved values when the form was left and opened again with the old ones", () => {
    const old = draftOf(profile());
    const saved = profile({ userEmail: "alex@new.example" });
    expect(keepTyping({ ...old, userName: "Alex R" }, old, saved)).toEqual({ ...draftOf(saved), userName: "Alex R" });
  });

  it("turns a new profile's form into that profile's, so a second save doesn't create it again", () => {
    const sent = { id: null, label: "My Client", userName: "", userEmail: "a@b.example", accounts: [], folders: ["/code/c"] };
    const saved = profile({ id: "/h/.gitconfig-my-client", label: "my-client", userName: null, userEmail: "a@b.example", folders: ["/code/c"] });
    expect(keepTyping({ ...sent, userName: "Alex" }, sent, saved)).toMatchObject({ id: saved.id, label: "my-client", userName: "Alex" });
  });
});
