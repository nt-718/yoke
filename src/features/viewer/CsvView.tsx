// CSV/TSVの表。見出しと行番号を固定し、見える行だけを描く。絞り込み・並べ替えは表示だけで、ファイルは変えない。
import { useEffect, useMemo, useRef, useState } from "react";
import { columnWidths, detectDelimiter, numericColumns, parseTable, viewRows, type Sort } from "./model";
import { plural, tr } from "../../shared/i18n";

const ROW_H = 26;
const OVERSCAN = 12;

export function CsvView({ path, text }: { path: string; text: string }) {
  const table = useMemo(() => parseTable(text, detectDelimiter(path, text)), [path, text]);
  const [header, setHeader] = useState(true);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort | null>(null);
  const [cell, setCell] = useState<{ row: number; col: number } | null>(null);
  const body = useMemo(() => (header ? table.rows.slice(1) : table.rows), [table, header]);
  const numeric = useMemo(() => numericColumns(body, table.cols), [body, table.cols]);
  const widths = useMemo(() => columnWidths(table.rows, table.cols), [table]);
  const rows = useMemo(() => viewRows(body, query, sort, numeric), [body, query, sort, numeric]);
  const box = useRef<HTMLDivElement>(null);
  const [scroll, setScroll] = useState({ top: 0, h: 600 });
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setScroll((s) => ({ ...s, h: el.clientHeight })));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  // ファイルが更新されて行・列が減っても、存在しないセルを指したままにしない
  useEffect(() => {
    setCell((c) => (c && c.row < body.length && c.col < table.cols ? c : null));
    setSort((s) => (s && s.col < table.cols ? s : null));
  }, [body, table.cols]);

  const first = Math.max(0, Math.min(rows.length, Math.floor(scroll.top / ROW_H) - OVERSCAN));
  const last = Math.min(rows.length, Math.ceil((scroll.top + scroll.h) / ROW_H) + OVERSCAN);
  const toggleSort = (col: number) => setSort((s) => (s?.col !== col ? { col, dir: 1 } : s.dir === 1 ? { col, dir: -1 } : null));
  const heads = Array.from({ length: table.cols }, (_, c) => (header ? (table.rows[0]?.[c] ?? "") : tr(`列${c + 1}`, `Column ${c + 1}`)));
  // 行番号はファイルの中のデータの順番（見出しを除く）
  const numW = Math.max(4, String(body.length).length + 1);
  const total = widths.reduce((a, b) => a + b + 3, numW + 2);

  return (
    <div className="csv">
      <div className="csv-bar row small">
        <input className="csv-search" value={query} placeholder={tr("絞り込み", "Filter")} aria-label={tr("表を絞り込む", "Filter the table")} onChange={(e) => setQuery(e.target.value)} />
        <span className="dim">
          {query.trim() ? `${rows.length.toLocaleString()} / ` : ""}
          {tr(<>{body.length.toLocaleString()}行 × {table.cols}列</>, <>{plural(body.length, "row")} × {plural(table.cols, "column")}</>)}
        </span>
        <div className="spacer" />
        <label className="check">
          <input type="checkbox" checked={header} onChange={(e) => setHeader(e.target.checked)} /> {tr("1行目は見出し", "First row is a header")}
        </label>
      </div>
      {table.truncated && <div className="file-note">{tr(<>{table.rows.length.toLocaleString()}行 × {table.cols}列まで</>, <>Limited to {plural(table.rows.length, "row")} × {plural(table.cols, "column")}</>)}</div>}
      {table.unclosed && <div className="file-note">{tr("引用符が閉じていません", "Unclosed quote")}</div>}
      <div ref={box} className="csv-scroll" tabIndex={0} aria-label={tr("表", "Table")} onScroll={(e) => setScroll({ top: e.currentTarget.scrollTop, h: e.currentTarget.clientHeight })}>
        {table.rows.length === 0 ? (
          <div className="file-note">{tr("空", "Empty")}</div>
        ) : (
          <table aria-rowcount={rows.length} style={{ width: `${total}ch` }}>
            <colgroup>
              <col style={{ width: `${numW + 2}ch` }} />
              {widths.map((w, i) => (
                <col key={i} style={{ width: `${w + 3}ch` }} />
              ))}
            </colgroup>
            <thead>
              <tr>
                <th className="csv-num" aria-label={tr("行番号", "Row number")} />
                {heads.map((h, c) => (
                  <th key={c} className={numeric[c] ? "num" : ""} aria-sort={sort?.col === c ? (sort.dir === 1 ? "ascending" : "descending") : "none"}>
                    <button title={tr(`${h}（クリックで並べ替え）`, `${h} (click to sort)`)} onClick={() => toggleSort(c)}>
                      <span className="ellipsis">{h || " "}</span>
                      {sort?.col === c && <span>{sort.dir === 1 ? "▲" : "▼"}</span>}
                    </button>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {first > 0 && <Spacer rows={first} cols={table.cols + 1} />}
              {rows.slice(first, last).map((r, i) => (
                <tr key={r} className={`${(first + i) % 2 ? "odd" : ""} ${cell?.row === r ? "sel" : ""}`} aria-selected={cell?.row === r} style={{ height: ROW_H }}>
                  <td className="csv-num">{r + 1}</td>
                  {heads.map((_, c) => (
                    <td key={c} className={`${numeric[c] ? "num" : ""} ${cell?.row === r && cell.col === c ? "on" : ""}`} onClick={() => setCell({ row: r, col: c })}>
                      {body[r][c] ?? ""}
                    </td>
                  ))}
                </tr>
              ))}
              {last < rows.length && <Spacer rows={rows.length - last} cols={table.cols + 1} />}
            </tbody>
          </table>
        )}
        {table.rows.length > 0 && rows.length === 0 && <div className="file-note">{tr("一致なし", "No matches")}</div>}
      </div>
      {cell && body[cell.row] && (
        <div className="csv-cell">
          <div className="row small dim">
            <span className="ellipsis grow">
              {tr(<>{cell.row + 1}行 ・ {heads[cell.col] || `列${cell.col + 1}`}</>, <>Row {cell.row + 1} · {heads[cell.col] || `Column ${cell.col + 1}`}</>)}
            </span>
            <button className="iconbtn" aria-label={tr("セルの内容を閉じる", "Close the cell contents")} onClick={() => setCell(null)}>
              ×
            </button>
          </div>
          <pre>{body[cell.row][cell.col] || tr("（空）", "(Empty)")}</pre>
        </div>
      )}
    </div>
  );
}

/** 描いていない行の分の高さ */
function Spacer({ rows, cols }: { rows: number; cols: number }) {
  return (
    <tr aria-hidden="true">
      <td className="csv-space" colSpan={cols} style={{ height: rows * ROW_H }} />
    </tr>
  );
}
