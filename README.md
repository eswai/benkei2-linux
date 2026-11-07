# Benkei for Linux

大岡俊彦氏考案のかな入力方式「薙刀式」(v18) の Linux 実装です。Omarchy（Hyprland + fcitx5 + mozc）向けに作られています。

変換テーブルと変換ロジックは macOS 版 [Benkei2](https://github.com/eswai/Benkei2) を移植したものです。同時打鍵は時間ではなく、キーを押した順と離した順だけで判定します。旧版（[oyainput](https://github.com/inwskatsube/oyainput) ベースの `nginput`）は置き換え対象です。

## 仕組み

```
物理キーボード ─(evdev grab)─▶ benkei daemon ─(uinput)─▶ 仮想キーボード ─▶ fcitx5 + mozc（ローマ字入力）
                                  │
                 fcitx5 (D-Bus) ◀─┤  かな入力の状態取得・HJ/FG による切り替え
   Unix ソケット $XDG_RUNTIME_DIR/benkei.sock
                                  ├── benkei CLI（on / off / toggle / status / watch）
                                  └── Omarchy バーのウィジェット
```

- `crates/engine` — 変換ロジック（Benkei2 の `Naginata.swift`, `KeyRemapper.swift` を移植）。デバイスや IME には触れない純粋なロジックなので、テストしやすい
- `crates/benkei` — デーモンと CLI
- `data/naginata.yaml` — 変換テーブル（Benkei2 と同じ書式の Linux 版）
- `omarchy-plugin/` — omarchy-shell のバーウィジェット
- `packaging/` — systemd ユーザーサービス、udev ルール、PKGBUILD

## インストール

```sh
cd packaging && makepkg -si        # AUR / タグ付きリリースから
# ローカルの作業コピーから:  BENKEI_LOCAL=1 makepkg -si（コミット済みの内容が使われます）
```

初回だけ次を実行します。

```sh
sudo gpasswd -a "$USER" input      # キーボードの読み取りと /dev/uinput の利用を許可（要再ログイン）
benkei omarchy-setup               # バーにウィジェットを追加し、ログイン時の自動起動を有効にする
benkei doctor                      # 確認
```

## 使い方

| 操作 | 内容 |
|---|---|
| バーの「薙」をクリック | 薙刀式のオン/オフ（右クリックで設定を再読み込み） |
| Ctrl+Shift+0 / Ctrl+Shift+1 | 一時停止 / 再開 |
| H+J 同時押し | かな入力にする（fcitx5 をオン） |
| F+G 同時押し | 直接入力にする（fcitx5 をオフ） |
| `benkei status` / `benkei watch` | 状態の表示 / 変化の追跡（JSON） |

Ctrl・Shift・Alt・Super を押している間は通常のキーとして扱います（ショートカットはそのまま使えます）。

## 設定

`~/.config/benkei/config.toml`（初回起動時に作られます）

```toml
enabled = true     # 起動時に有効にする
include = []       # 対象キーボード名（部分一致）。空なら全キーボード
exclude = []       # 対象外キーボード名
# table = "/path/to/naginata.yaml"
```

テーブルを変更したいときは `/usr/share/benkei/naginata.yaml` を `~/.config/benkei/naginata.yaml` にコピーして編集し、`benkei reload` を実行します。`benkei check-table FILE` で書式を確認できます。

## Benkei2 のテーブルへの追従

```sh
python3 -I tools/sync-benkei2.py path/to/Benkei2/Benkei2/Naginata.yaml > data/naginata.yaml
cargo test
```

かなの部分はそのままコピーします。macOS 固有の操作は次のように置き換えます。

| Benkei2 (macOS) | Linux |
|---|---|
| Command+← / → | Home / End |
| Command+↑ / ↓ | Ctrl+Home / Ctrl+End |
| Shift+Command+Z（やり直し） | Ctrl+Y |
| Ctrl+K / Ctrl+J（カタカナ / ひらがな） | F7 / F6 |
| かな, かな（再変換） | 変換キー |
| JIS_Kana / JIS_Eisu | `ime: on` / `ime: off` |
| その他の Command / Option | Ctrl / Alt |
| Delete / ForwardDelete | BackSpace / Delete |

`character`（「」『』…などの記号や固有名詞の直接出力）は、fcitx5 を一時的にオフにして `wtype` で送信し、またオンに戻します。

## ライセンス

GPL-3.0-or-later。oyainput（INWORKS 勝部新氏）と Benkei2 に感謝します。
