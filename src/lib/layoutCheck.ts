// A layout audit run on demand (REPODECK_LAYOUT_CHECK=1): lists text that
// spills out of its box without an ellipsis, and siblings that overlap.
import { invoke } from "@tauri-apps/api/core";

function name(el: Element): string {
  const parts: string[] = [];
  let e: Element | null = el;
  for (let i = 0; e && i < 4; i++, e = e.parentElement) {
    const cls = [...e.classList].filter((c) => !c.startsWith("svelte-")).slice(0, 2).join(".");
    parts.unshift(e.tagName.toLowerCase() + (cls ? "." + cls : ""));
  }
  return parts.join(" > ");
}

function visible(el: Element, r: DOMRect): boolean {
  if (r.width < 2 || r.height < 2) return false;
  const cs = getComputedStyle(el);
  return cs.visibility !== "hidden" && cs.display !== "none" && Number(cs.opacity) > 0.05;
}

export function checkLayout(): string[] {
  const out: string[] = [];
  // inside an icon, shapes overlap on purpose
  const all = [...document.querySelectorAll("body *")].filter((el) => !el.closest("svg"));
  for (const el of all) {
    const r = el.getBoundingClientRect();
    if (!visible(el, r)) continue;
    const cs = getComputedStyle(el);
    // text wider than its box, not clipped with an ellipsis, not a scroller
    const hasText = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim());
    if (
      hasText &&
      el.scrollWidth > el.clientWidth + 2 &&
      el.clientWidth > 0 &&
      cs.overflowX === "visible" &&
      cs.textOverflow !== "ellipsis"
    ) {
      out.push(`OVERFLOW ${name(el)} text ${el.scrollWidth}px in ${el.clientWidth}px: "${(el.textContent ?? "").trim().slice(0, 40)}"`);
    }
    // a box sticking out of a parent that clips nothing
    const p = el.parentElement;
    if (p && hasText) {
      const pr = p.getBoundingClientRect();
      const pcs = getComputedStyle(p);
      if (pcs.overflow === "visible" && cs.position !== "absolute" && cs.position !== "fixed" && (r.right > pr.right + 2 || r.left < pr.left - 2)) {
        out.push(`OUTSIDE ${name(el)} [${Math.round(r.left)}..${Math.round(r.right)}] parent [${Math.round(pr.left)}..${Math.round(pr.right)}]`);
      }
    }
  }
  // siblings in normal flow that overlap
  for (const parent of all) {
    const kids = [...parent.children].filter((k) => {
      const cs = getComputedStyle(k);
      return cs.position !== "absolute" && cs.position !== "fixed" && visible(k, k.getBoundingClientRect());
    });
    for (let i = 0; i < kids.length; i++) {
      for (let j = i + 1; j < kids.length; j++) {
        const a = kids[i].getBoundingClientRect();
        const b = kids[j].getBoundingClientRect();
        const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (w > 3 && h > 3) out.push(`OVERLAP ${name(kids[i])} with ${name(kids[j])} (${Math.round(w)}x${Math.round(h)})`);
      }
    }
  }
  // boxes asked for by selector (REPODECK_LAYOUT_DUMP), to see where things really are
  for (const el of dumpSelector ? [...document.querySelectorAll(dumpSelector)] : ([] as Element[])) {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    out.push(`BOX ${name(el)} x=${Math.round(r.left)} y=${Math.round(r.top)} ${Math.round(r.width)}x${Math.round(r.height)} display=${cs.display} width=${cs.width} flex=${cs.flex} class="${el.getAttribute("class")}"`);
  }
  const probe = dumpSelector ? document.querySelector(dumpSelector) : null;
  if (probe) {
    const walk = (rules: CSSRuleList, where: string) => {
      for (const r of rules) {
        if (r instanceof CSSStyleRule) {
          try {
            if (probe.matches(r.selectorText)) out.push(`RULE ${where} ${r.selectorText} { ${r.style.cssText} }`);
          } catch {}
        } else if ("cssRules" in r) walk((r as CSSGroupingRule).cssRules, where + " @" + (r as CSSRule).cssText.slice(0, 30));
      }
    };
    for (const sh of document.styleSheets) {
      try {
        walk(sh.cssRules, sh.href?.split("/").pop() ?? "inline");
      } catch {}
    }
  }
  return out;
}

export const dumpSelector: string = "";

export function reportLayout() {
  const found = checkLayout();
  const head = `[layout] ${new Date().toLocaleTimeString()} ${window.innerWidth}x${window.innerHeight} — ${found.length} issue(s)`;
  invoke("layout_report", { text: [head, ...found.slice(0, 80)].join("\n") }).catch(() => {});
}
