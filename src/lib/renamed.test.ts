import { expect, test } from "vitest";
import { renamedFrom } from "./renamed";

test("a rename says what the file was called", () => {
  const diff = "diff --git a/旧 name.txt b/new.txt\nsimilarity index 100%\nrename from 旧 name.txt\nrename to new.txt\n";
  expect(renamedFrom(diff)).toBe("旧 name.txt");
});

test("a change of mode or a binary file is no rename", () => {
  expect(renamedFrom("diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n")).toBeNull();
  expect(renamedFrom("diff --git a/a.bin b/a.bin\nBinary files a/a.bin and b/a.bin differ\n")).toBeNull();
});
