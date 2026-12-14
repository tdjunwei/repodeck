// Small helpers for the few places the UI differs between macOS and Windows.

export const isWindows = typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent);

/** Paths travel with forward slashes everywhere (git accepts them on Windows too). */
export function toSlash(p: string): string;
export function toSlash(p: string | null): string | null;
export function toSlash(p: string | null): string | null {
  return p === null ? null : isWindows ? p.replace(/\\/g, "/") : p;
}

export const fileManagerName = isWindows ? "Explorer" : "Finder";
