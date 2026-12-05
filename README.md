# Rimble Launcher

Apple Silicon 搭載の macOS 26 以降で動く、Alfred のようなランチャーとクリップボード履歴アプリです。Rust と AppKit（objc2）だけで作っていて、Electron や WebView は使っていません。

- リリースバイナリ: 約 0.7 MB
- 起動直後のメモリ: 約 14 MB（phys_footprint）／ 使用後: 約 20 MB
- 待機中の CPU 使用率: ほぼ 0%（クリップボードは 0.4 秒ごとに `changeCount` を確認するだけ）

## 機能

| 機能 | 既定のショートカット | 操作 |
|---|---|---|
| ランチャー | `⌥ Space` | 入力すると候補を表示 → `↑` `↓` で選択 → `Enter` で起動 |
| 計算 | （ランチャー内） | `1+5` と入力すると候補に `6` が出る → `Enter` でクリップボードにコピー |
| クリップボード履歴 | `⌘⌥ C` | 入力で絞り込み → `Enter` でクリップボードに設定して、元のアプリに貼り付け |

- `Esc` で閉じます。パネル外をクリックしても閉じます。
- アプリ名は英語名と日本語の表示名（例:「システム設定」）のどちらでも検索できます。
- 計算は `+ - * / % ^ ( )` に対応しています。全角（`１＋５`）、`×` `÷`、桁区切りの `,` も使えます。
- パスワードマネージャが「非公開」と印を付けたコピー（`org.nspasteboard.ConcealedType` など）は記録しません。
- 履歴は `~/Library/Application Support/RimbleLauncher/clipboard_history.json` に、本人だけが読める権限（0600）で保存します。

## ビルドとインストール

```bash
scripts/bundle.sh --install
```

`~/Applications/Rimble Launcher.app` ができます。Dock には出ず、メニューバーのアイコンから操作します。

### 初回だけ必要な設定

1. **貼り付けの許可**: 履歴から初めて貼り付けるとき、「アクセシビリティ」の許可を求めるダイアログが出ます。システム設定 → プライバシーとセキュリティ → アクセシビリティ で Rimble Launcher をオンにしてください。許可するまでは、クリップボードへのコピーまで行います（`⌘V` は手で押してください）。
2. **Alfred とのショートカットの重なり**: Alfred が `⌥ Space` を使っていると、そちらが優先されます。Alfred を終了するか、設定ウィンドウでショートカットを変えてください。
3. **ログイン時に起動**: 設定ウィンドウの「一般」でオンにできます（`~/Applications` にインストールしたアプリから設定してください）。

> アドホック署名のため、ビルドし直すとアクセシビリティの許可が外れることがあります。外れたら、一覧から一度削除してから許可し直してください。

## 設定

メニューバーのアイコン →「設定…」で設定ウィンドウが開きます。変更はすぐ保存され、**再起動しなくても反映されます**。

| タブ | 項目 |
|---|---|
| 一般 | ログイン時に起動、アップデートの自動確認、ランチャーのショートカット、設定ファイルを開く |
| ランチャー | 表示する候補の数、検索範囲（フォルダの追加・削除） |
| クリップボード | ビューアのショートカット、保持する件数、保持期間、すべての履歴を消去 |

ショートカットを変えるには、ボタンを押してから新しいキーの組み合わせを入力します（Esc で取り消し）。もう一方の機能と同じ組み合わせは使えません。

設定は `~/Library/Application Support/RimbleLauncher/config.toml` に保存されます。このファイルを直接編集した場合は、アプリを再起動してください。

```toml
launcher_hotkey = "option+space"      # 修飾キー: cmd / option / ctrl / shift
clipboard_hotkey = "cmd+option+c"
clipboard_history_limit = 200         # 履歴の最大件数
clipboard_retention_days = 90         # 保持日数 (0 = 無期限)
visible_rows = 8                      # 一度に表示する候補の行数
search_paths = []                     # アプリを探す追加フォルダ (例: ["~/Developer/Apps"])
```

アプリを探す場所: `/Applications`、`/System/Applications`、`/System/Library/CoreServices/Applications`、`~/Applications`、Finder、それに `search_paths`（各フォルダの 2 階層下まで）。

## 開発

```bash
cargo test            # ロジック部分のユニットテスト
cargo clippy --all-targets
cargo run             # バンドルせずに起動（アクセシビリティの許可はターミナル側に付きます）
swift scripts/make_icon.swift   # アプリアイコン (resources/AppIcon.icns) を作り直す
```

| 場所 | 役割 |
|---|---|
| `src/calc.rs` `src/fuzzy.rs` `src/search.rs` | 計算・あいまい検索・候補の生成（AppKit に依存しない） |
| `src/clipboard_history.rs` `src/history_writer.rs` | 履歴（変更しないデータ構造）と、別スレッドでの保存 |
| `src/config.rs` `src/hotkey_spec.rs` `src/settings_choices.rs` | 設定ファイル、ショートカットの解析と表示、設定画面の選択肢 |
| `src/platform/` | AppKit の UI、Carbon のホットキー、ペーストボード、`⌘V` の送信 |
| `src/platform/settings/` | 設定ウィンドウ（初めて開いたときに作るので、起動は遅くなりません） |

## 自動更新

起動して数秒後と 1 日 1 回、`https://github.com/hidemikimura/rimble-launcher/releases/latest/download/latest.json` を確認します。新しい版があると、メニューバーのアイコンが変わり、メニューに「バージョン ○○ に更新して再起動…」が出ます。選ぶと zip をダウンロードし、サイズと SHA-256、Developer ID の署名（実行中のアプリと同じチーム）、バージョンを確かめてから入れ替えて再起動します。

- Developer ID で署名していないビルド（`scripts/bundle.sh` のアドホック署名など）は更新しません。
- 手元で試すときは、環境変数 `RIMBLE_UPDATE_URL` で `latest.json` の URL を差し替えられます（`http://127.0.0.1:<port>/` も可）。

| ファイル | 役割 |
|---|---|
| `src/update.rs` `src/update_state.rs` | 更新情報の検証・版の比較、確認と更新の状態（AppKit に依存しない） |
| `src/platform/updater.rs` | curl・ditto・codesign を使ったダウンロード、検証、入れ替え |
| `src/platform/update_controller.rs` | 自動確認のタイマー、メニュー、確認ダイアログ |

## リリース

署名と公証はこの Mac で行い、GitHub Releases へは `gh` で上げます。GitHub に署名用の鍵や Secrets は置きません。

前提（1回だけ）: キーチェーンに Developer ID Application 証明書があり、公証の認証情報を保存してあること。

```bash
xcrun notarytool store-credentials rimble-notary --apple-id <Apple ID> --team-id <チームID>
```

```bash
scripts/release.sh build 0.1.3     # バージョン更新・テスト・署名・公証、dmg・更新用 zip・latest.json の作成
scripts/release.sh publish 0.1.3   # コミット・タグ・プッシュ・GitHub Releases に公開（3 ファイル）
```

ドキュメントサイト（`site/`）は、master にプッシュすると Cloudflare Workers Builds が自動で公開します。
