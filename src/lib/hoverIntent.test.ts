import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HoverIntent } from "./hoverIntent";

describe("hover card", () => {
  let card: string | null;
  let h: HoverIntent;
  const enter = (key: string) =>
    h.enter(key, () => {
      card = key;
      return true;
    });
  const wait = (ms: number) => vi.advanceTimersByTime(ms);

  beforeEach(() => {
    vi.useFakeTimers();
    card = null;
    h = new HoverIntent(() => (card = null));
  });
  afterEach(() => vi.useRealTimers());

  it("opens after resting on a row", () => {
    enter("a");
    wait(400);
    expect(card).toBe(null);
    wait(100);
    expect(card).toBe("a");
  });

  it("follows the pointer to the next row", () => {
    enter("a");
    wait(500);
    h.leave();
    enter("b");
    wait(500);
    expect(card).toBe("b");
    wait(2000);
    expect(card).toBe("b");
  });

  it("opens on the row where a sweep over several ends", () => {
    for (const r of ["a", "b", "c", "d"]) {
      enter(r);
      wait(80);
      h.leave();
    }
    enter("e");
    wait(500);
    expect(card).toBe("e");
  });

  it("stays while the pointer is on the card, also by way of another row", () => {
    enter("a");
    wait(500);
    h.leave();
    enter("b");
    wait(150);
    h.leave();
    wait(50);
    h.keep();
    wait(5000);
    expect(card).toBe("a");
    h.leave();
    enter("a");
    wait(5000);
    expect(card).toBe("a");
    h.leave();
    wait(350);
    expect(card).toBe(null);
  });

  it("opens again for the same row after it closed", () => {
    enter("a");
    wait(500);
    h.leave();
    wait(400);
    enter("a");
    wait(500);
    expect(card).toBe("a");
  });

  it("closes at once and opens nothing after a click or scroll", () => {
    enter("a");
    wait(500);
    h.leave();
    enter("b");
    h.end();
    expect(card).toBe(null);
    wait(1000);
    expect(card).toBe(null);
  });

  it("leaves the old card alone when the new one can't be shown", () => {
    enter("a");
    wait(500);
    h.leave();
    h.enter("b", () => false);
    wait(250);
    expect(card).toBe("a");
    wait(1000);
    expect(card).toBe(null);
  });
});
