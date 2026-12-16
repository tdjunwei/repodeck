/** The options whose label has every typed word; the closest to the start of a name or of a part after "/" first. */
export function pickFilter(options: string[], text: string, label: (option: string) => string = (o) => o): string[] {
  const q = text.trim().toLowerCase();
  if (!q) return options;
  const words = q.split(/\s+/);
  const rank = (s: string) => (s === q ? 0 : s.startsWith(q) ? 1 : s.includes("/" + q) ? 2 : 3);
  return options
    .map((option) => ({ option, name: label(option).toLowerCase() }))
    .filter(({ name }) => words.every((w) => name.includes(w)))
    .sort((a, b) => rank(a.name) - rank(b.name)) // keeps the given order within a rank
    .map(({ option }) => option);
}
