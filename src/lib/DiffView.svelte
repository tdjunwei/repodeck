<script lang="ts">
  import { t, backendText } from "./i18n/index.svelte";
  import { renamedFrom } from "./renamed";
  let { diff, loading = false }: { diff: string | null; loading?: boolean } = $props();

  interface Line {
    kind: "add" | "del" | "hunk" | "meta" | "ctx";
    text: string;
    oldNo: number | null;
    newNo: number | null;
  }

  const lines = $derived.by<Line[]>(() => {
    if (!diff) return [];
    const out: Line[] = [];
    let o = 0,
      n = 0,
      inHunk = false;
    for (const raw of diff.replace(/\n$/, "").split("\n")) {
      if (raw.startsWith("@@")) {
        const m = /@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(raw);
        o = m ? +m[1] : 0;
        n = m ? +m[2] : 0;
        inHunk = true;
        out.push({ kind: "hunk", text: raw, oldNo: null, newNo: null });
      } else if (!inHunk || raw.startsWith("diff --git")) {
        inHunk = false;
        if (/^(diff --git|index |--- |\+\+\+ |new file|deleted file|similarity|rename )/.test(raw)) continue;
        if (raw.trim()) out.push({ kind: "meta", text: backendText(raw), oldNo: null, newNo: null });
      } else if (raw.startsWith("+")) {
        out.push({ kind: "add", text: raw.slice(1), oldNo: null, newNo: n++ });
      } else if (raw.startsWith("-")) {
        out.push({ kind: "del", text: raw.slice(1), oldNo: o++, newNo: null });
      } else if (raw.startsWith("\\")) {
        out.push({ kind: "meta", text: backendText(raw), oldNo: null, newNo: null });
      } else if (raw.startsWith("…")) {
        out.push({ kind: "meta", text: backendText(raw), oldNo: null, newNo: null }); // the backend's note that it stopped there
      } else {
        out.push({ kind: "ctx", text: raw.slice(1), oldNo: o++, newNo: n++ });
      }
    }
    return out;
  });
  const was = $derived(diff && !lines.length ? renamedFrom(diff) : null);
</script>

<div class="diff">
  {#if loading}
    <div class="note">{t("diff.loading")}</div>
  {:else if diff === null}
    <div class="note">{t("diff.select")}</div>
  {:else if !lines.length}
    <div class="note">{was ? t("diff.renamed", { was }) : t("diff.none")}</div>
  {:else}
    <table>
      <tbody>
        {#each lines as l, i (i)}
          <tr class={l.kind}>
            <td class="no">{l.oldNo ?? ""}</td>
            <td class="no">{l.newNo ?? ""}</td>
            <td class="sign">{l.kind === "add" ? "+" : l.kind === "del" ? "−" : ""}</td>
            <td class="code">{l.text}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>

<style>
  .diff {
    overflow: auto;
    height: 100%;
    font-family: var(--mono);
    font-size: 12px;
    background: var(--bg);
  }
  .note {
    padding: 16px;
    color: var(--muted);
    font-family: var(--sans);
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td {
    padding: 0 6px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    line-height: 18px;
    vertical-align: top;
  }
  .no {
    white-space: pre;
    color: var(--muted);
    text-align: right;
    user-select: none;
    width: 1%;
    opacity: 0.7;
  }
  .sign {
    width: 1%;
    user-select: none;
    color: var(--muted);
  }
  tr.add {
    background: var(--add-bg);
  }
  tr.add .sign {
    color: var(--good);
  }
  tr.del {
    background: var(--del-bg);
  }
  tr.del .sign {
    color: var(--bad);
  }
  tr.hunk td {
    background: var(--hunk-bg);
    color: var(--info);
    padding-top: 2px;
    padding-bottom: 2px;
  }
  tr.meta td {
    color: var(--muted);
    font-style: italic;
  }
</style>
