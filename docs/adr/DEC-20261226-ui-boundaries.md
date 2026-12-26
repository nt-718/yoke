---
status: accepted
date: 2026-12-26
related: [DEC-20261224-phone-remote]
---

# DEC-20261226-ui-boundaries：スマホとデスクトップで共通の表示と操作を切り分ける

## Context and Problem Statement

トーストを出す画面がデスクトップのワークスペースを経由して xterm まで読み込んでいた。ファイル選択とワークスペースの操作も相互に参照していた。

## Decision Outcome

通知の状態とファイル選択の状態をそれぞれ描画から独立させる。ページ見出しのドラッグ操作はデスクトップに置く。CSSは機能単位で分け、デスクトップでは既存の適用順を保ち、スマホでは共用するものを明示して読み込む。保存キーやルート名は維持する。

### Confirmation

2画面同時の Vite ビルドでスマホのエントリーと静的依存先を合算し、初期分離時に約929 KBから約501 KBとなり、xterm とワークスペースのモジュールが除かれた。トーストの保持と消去、ファイル選択の再表示をユニットテストで確認する。

## More Information

### Unverified Points and Constraints

実機の転送時間は回線とキャッシュに依存する。上記の値は非圧縮の JavaScript のサイズ。
