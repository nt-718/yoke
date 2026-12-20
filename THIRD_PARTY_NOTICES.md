# Third-party notices / 第三者の表記

依存の一覧、出典の表記、各ライセンスの原文を分けて確認する資料です。以下の既存のライセンス本文・著作権表記はそのまま保持しています。This guide separates dependency manifests, attribution, and original license terms; the notices below remain unchanged.

## 表記と利用条件の調べ方 / Reading the notices

![表記と利用条件の調べ方 / Reading the notices](docs/diagrams/license-sources.svg)

- 依存の版はpackage.jsonとCargo.lockを確認します。Check the manifests for dependency versions.
- 個別の条件は各項目の原文を参照します。Read the original license terms for each item.

yoke本体のコード・文書は [MIT License](LICENSE)。依存ライブラリと配色の原典にはそれぞれのライセンス・著作権表示がある。以下は同梱する配色の出典と保存した原文（2026-12-13確認）。yokeではコントラスト等を調整した色も使う。

| 配色 | 原典 | ライセンス原文 |
| --- | --- | --- |
| Iceberg | [cocopon/iceberg.vim](https://github.com/cocopon/iceberg.vim) | [MIT](docs/licenses/iceberg.txt) |
| Solarized | [Ethan Schoonover / Solarized](https://github.com/altercation/solarized) | [MIT](docs/licenses/solarized.txt) |
| Gruvbox | [gruvbox-community/gruvbox](https://github.com/gruvbox-community/gruvbox)（Pavel Pertsev / morhetz） | [MIT](docs/licenses/gruvbox.txt) |
| Catppuccin | [catppuccin/catppuccin](https://github.com/catppuccin/catppuccin) | [MIT](docs/licenses/catppuccin.txt) |
| Tokyo Night | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) | [Apache-2.0](docs/licenses/tokyonight.txt) |
| Rosé Pine | [rose-pine/rose-pine-theme](https://github.com/rose-pine/rose-pine-theme) | [MIT](docs/licenses/rosepine.txt) |
| Everforest | [sainnhe/everforest](https://github.com/sainnhe/everforest) | [MIT](docs/licenses/everforest.txt) |
| GitHub | [primer/github-vscode-theme](https://github.com/primer/github-vscode-theme) | [MIT](docs/licenses/github.txt) |

[取得元の一覧](docs/licenses/sources.json)。外部の著作権表示とライセンス原文を、yoke本体のライセンスへ置き換えない。

JavaScript・Rustの依存と版は [package-lock.json](package-lock.json)・[Cargo.lock](Cargo.lock)。ソース取得時は各パッケージに含まれるライセンスも提供される。依存・配色を追加または変更するときは出典と原文を確認し、バイナリを配布する場合も必要なライセンス原文を一緒に配布する。
