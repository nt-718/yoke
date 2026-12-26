import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { call, errorMessage, onDomainChanged } from "../../../../shared/api/ipc";
import { insertAsk } from "../../../assistant/context";
import { useUi } from "../../../../app/navigation/store";
import { ComposerAddButton, SendButton, Spinner, StopButton } from "../../../../shared/ui";
import { applyCompletion, enterAction, rankCommands, slashQuery, type SlashCommand, type SlashList } from "./slash";
import { applyMention, mentionQuery, rankSubagents, type Subagent, type SubagentList } from "./mention";
import { bytesToBase64, canSend, formatSize, IMAGES_PER_MESSAGE, kindLabel, splitFiles, withPrefix, type Attachment } from "./attachments";
import { plural, tr } from "../../../../shared/i18n";
import { SessionControls } from "../../SessionControls";
import { acceptsSuggestion, visibleSuggestion, type Suggestion } from "./suggest";
import { activeRecall, addSent, promptHistory, recallDirection, stepRecall, type Recall, type SentPrompt } from "./promptHistory";
import { CommentChips } from "../../../comments/Comments";
import { runBox, useBoxComments, useComments } from "../../../comments/store";
import { buildCommentMessage } from "../../../comments/model";
import type { RunFeatures } from "../../runFeatures";
import { type Item, type ChatBar } from "../model";

/** 入力中の下書き（表示の切替やペインの移動で消さない。アプリの実行中だけ保持） */
const drafts = new Map<string, string>();
/** この画面から送った文と、↑↓ で呼び戻している途中の状態（DEC-20261224-input-history。どちらもアプリの実行中だけ。保存しない） */
const sentPrompts = new Map<string, SentPrompt[]>();
const recalls = new Map<string, Recall>();

/** 送る前の添付（表示の切替やペインの移動で消さない。アプリの実行中だけ保持） */
const attachDrafts = new Map<string, Attachment[]>();
/** 縮小表示に使うdata URLの上限（それより大きい画像は名前だけ出す） */
const PREVIEW_MAX_BYTES = 4 * 1024 * 1024;

/** 候補の一覧はセッションごとに少しの間だけ覚える（打つたびに読み直さない） */
const slashCache = new Map<string, { at: number; list: SlashList }>();
const SLASH_TTL_MS = 60_000;
/** `@` のサブエージェントの候補（DEC-20261205-mention-subagents）。/ と同じく少しの間だけ覚える */
const agentCache = new Map<string, { at: number; list: SubagentList }>();

/**
 * 入力欄：Enterで送信、⇧Enterで改行（IMEの変換中は送らない）。送信は端末への貼り付け＋Enter。
 * 先頭に / を打つとスラッシュコマンドの候補を出す（DEC-20261128-chat-slash-commands）。↑↓で選び、Tabで補完、Enterで補完（引数のないものはそのまま送信）、Escで閉じる。
 * 端末に画面を開くコマンド（/help・/model 等）を送ったら端末表示へ切り替える（チャットからは見えないため）。
 * Claude Code では、行頭か空白の直後に @ を打つとサブエージェントの候補を出し、選ぶと `@agent-<名前>` を入れる（DEC-20261205-mention-subagents）。
 * 空の欄か文の先頭で ↑ を押すと、前に送った指示を呼び戻す。↓ で新しいほうへ、最後は書きかけに戻る（DEC-20261224-input-history）。
 */
export function Composer({ runId, items, features, model, blocked, working, onTerminal, dropRef, prefix, top, insert, onInserted, wantFocus, onFocused, meter, bar }: { runId: string; items: Item[]; features: RunFeatures | null; model: string | null; blocked: boolean; working: boolean; onTerminal: () => void; dropRef: { current: ((files: File[]) => void) | null }; prefix: string | null; top?: ReactNode; insert: string | null; onInserted?: () => void; wantFocus?: boolean; onFocused?: () => void; meter?: ReactNode; bar?: ChatBar }) {
  const toast = useUi((s) => s.toast);
  // 画像の添付（DEC-20261128-chat-image-input）：保存はyoke、送信時にIDだけを渡す
  const [atts, setAttsState] = useState<Attachment[]>(() => attachDrafts.get(runId) ?? []);
  const attsRef = useRef(atts);
  const setAtts = (f: (prev: Attachment[]) => Attachment[]) => {
    const next = f(attsRef.current);
    attsRef.current = next;
    if (next.length) attachDrafts.set(runId, next);
    else attachDrafts.delete(runId);
    setAttsState(next);
  };
  // 画像のほかに CSV・テキスト・PDF などのファイルも添付できるか（DEC-20261205-chat-file-attachments）。CLI の名前ではなく Rust が決めた値（DEC-20261212-feature-based-ui）
  const withFiles = !!features?.fileAttachments;
  const mentions = !!features?.subagentMentions;
  const addFiles = async (files: File[]) => {
    const { accept, reject } = splitFiles(files, attsRef.current.length, withFiles);
    for (const r of reject) toast("error", `${r.name}: ${r.reason}`);
    for (const file of accept) {
      const tmpId = `tmp-${Math.random().toString(36).slice(2)}`;
      const image = file.type.startsWith("image/");
      const name = file.name || tr("ファイル", "File");
      setAtts((p) => [...p, { id: tmpId, name, bytes: file.size, mediaType: file.type, preview: null, pending: true, kind: image ? "image" : "file" }]);
      try {
        const data = bytesToBase64(new Uint8Array(await file.arrayBuffer()));
        const preview = image && file.size <= PREVIEW_MAX_BYTES ? `data:${file.type};base64,${data}` : null;
        const r = await call<{
          id: string;
          name: string;
          mediaType: string;
          bytes: number;
          kind: "image" | "file";
        }>("session_attach_data", { runId, data, name: file.name || null });
        if (!attsRef.current.some((a) => a.id === tmpId)) {
          // 保存中に外された
          void call("session_attachment_remove", { runId, id: r.id }).catch(() => undefined);
          continue;
        }
        setAtts((p) => p.map((a) => (a.id === tmpId ? { ...a, id: r.id, name: r.name, mediaType: r.mediaType, bytes: r.bytes, preview: r.kind === "image" ? preview : null, pending: false, kind: r.kind } : a)));
      } catch (e) {
        setAtts((p) => p.filter((a) => a.id !== tmpId));
        toast("error", `${name}: ${errorMessage(e)}`);
      }
    }
  };
  useEffect(() => {
    dropRef.current = (files) => void addFiles(files);
    return () => {
      dropRef.current = null;
    };
  });
  const pickImages = async () => {
    try {
      const r = await call<{
        cancelled: boolean;
        attachments: {
          id: string;
          name: string;
          mediaType: string;
          bytes: number;
          preview?: string;
          kind: "image" | "file";
        }[];
        errors?: { name: string; message: string }[];
      }>("session_pick_attachments", { runId });
      for (const e of r.errors ?? []) toast("error", `${e.name}: ${e.message}`);
      const room = Math.max(0, IMAGES_PER_MESSAGE - attsRef.current.length);
      const take = r.attachments.slice(0, room);
      for (const extra of r.attachments.slice(room)) void call("session_attachment_remove", { runId, id: extra.id }).catch(() => undefined);
      if (r.attachments.length > room) toast("error", tr(`添付は1回に${IMAGES_PER_MESSAGE}個までです`, `Up to ${plural(IMAGES_PER_MESSAGE, "attachment")} per message`));
      setAtts((p) => [...p, ...take.map((a) => ({ id: a.id, name: a.name, bytes: a.bytes, mediaType: a.mediaType, preview: a.preview ?? null, pending: false, kind: a.kind }))]);
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      ref.current?.focus();
    }
  };
  const removeAtt = (a: Attachment) => {
    setAtts((p) => p.filter((x) => x.id !== a.id));
    if (!a.pending) void call("session_attachment_remove", { runId, id: a.id }).catch(() => undefined);
    ref.current?.focus();
  };
  const [text, setText] = useState(() => drafts.get(runId) ?? "");
  const [busy, setBusy] = useState(false);
  // 返答・計画・ファイルに付けたコメント（DEC-20261204-markdown-comments）。送信で本文と1通にまとめる
  const box = runBox(runId);
  const comments = useBoxComments(box);
  const [caret, setCaret] = useState(0);
  const [slash, setSlash] = useState<SlashList | null>(() => slashCache.get(runId)?.list ?? null);
  const [slashErr, setSlashErr] = useState<string | null>(null);
  const [sel, setSel] = useState(0);
  const [dismissed, setDismissed] = useState<string | null>(null);
  const ref = useRef<HTMLTextAreaElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(200, el.scrollHeight)}px`;
  }, [text]);

  // 開く操作（ショートカットなど）のときだけ入力欄へ移る。表示しただけでは移らない
  useEffect(() => {
    if (!wantFocus) return;
    ref.current?.focus();
    onFocused?.();
  }, [wantFocus]); // eslint-disable-line react-hooks/exhaustive-deps

  const query = slashQuery(text, caret);
  const open = query !== null && dismissed !== text;
  // 候補は / を打ったときに読む（セッションごとに60秒覚える）
  useEffect(() => {
    if (!open) return;
    const hit = slashCache.get(runId);
    if (hit && Date.now() - hit.at < SLASH_TTL_MS) {
      setSlash(hit.list);
      return;
    }
    let stopped = false;
    call<SlashList>("session_slash_commands", { runId })
      .then((list) => {
        slashCache.set(runId, { at: Date.now(), list });
        if (!stopped) {
          setSlash(list);
          setSlashErr(null);
        }
      })
      .catch((e) => {
        if (!stopped) setSlashErr(errorMessage(e));
      });
    return () => {
      stopped = true;
    };
  }, [open, runId]);
  const matches = useMemo(() => (open && slash ? rankCommands(slash.commands, query ?? "") : []), [open, slash, query]);
  // @ のサブエージェント（DEC-20261205-mention-subagents）：対応する CLI だけ（DEC-20261212-feature-based-ui）。/ の候補が出ているときは出さない
  const mention = mentions && query === null ? mentionQuery(text, caret) : null;
  const mOpen = mention !== null && dismissed !== text;
  const [agents, setAgents] = useState<SubagentList | null>(() => agentCache.get(runId)?.list ?? null);
  const [agentsErr, setAgentsErr] = useState<string | null>(null);
  useEffect(() => {
    if (!mOpen) return;
    const hit = agentCache.get(runId);
    if (hit && Date.now() - hit.at < SLASH_TTL_MS) {
      setAgents(hit.list);
      return;
    }
    let stopped = false;
    call<SubagentList>("session_subagents", { runId })
      .then((list) => {
        agentCache.set(runId, { at: Date.now(), list });
        if (!stopped) {
          setAgents(list);
          setAgentsErr(null);
        }
      })
      .catch((e) => {
        if (!stopped) setAgentsErr(errorMessage(e));
      });
    return () => {
      stopped = true;
    };
  }, [mOpen, runId]);
  const agentMatches = useMemo(() => (mOpen && agents ? rankSubagents(agents.agents, mention?.query ?? "") : []), [mOpen, agents, mention?.query]);
  const listLen = open ? matches.length : agentMatches.length;
  const selIndex = Math.min(sel, Math.max(0, listLen - 1));
  const current = open ? matches[selIndex] : undefined;
  const currentAgent = mOpen ? agentMatches[selIndex] : undefined;
  useEffect(() => setSel(0), [query, mention?.query]);
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-i="${selIndex}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selIndex, open, mOpen]);

  // 次の指示の候補（DEC-20261202-next-prompt-suggestion）：応答が終わるとyokeが作る。見せるだけで、送るかは人が決める
  const [suggestion, setSuggestion] = useState<Suggestion | null>(null);
  useEffect(() => {
    let stopped = false;
    const load = () =>
      call<Suggestion>("prompt_suggestion_get", { runId })
        .then((r) => !stopped && setSuggestion(r))
        .catch(() => !stopped && setSuggestion(null));
    setSuggestion(null);
    void load();
    const off = onDomainChanged((entity, id) => {
      if (entity === "suggestions" && id === runId) void load();
    });
    return () => {
      stopped = true;
      off();
    };
  }, [runId]);
  const update = (v: string, caretAt?: number) => {
    setText(v);
    if (caretAt !== undefined) {
      setCaret(caretAt);
      requestAnimationFrame(() => {
        const el = ref.current;
        if (el) {
          el.focus();
          el.setSelectionRange(caretAt, caretAt);
        }
      });
    }
    if (v) drafts.set(runId, v);
    else drafts.delete(runId);
  };
  // 同じ依頼を二度入れない（Reactの開発モードは effect を2回呼ぶ）
  const inserted = useRef<string | null>(null);
  useEffect(() => {
    if (!insert) {
      inserted.current = null;
      return;
    }
    if (inserted.current === insert) return;
    inserted.current = insert;
    const v = insertAsk(text, insert);
    update(v, v.length);
    onInserted?.();
  }, [insert]); // eslint-disable-line react-hooks/exhaustive-deps
  const send = async (value = text) => {
    const cmts = useComments.getState().boxes[box] ?? [];
    if (!canSend(value, attsRef.current, cmts.length) || busy) return;
    // 承認待ちの間に送ると、Enterが承認になる恐れがある（DEC-20261130-chat-approvals-questions。送る側でも断る）
    if (blocked) {
      toast("info", tr("承認待ち・入力待ちに答えてから送ってください（書いた文は残ります）", "Answer the pending approval or input first (your text is kept)"));
      return;
    }
    // コメントの一覧を前に付けるとコマンドにならない
    if (cmts.length > 0 && value.trimStart().startsWith("/")) {
      toast("info", tr("コメントとコマンドは一緒に送れません（コメントは残ります）", "Comments can't be sent with a command (your comments are kept)"));
      return;
    }
    setBusy(true);
    try {
      const attachments = attsRef.current.map((a) => a.id);
      const full = withPrefix(prefix, buildCommentMessage(cmts, value));
      const r = await call<{
        sent: boolean;
        openTerminal?: boolean;
        command?: string | null;
      }>("session_send_prompt", { runId, text: full, attachments });
      sentPrompts.set(runId, addSent(sentPrompts.get(runId) ?? [], { text: value, full, at: Date.now() }));
      recalls.delete(runId);
      update("");
      // 送った画像のファイルは残す（CLIが読み直すことがある。7日後に片付ける）
      setAtts(() => []);
      if (cmts.length) useComments.getState().remove(box, cmts.map((c) => c.id));
      if (r.openTerminal) {
        toast("info", tr(`/${r.command} は端末に画面を開くため、端末表示に切り替えました（⌃\` でチャットへ戻る）`, `/${r.command} opens a screen in the terminal, so the terminal is now shown (⌃\` to go back to chat)`));
        onTerminal();
      }
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
      ref.current?.focus();
    }
  };
  const complete = (cmd: SlashCommand, thenSend: boolean) => {
    const v = applyCompletion(text, cmd);
    if (thenSend) {
      void send(v);
      return;
    }
    update(v, v.length);
  };
  const completeMention = (a: Subagent) => {
    if (!mention) return;
    const r = applyMention(text, mention, a.name);
    update(r.text, r.caret);
  };
  const ghost = open || mOpen ? null : visibleSuggestion(suggestion, text, atts.length, blocked);
  const listId = `slash-${runId}`;
  return (
    <div className="composer-box">
      <div className="composer">
        {open && (
          <div className="slash-pop" ref={listRef} id={listId} role="listbox" aria-label={tr("スラッシュコマンドの候補", "Slash command suggestions")}>
            {!slash && !slashErr && (
              <div className="slash-note">
                <Spinner /> {tr("候補を読み込み中", "Loading suggestions")}
              </div>
            )}
            {slashErr && <div className="slash-note chat-err">{slashErr}</div>}
            {slash && matches.length === 0 && <div className="slash-note">{tr("一致なし", "No matches")}</div>}
            {matches.map((c, i) => (
              <div
                key={c.name}
                id={`${listId}-${i}`}
                data-i={i}
                role="option"
                aria-selected={i === selIndex}
                className={`slash-item${i === selIndex ? " on" : ""}`}
                title={c.description}
                onMouseDown={(e) => {
                  // 入力欄のフォーカスを保つ
                  e.preventDefault();
                  complete(c, false);
                }}
                onMouseEnter={() => setSel(i)}
              >
                <span className="slash-name">/{c.name}</span>
                {c.argumentHint && <span className="slash-hint">{c.argumentHint}</span>}
                <span className="slash-desc ellipsis">{c.description}</span>
                {c.kind === "ui" && (
                  <span className="slash-tag" title={tr("端末に画面を開きます。送信後に端末表示へ切り替えます", "Opens a screen in the terminal. Switches to the terminal after sending")}>
                    {tr("端末", "Terminal")}
                  </span>
                )}
                {c.source !== "builtin" && <span className="slash-src">{c.sourceLabel}</span>}
              </div>
            ))}
            {slash && slash.notes.length > 0 && (
              <div className="slash-foot">
                {slash.notes.map((n) => (
                  <div key={n}>{n}</div>
                ))}
              </div>
            )}
          </div>
        )}
        {mOpen && (
          <div className="slash-pop" ref={listRef} id={listId} role="listbox" aria-label={tr("サブエージェントの候補", "Subagent suggestions")}>
            {!agents && !agentsErr && (
              <div className="slash-note">
                <Spinner /> {tr("候補を読み込み中", "Loading suggestions")}
              </div>
            )}
            {agentsErr && <div className="slash-note chat-err">{agentsErr}</div>}
            {agents && agentMatches.length === 0 && <div className="slash-note">{tr("一致なし（.claude/agents/ に置いたサブエージェントが出ます）", "No matches (subagents in .claude/agents/ show up here)")}</div>}
            {agentMatches.map((a, i) => (
              <div
                key={a.name}
                id={`${listId}-${i}`}
                data-i={i}
                role="option"
                aria-selected={i === selIndex}
                className={`slash-item${i === selIndex ? " on" : ""}`}
                title={a.description}
                onMouseDown={(e) => {
                  // 入力欄のフォーカスを保つ
                  e.preventDefault();
                  completeMention(a);
                }}
                onMouseEnter={() => setSel(i)}
              >
                <span className="slash-name">@{a.name}</span>
                <span className="slash-desc ellipsis">{a.description}</span>
                <span className="slash-src">{a.sourceLabel}</span>
              </div>
            ))}
            {agents && agents.notes.length > 0 && (
              <div className="slash-foot">
                {agents.notes.map((n) => (
                  <div key={n}>{n}</div>
                ))}
              </div>
            )}
          </div>
        )}
        {(atts.length > 0 || top || comments.length > 0) && (
          <div className="composer-atts" aria-label={tr("送信時に添えるもの", "Attached to your message")}>
            {top}
            <CommentChips box={box} comments={comments} />
            {atts.map((a) => (
              <div key={a.id} className="att-chip" title={tr(`${a.name}（${formatSize(a.bytes)}）`, `${a.name} (${formatSize(a.bytes)})`)}>
                {a.preview ? <img src={a.preview} alt="" /> : <span className="att-noimg">{kindLabel(a)}</span>}
                <span className="att-name ellipsis">{a.name}</span>
                <span className="att-size">{a.pending ? <Spinner /> : formatSize(a.bytes)}</span>
                <button className="iconbtn" aria-label={tr(`${a.name} を外す`, `Remove ${a.name}`)} title={tr("外す", "Remove")} onClick={() => removeAtt(a)}>
                  ×
                </button>
              </div>
            ))}
          </div>
        )}
        <textarea
          ref={ref}
          rows={1}
          value={text}
          aria-label={tr("CLIへ送るメッセージ", "Message to the CLI")}
          aria-autocomplete="list"
          aria-expanded={open || mOpen}
          aria-controls={open || mOpen ? listId : undefined}
          aria-activedescendant={current || currentAgent ? `${listId}-${selIndex}` : undefined}
          placeholder={ghost ?? tr("メッセージ", "Message")}
          title={
            mentions && withFiles
              ? tr("Enterで送信・⇧Enterで改行・↑で前の指示。先頭に / でコマンドの候補、@ でサブエージェントの候補（↑↓で選択・Tabで補完）。画像・ファイルは貼り付け・ドロップ・左下の「＋」で添付", "Enter to send, ⇧Enter for a new line, ↑ for earlier instructions. Start with / for commands, type @ for subagents (↑↓ to select, Tab to complete). Attach images and files by pasting, dropping, or with + at the bottom left")
              : tr("Enterで送信・⇧Enterで改行・↑で前の指示。先頭に / でコマンドの候補（↑↓で選択・Tabで補完）。画像は貼り付け・ドロップ・左下の「＋」で添付", "Enter to send, ⇧Enter for a new line, ↑ for earlier instructions. Start with / for commands (↑↓ to select, Tab to complete). Attach images by pasting, dropping, or with + at the bottom left")
          }
          onChange={(e) => {
            update(e.target.value);
            setCaret(e.target.selectionStart ?? e.target.value.length);
          }}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart ?? 0)}
          onPaste={(e) => {
            // 画像の貼り付け（スクリーンショットのコピー等）は添付にする
            const files = Array.from(e.clipboardData.files);
            if (files.length === 0) return;
            e.preventDefault();
            void addFiles(files);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (open) {
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setDismissed(text);
                return;
              }
              if (current && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
                e.preventDefault();
                const n = matches.length;
                setSel((selIndex + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
                return;
              }
              if (current && e.key === "Tab" && !e.shiftKey) {
                e.preventDefault();
                complete(current, false);
                return;
              }
              if (current && e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                const act = enterAction(query ?? "", current);
                if (act === "send") void send();
                else complete(current, act === "complete-send");
                return;
              }
            }
            if (mOpen) {
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setDismissed(text);
                return;
              }
              if (currentAgent && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
                e.preventDefault();
                const n = agentMatches.length;
                setSel((selIndex + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
                return;
              }
              // Tab・Enter は名前を入れるだけ（送らない。続けて頼むことを書けるように）
              if (currentAgent && (e.key === "Tab" || e.key === "Enter") && !e.shiftKey) {
                e.preventDefault();
                completeMention(currentAgent);
                return;
              }
            }
            if (acceptsSuggestion(e, ghost)) {
              e.preventDefault();
              update(ghost ?? "", (ghost ?? "").length);
              return;
            }
            const el = e.currentTarget;
            const recall = activeRecall(recalls.get(runId), text);
            const dir = recallDirection(e, text, el.selectionStart, el.selectionEnd, recall !== null);
            const step = dir && stepRecall(recall, dir, text, () => promptHistory(items, sentPrompts.get(runId) ?? []));
            // いちばん古い指示で ↑ を押しても、カーソルを動かさない（続けて ↓ で戻れるように）
            if (step || (dir && recall)) e.preventDefault();
            if (step) {
              if (step.recall) recalls.set(runId, step.recall);
              else recalls.delete(runId);
              // / や @ を含む文でも候補を開かない（開くと ↑↓ が候補の選択に取られる）
              setDismissed(step.text);
              update(step.text, step.text.length);
              return;
            }
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <div className="composer-bar">
          <ComposerAddButton
            onClick={() => void pickImages()}
            title={withFiles ? tr("画像・ファイル（CSV・テキスト・PDF など）を添付（⌘V の貼り付け・ドロップでも添付できます）", "Attach images or files such as CSV, text and PDF (you can also paste with ⌘V or drop them)") : tr("画像を添付（⌘V の貼り付け・ドロップでも添付できます）", "Attach images (you can also paste with ⌘V or drop them)")}
          />
          {bar && (
            <div className="composer-lead">
              {bar.lead}
            </div>
          )}
          <span className="spacer" />
          {ghost && (
            <span className="composer-model" title={tr("次の指示の候補です。Tabで入力欄に入れます（送信はしません）", "A suggested next instruction. Press Tab to put it in the box (it isn't sent)")}>
              {tr("Tabで候補を入力", "Tab to use suggestion")}
            </span>
          )}
          <SessionControls runId={runId} modelLabel={model} disabled={blocked || working} />
          {meter}
          {/* 応答中・承認待ちで入力が空なら、送信の位置に中断（Ctrl-C）を出す。文字を入れると送信に戻る（応答中の送信はCLIが順に受ける） */}
          {bar && (working || blocked) && !canSend(text, atts, comments.length) ? (
            <StopButton onClick={bar.onStop} title={tr("中断（Ctrl-Cを送る）", "Interrupt (sends Ctrl-C)")} />
          ) : (
            <SendButton onClick={() => send()} disabled={blocked || !canSend(text, atts, comments.length)} title={blocked ? tr("承認待ち・入力待ちの間は送れません", "Can't send while an approval or input is pending") : tr("送信（Enter）", "Send (Enter)")} />
          )}
          {bar?.stopExtra}
        </div>
      </div>
    </div>
  );
}
