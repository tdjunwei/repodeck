import { describe, expect, it } from "vitest";
import service from "../../src-tauri/src/accounts/service.rs?raw";
import panel from "./AccountsPanel.svelte?raw";
import api from "./api.ts?raw";

// The page waits for a browser sign-in by comparing the backend's status names.
// A name written differently never matches, and the page waits on after the sign-in.
describe("browser sign-in", () => {
  const body = /rename_all = "camelCase", tag = "status"\)\]\s*pub enum PollView \{([\s\S]*?)\n\}/.exec(service.replace(/\r\n/g, "\n"))?.[1] ?? "";
  const sent = [...body.matchAll(/^    ([A-Z]\w*)/gm)].map((m) => m[1][0].toLowerCase() + m[1].slice(1)).sort();

  it("knows the statuses the backend sends", () => {
    const type = /export type PollResult =([\s\S]*?);\r?\n\r?\n/.exec(api)?.[1] ?? "";
    expect(sent).toContain("done");
    expect([...type.matchAll(/status: "(\w+)"/g)].map((m) => m[1]).sort()).toEqual(sent);
  });

  it("acts on every status but waiting", () => {
    const handled = [...panel.matchAll(/r\.status === "(\w+)"/g)].map((m) => m[1]).sort();
    expect(handled).toEqual(sent.filter((s) => s !== "pending"));
  });
});
