#!/usr/bin/env python3
"""下書きに、埋め忘れ・注記・空の節が残っていないかを調べる。
Checks a draft for unfilled blanks, leftover notes, and empty sections.

python3 check_draft.py [--english-headings] <draft.md>...
"""
import re
import sys

JA = re.compile(r"[ぁ-んァ-ヶ一-龠]")
FENCE = re.compile(r"\s*(?:>\s*)*(`{3,}|~{3,})")
# GitHub の Markdown でそのまま使うタグと、<https://…> の形のリンクは、埋め忘れではない
TAGS = "a b br code dd del details div dl dt em h1 h2 h3 h4 h5 h6 hr i img ins kbd li ol p picture pre q s source span strong sub summary sup table tbody td th thead tr ul var video"
ALLOWED = re.compile(r"</?(?:%s)(?:\s+(?:open|[\w:-]+=(?:\"[^\"]*\"|'[^']*'|[^\s<>\"']+)))*\s*/?>|<(?:https?://|mailto:)[^<>\s]+>|<[^<>\s@]+@[^<>\s@]+>" % "|".join(TAGS.split()), re.I)


def check(text, english_headings=False):
    ja = bool(JA.search(text))
    say = lambda japanese, english: japanese if ja else english
    problems, blocks, fence = [], [], None  # blocks: (行番号, 見出しの深さ。本文は 0, 題)
    lines = text.splitlines()
    for number, line in enumerate(lines, 1):
        mark = FENCE.match(line)
        if mark:
            token = mark.group(1)
            if fence is None:
                fence = token
            elif token[0] == fence[0] and len(token) >= len(fence):
                fence = None
            blocks.append((number, 0, ""))
            continue
        # コードの中の <名前> は、読む人が置き換える値なので調べない
        if fence is not None:
            continue
        plain = re.sub(r"(`+).+?\1", "code", line)
        if "<!--" in plain:
            problems.append((number, say("注記が残っている", "Leftover note")))
        plain = re.sub(r"<!--.*?(?:-->|$)", "", plain)
        for hole in re.findall(r"<[^<>]+>", ALLOWED.sub("", plain)):
            problems.append((number, say("埋めていない欄", "Unfilled blank") + f": {hole}"))
        heading = re.match(r"(#{1,6}) (.+)", plain)
        if heading:
            level, title = len(heading.group(1)), heading.group(2).strip()
            blocks.append((number, level, title))
            if english_headings and level > 1 and JA.search(title):
                problems.append((number, f"見出しが日本語（リポジトリの決まりなら可）: {title}"))
        elif plain.strip():
            blocks.append((number, 0, ""))
    if fence is not None:
        problems.append((len(lines), say("コードブロックが閉じていない", "Unclosed code block")))
    for index, (number, level, title) in enumerate(blocks):
        following = blocks[index + 1][1] if index + 1 < len(blocks) else 1
        if level and 0 < following <= level:
            problems.append((number, say("中身のない節", "Empty section") + f": {title}"))
    return sorted(problems)


def main(argv):
    english_headings = "--english-headings" in argv
    paths = [a for a in argv if a != "--english-headings"]
    if not paths:
        print(__doc__, file=sys.stderr)
        return 2
    failed = False
    for path in paths:
        with open(path, encoding="utf-8") as file:
            for number, message in check(file.read(), english_headings):
                failed = True
                print(f"{path}:{number}: {message}")
    if not failed:
        print("OK")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
