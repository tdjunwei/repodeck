import { describe, expect, it } from "vitest";
import { branchesWidth, detailWidth, graphColumns } from "./columns";

const first = (width: number) => ({ width, set: false });
const own = (width: number) => ({ width, set: true });

describe("columns of the open repo", () => {
  it("leaves everything as it is when there is room", () => {
    expect(graphColumns(first(180), first(160), 1000)).toMatchObject({ refs: 180, graph: 160 });
    expect(detailWidth(380, false, 1200)).toBe(380);
  });

  it("makes room for the message in a narrow window", () => {
    for (const pane of [420, 480, 560, 640, 720, 780, 900]) {
      const c = graphColumns(first(180), first(160), pane);
      expect(c.min, String(pane)).toBeLessThanOrEqual(pane); // nothing to scroll sideways
      expect(pane - c.refs - c.graph - (pane > 720 ? 184 : 0), String(pane)).toBeGreaterThanOrEqual(239);
    }
  });

  it("scrolls sideways only when nothing more can give way", () => {
    expect(graphColumns(first(180), first(160), 338).min).toBeLessThanOrEqual(338);
    expect(graphColumns(first(180), first(160), 260)).toEqual({ refs: 118, graph: 60, min: 338 });
  });

  it("keeps a width the user set", () => {
    expect(graphColumns(own(300), first(160), 500)).toMatchObject({ refs: 300, graph: 60 });
    expect(graphColumns(own(300), own(200), 400)).toEqual({ refs: 300, graph: 200, min: 660 });
    expect(detailWidth(500, true, 600)).toBe(500);
  });

  it("gives the graph room before the details", () => {
    expect(detailWidth(380, false, 750)).toBe(300);
    expect(detailWidth(380, false, 860)).toBe(340);
    expect(detailWidth(380, false, 0)).toBe(380); // not measured yet
  });

  it("takes from the branch panel last", () => {
    expect(branchesWidth(256, false, 1000)).toBe(256);
    expect(branchesWidth(256, false, 826)).toBe(176);
    expect(branchesWidth(256, false, 870)).toBe(220);
    expect(branchesWidth(256, true, 800)).toBe(256);
    expect(branchesWidth(256, false, 0)).toBe(256);
  });

  it("never makes a small graph wider", () => {
    expect(graphColumns(first(180), first(48), 400).graph).toBe(48);
  });
});
