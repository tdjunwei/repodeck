// Jira helpers shared by the branch panel and the issue pane.

/** "PAY-42" from "feature/pay-42-refund" (same rule as the app's backend). */
export function keyInBranch(branch: string | null | undefined): string | null {
  if (!branch) return null;
  const last = branch.split("/").pop() ?? branch;
  const m = /(?:^|[^A-Za-z0-9])([A-Za-z][A-Za-z0-9_]*-\d+)(?![A-Za-z0-9])/.exec(last);
  return m ? m[1].toUpperCase() : null;
}

/** A branch name for an issue: "bugfix/PAY-42-refund-fails" or "feature/PAY-7-add-report". */
export function branchForIssue(i: { key: string; summary: string; issueType: string }): string {
  const prefix = /bug|defect|incident/i.test(i.issueType) ? "bugfix" : "feature";
  const head = `${prefix}/${i.key}`;
  const words = i.summary
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  let name = head;
  for (const w of words) {
    if ((name + "-" + w).length > 60) break;
    name += "-" + w;
  }
  return name;
}
