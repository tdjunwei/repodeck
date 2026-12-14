import { describe, expect, it } from "vitest";
import { branchForIssue, keyInBranch } from "./jira";

describe("jira helpers", () => {
  it("finds the issue key in a branch name", () => {
    expect(keyInBranch("feature/PAY-42-refund-jcb")).toBe("PAY-42");
    expect(keyInBranch("bugfix/pay-42")).toBe("PAY-42");
    expect(keyInBranch("release/1.2-3")).toBeNull();
    expect(keyInBranch(null)).toBeNull();
  });

  it("suggests a branch: type prefix, key, short summary", () => {
    expect(branchForIssue({ key: "PAY-42", summary: "Refund fails for JCB cards!", issueType: "Bug" })).toBe("bugfix/PAY-42-refund-fails-for-jcb-cards");
    expect(branchForIssue({ key: "PAY-7", summary: "Add Alipay+ settlement report", issueType: "Story" })).toBe("feature/PAY-7-add-alipay-settlement-report");
    const long = branchForIssue({ key: "A-1", summary: "one two three four five six seven eight nine ten eleven twelve", issueType: "Task" });
    expect(long.length).toBeLessThanOrEqual(60);
    expect(long.endsWith("-")).toBe(false);
    expect(branchForIssue({ key: "A-2", summary: "日本語だけ", issueType: "Task" })).toBe("feature/A-2");
  });
});
