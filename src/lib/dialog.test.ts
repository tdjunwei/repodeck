import { afterEach, describe, expect, it } from "vitest";
import { ask, asking, isWebviewKey } from "./dialog.svelte";
import { useLanguage } from "./i18n/index.svelte";
import { shortcut } from "./platform";

afterEach(() => useLanguage("en"));

describe("questions", () => {
  it("gives the answer and goes away", async () => {
    const yes = ask("Create it?");
    expect(asking.now).toMatchObject({ text: "Create it?", yes: "Yes", no: "No", careful: false });
    asking.now!.answer(true);
    expect([await yes, asking.now]).toEqual([true, null]);
  });

  it("is careful when something could be lost", () => {
    ask("Discard?", { kind: "warning", okLabel: "Discard" });
    expect(asking.now).toMatchObject({ yes: "Discard", no: "Cancel", careful: true });
    asking.now!.answer(false);
  });

  it("takes a question that is replaced for a no", async () => {
    const first = ask("One?");
    const second = ask("Two?");
    expect(await first).toBe(false);
    expect(asking.now?.text).toBe("Two?");
    asking.now!.answer(true);
    expect(await second).toBe(true);
  });

  it("asks in the app's language", () => {
    useLanguage("zh-Hans");
    ask("?");
    expect([asking.now?.yes, asking.now?.no]).toEqual(["是", "否"]);
    asking.now!.answer(false);
  });
});

it("keeps reload and find from the webview, and leaves typing and copying alone", () => {
  const key = (key: string, ctrlKey = false, metaKey = false) => isWebviewKey({ key, ctrlKey, metaKey });
  expect([key("F5"), key("r", true), key("R", true), key("r", false, true), key("f", true)]).toEqual([true, true, true, true, true]);
  expect([key("r"), key("Enter"), key(" "), key("c", true), key("c", false, true)]).toEqual([false, false, false, false, false]);
});

it("writes shortcuts the system's way", () => {
  expect([shortcut("R", false), shortcut("\\", true), shortcut(",", true)]).toEqual(["⌘R", "Ctrl+\\", "Ctrl+,"]);
});
