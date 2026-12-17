import { afterEach, describe, expect, it } from "vitest";
import { translator } from "./backend";
import { en } from "./en";
import { format, placeholders, richParts } from "./format";
import { backendText, dictionaries, t, useLanguage, type Key } from "./index.svelte";
import { LOCALES, matchLocale, resolveLocale } from "./locale";
import { dropOnBranch } from "../dropActions";
import { errorText } from "../api";
import { pullNeedsChoice, pushNeedsChoice } from "../sync";

const keys = Object.keys(en) as Key[];
const others = LOCALES.filter((l) => l !== "en");

afterEach(() => useLanguage("en"));

describe("which language to show", () => {
  it("tells Simplified from Traditional Chinese by script, then by region", () => {
    for (const tag of ["zh", "zh-CN", "zh-SG", "zh-Hans", "zh-Hans-CN", "zh-Hans-HK", "zh_CN.UTF-8"]) expect(matchLocale(tag), tag).toBe("zh-Hans");
    for (const tag of ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "zh-Hant-TW", "zh-hant-cn", "zh_TW"]) expect(matchLocale(tag), tag).toBe("zh-Hant");
  });

  it("knows the other languages with or without a region, and no more", () => {
    expect(["en-GB", "ja-JP", "ja", "ko-KR", "fr-FR", "", "jam"].map(matchLocale)).toEqual(["en", "ja", "ja", "ko", null, null, null]);
  });

  it("follows the choice in Settings, else the system, else English", () => {
    expect(resolveLocale("ja", ["ko-KR"])).toBe("ja");
    expect(resolveLocale("system", ["ko-KR", "en-US"])).toBe("ko");
    expect(resolveLocale(undefined, ["zh-Hant-HK"])).toBe("zh-Hant");
    expect(resolveLocale("system", ["fr-FR", "ja-JP"])).toBe("ja");
    expect(resolveLocale("system", ["fr-FR"])).toBe("en");
    expect(resolveLocale("klingon", [])).toBe("en");
  });
});

describe("dictionaries", () => {
  const tags = (s: string) => (s.match(/<\/?(?:b|code|em)>/g) ?? []).sort();

  it.each(others)("%s has exactly the English keys, values and tags", (l) => {
    const d = dictionaries[l];
    expect(Object.keys(d).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      expect(d[k].trim(), k).not.toBe("");
      expect(placeholders(d[k]), k).toEqual(placeholders(en[k]));
      expect(tags(d[k]), k).toEqual(tags(en[k]));
    }
  });

  it.each(others)("%s leaves no sentence in English", (l) => {
    // three English words in a row that are the same as in English
    const same = keys.filter((k) => dictionaries[l][k] === en[k] && /[a-z]+ [a-z]+ [a-z]+/i.test(en[k]));
    expect(same).toEqual([]);
  });
});

describe("filling in messages", () => {
  it("puts values in, and picks the English plural", () => {
    expect(format("{n} {n|file|files} on {branch}", { n: 1, branch: "main" })).toBe("1 file on main");
    expect(format("{n} {n|file|files} on {branch}", { n: 0, branch: "$&" })).toBe("0 files on $&");
    expect(format("{a}", { a: "{b}", b: "x" })).toBe("{b}");
  });

  it("spaces Latin words in Chinese and Japanese, and not their own", () => {
    expect(format("创建 {noun} 吗", { noun: "Pull Request" })).toBe("创建 Pull Request 吗");
    expect(format("创建 {noun} 吗", { noun: "合并请求" })).toBe("创建合并请求吗");
    expect(format("{noun} を作成", { noun: "プルリクエスト" })).toBe("プルリクエストを作成");
  });

  it("picks the Korean particle when the word before is Korean", () => {
    expect(format("{x}이(가) 없음", { x: "풀 리퀘스트" })).toBe("풀 리퀘스트가 없음");
    expect(format("{x}을(를) 열기", { x: "파일" })).toBe("파일을 열기");
    expect(format("{x}(으)로, {x}와(과)", { x: "파일" })).toBe("파일로, 파일과");
    expect(format("{x}을(를) 열기", { x: "main" })).toBe("main을(를) 열기");
  });

  it("reads tags from the message, never from a value", () => {
    expect(richParts("Use <b>{a}</b> <em>(run <code>x</code>)</em>", { a: "<code>y</code>" })).toEqual([
      "Use ",
      { tag: "b", parts: ["<code>y</code>"] },
      " ",
      { tag: "em", parts: ["(run ", { tag: "code", parts: ["x"] }, ")"] },
    ]);
  });

  it("says plainly why a drag action failed, in the app's language", () => {
    const git = "git switch --quiet --no-guess main failed: error: Your local changes ... Aborting";
    useLanguage("zh-Hans");
    expect(backendText(`Commit or stash your changes first: checking out main would overwrite them.\n${git}`)).toBe(
      "请先提交或储藏你的改动：检出 main 会覆盖它们。\ngit switch --quiet --no-guess main 失败：error: Your local changes ... Aborting",
    );
    expect(backendText("feature/a can't be fast-forwarded to main: both have commits the other lacks. Merge or rebase instead.\nx")).toBe(
      "feature/a 无法快进到 main：两边都有对方没有的提交。请改用合并或变基。\nx",
    );
    useLanguage("en");
  });

  it("changes language at once", () => {
    const label = () => dropOnBranch({ name: "dev", remote: false, sha: "a", upstream: null }, { name: "main", remote: false, sha: "b", upstream: null }, { head: "dev" })[1].label;
    expect(label()).toBe("Merge dev into main");
    useLanguage("zh-Hans");
    expect(label()).toBe("将 dev 合并到 main");
    useLanguage("ja");
    expect(label()).toBe("dev を main にマージ");
    expect(t("common.cancel")).toBe("キャンセル");
  });
});

describe("the backend's messages", () => {
  // every text in the Rust sources, its {…} emptied, tests left out
  const sources = import.meta.glob<string>("../../../src-tauri/src/**/*.rs", { query: "?raw", import: "default", eager: true });
  const token = /\/\/[^\n]*|'(?:\\.[^']*|[^\\'])'|"((?:[^"\\]|\\.)*)"/gs;
  const blank = (s: string) => s.replace(/\{[\w:?]*\}/g, "{}");
  const unescape = (s: string) =>
    s
      .replace(/\\\n\s*/g, "")
      .replace(/\\(["\\n])/g, (_, c) => (c === "n" ? "\n" : c))
      .replace(/\{\{|\}\}/g, (m) => m[0]);
  const rust = Object.entries(sources)
    .filter(([f]) => !f.endsWith("hostile_tests.rs"))
    // git checks the sources out with \r\n on Windows
    .map(([, s]) => s.replace(/\r\n/g, "\n").split("#[cfg(test)]\nmod tests")[0]);
  const literals = new Set(rust.flatMap((s) => [...s.matchAll(token)].flatMap((m) => (m[1] === undefined ? [] : [blank(unescape(m[1])).trim()]))));
  const backend = keys.filter((k) => k.startsWith("backend."));

  it("English texts are word for word what the backend writes", () => {
    // put together from pieces there
    const composed: Partial<Record<Key, true>> = { "backend.unexpectedFrom": true, "backend.answeredFor": true, "backend.cloneElsewhere": true, "backend.cloneNotHere": true };
    const missing = backend.filter((k) => !composed[k] && !literals.has(blank(en[k]).trim()));
    // the same slot may join two values, "{}/{}" there
    expect(missing.filter((k) => ![...literals].some((l) => l.replace(/\{\}\/\{\}/g, "{}") === blank(en[k])))).toEqual([]);
  });

  it("no message of the backend is left out", () => {
    const known = backend.map((k) => blank(en[k]));
    const isKnown = translator(Object.fromEntries(backend.map((k) => [k, en[k]])), () => "known");
    // faults in the app itself, and bare values
    const composed = '{} belongs to profile "{}", but {}.{}';
    const internal = /^(\{\}(: \{\})?|unknown (operation|action|way to pull) '\{\}'|\{\}: missing argument \{\}|background task failed: \{\}|Keychain: \{\})$/;
    const left = rust.flatMap((s) =>
      [...s.matchAll(/(?:GitError::Failed|Error::other|\bfail|\bblocked|Denied)\(\s*(?:format!\(\s*)?"((?:[^"\\]|\\.)*)"/gs)]
        .map((m) => blank(unescape(m[1])))
        .filter((x) => !internal.test(x) && x !== composed && !known.includes(x) && !isKnown(x.replace(/\{\}/g, "x")).includes("known")),
    );
    expect(left).toEqual([]);
  });

  it("are shown in the app's language, with their values", () => {
    useLanguage("zh-Hans");
    expect(backendText("Paste the token first.")).toBe("请先粘贴令牌。");
    expect(backendText("/w/a already exists.")).toBe("/w/a 已存在。");
    expect(backendText("Listing repositories: server answered 500")).toBe("列出仓库：服务器返回 500");
    expect(backendText("Reading the pull request: Not Found")).toBe("读取 Pull Request: Not Found");
    expect(backendText('jun belongs to profile "work", but git gives this folder no identity. Clone it into /w.')).toBe(
      "jun 属于身份“work”，但 git 没有为这个文件夹指定身份。请克隆到 /w。",
    );
  });

  it("leave git's own words alone", () => {
    useLanguage("ja");
    const git = "error: Your local changes would be overwritten by merge:\n\ta.txt\nAborting";
    expect(backendText(git)).toBe(git);
    expect(errorText(`git merge failed: ${git}`)).toBe(`git merge が失敗しました: ${git}`);
    expect(backendText("fatal: '/w/a' already exists\nsomething already exists.")).toBe("fatal: '/w/a' already exists\nsomething already exists.");
  });

  it("git's refusals are still recognised in every language, from the untranslated error", () => {
    const push = "git push failed: ! [rejected]        main -> main (non-fast-forward)";
    const pull = "git pull failed: fatal: Need to specify how to reconcile divergent branches.";
    for (const l of LOCALES) {
      useLanguage(l);
      expect(pushNeedsChoice(push) && pullNeedsChoice(pull)).toBe(true);
      expect(pushNeedsChoice(errorText(push)) && pullNeedsChoice(errorText(pull))).toBe(true);
      expect(errorText("REPODECK_UNTRUSTED:act")).toBe(t("errors.untrusted"));
    }
  });
});

describe("the page", () => {
  it("has no English written into it", () => {
    const pages = import.meta.glob<string>(["../*.svelte", "../../routes/*.svelte"], { query: "?raw", import: "default", eager: true });
    // names, commands and examples that stay as they are
    const fine = /^(RepoDeck|VS Code|URL|\/\/ WIP|user\.name|user\.email|sudo chown.*|AI|A)$/;
    const found: string[] = [];
    for (const [file, source] of Object.entries(pages)) {
      const markup = source.slice(source.lastIndexOf("</script>") + 9).split("\n<style>")[0].replace(/<!--.*?-->/gs, "");
      // drop {…} with everything in it, then tags
      let depth = 0;
      let flat = "";
      for (const c of markup) {
        if (c === "{") depth++;
        else if (c === "}") depth--;
        else if (!depth) flat += c;
      }
      for (const m of flat.matchAll(/\s(?:title|aria-label|label)="([^"]*[A-Za-z]{2}[^"]*)"/g)) found.push(`${file}: ${m[1]}`);
      for (const m of flat.replace(/&\w+;/g, " ").matchAll(/>([^<>]*[A-Za-z]{2}[^<>]*)</g)) {
        const text = m[1].trim().replace(/\s+/g, " ");
        if (!fine.test(text)) found.push(`${file}: ${text}`);
      }
    }
    expect(found).toEqual([]);
  });
});
