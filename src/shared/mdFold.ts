// チャットの返答の Markdown を見出しごとにたたむ（DEC-20261205-collapsible-replies）。
// 解析結果（mdast）の一番上の階層で、見出しから「次の同じか上の階層の見出し」の手前までを1つの節にまとめ、
// <details class="md-fold"> として描く（コードブロックの中の # を見出しと間違えない）。下の階層の見出しは入れ子の節にする。
// <details> にするのは、⌘F の検索（DEC-20261201-chat-terminal-search）が閉じた中を「隠れた文」として扱い、見つけたら開けるため。

interface MdNode {
  type: string;
  depth?: number;
  children?: MdNode[];
  data?: Record<string, unknown>;
  position?: unknown;
}

/** 見出しから次の同じか上の階層の見出しまでを、入れ子の節にまとめる */
export function groupSections(nodes: MdNode[]): MdNode[] {
  const out: MdNode[] = [];
  let i = 0;
  while (i < nodes.length) {
    const n = nodes[i];
    if (n.type !== "heading" || !n.depth) {
      out.push(n);
      i++;
      continue;
    }
    let j = i + 1;
    while (j < nodes.length && !(nodes[j].type === "heading" && (nodes[j].depth ?? 7) <= n.depth)) j++;
    out.push({
      type: "foldSection",
      data: { hName: "details", hProperties: { className: ["md-fold"], dataDepth: n.depth } },
      children: [n, ...groupSections(nodes.slice(i + 1, j))],
    });
    i = j;
  }
  return out;
}

/** remark のプラグイン */
export function remarkFoldSections() {
  return (tree: MdNode) => {
    tree.children = groupSections(tree.children ?? []);
  };
}

/** 閉じた節の中の文（⌘F の「隠れた文」）。閉じた節の中にある節は、外側の分に含まれるので重ねない */
export function foldedText(root: Element): string | null {
  const closed = Array.from(root.querySelectorAll<HTMLDetailsElement>("details.md-fold")).filter((d) => !d.open && !d.parentElement?.closest("details.md-fold:not([open])"));
  const parts = closed.map((d) =>
    Array.from(d.children)
      .filter((c) => c.tagName !== "SUMMARY")
      .map((c) => c.textContent ?? "")
      .join("\n"),
  );
  const text = parts.join("\n").trim();
  return text ? text : null;
}
