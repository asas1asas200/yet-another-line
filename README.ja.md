<div align="center">

<img src="docs/images/banner-ja.svg" width="100%" alt="ya-line：公式の Windows 版 LINE を Linux デスクトップで">

[![ライセンス：MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
[![プラットフォーム：Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-informational)](#必要なもの)
[![ディスプレイ：X11、または XWayland 経由の Wayland](https://img.shields.io/badge/display-X11%20%7C%20Wayland%20%28XWayland%29-informational)](#デスクトップ)
[![ランタイム：Wine 11.21、ya-line のビルド](https://img.shields.io/badge/runtime-Wine%2011.21-8b5cf6)](docs/runtime.md)

**[クイックスタート](#クイックスタート)** · **[特長](#特長)** · **[しくみ](#しくみ)** · **[デスクトップ](#デスクトップ)** · **[既知の問題](#既知の問題と不具合の報告)** · **[ドキュメント](docs/README.md)**

[English](README.md) · [繁體中文](README.zh-TW.md) · **日本語**

</div>

ya-line（yet-another-line）は、公式の Windows 版 LINE を Linux デスクトップにインストールし、Wine で動かします。LINE はデスクトップのほかのアプリケーションと同じようにふるまいます。アイコンはトレイに、通知はデスクトップに表示され、リンクやファイルはお使いのプログラムで開きます。ya-line は 1 つの AppImage で、そのウィンドウ（ya-line ウィンドウ）で LINE のインストール、起動、停止、設定を行います。

Ubuntu 22.04 の GNOME で動く本物の LINE と、KDE Plasma、Xfce、i3、sway での様子：

https://github.com/user-attachments/assets/bb19dc43-a8f0-4061-b81b-25430e9511fa

> [!IMPORTANT]
> ya-line は非公式のランチャーで、LINE を提供する LINEヤフー株式会社とは関係ありません。LINE の公式インストーラーを LINE のサーバーからダウンロードし、このコンピューターにインストールします。LINEヤフー株式会社は、この方法での LINE の利用をサポートしていません。LINE をインストールすると、LINEヤフー株式会社の利用規約に同意したことになります。
>
> ya-line は、何かをインストールする前に、この 4 つの文を表示します（[docs/notice.md](docs/notice.md)）。ya-line は LINE のファイルを同梱せず、変更もしません。LINE はその所有者の商標です。

## なぜ ya-line か

Linux で LINE を使う公式の方法である Chrome 版と Whale 版の拡張機能は、2027 年 1 月 26 日に提供を終了します。LINEヤフー株式会社が代わりに案内している Windows 版、Mac 版、iPad 版のアプリと Android 版の「サブ端末」機能は、どれも Linux 向けではありません。ya-line は公式の Windows 版 LINE をお使いの Linux デスクトップで動かします。拡張機能にはなかった通話も使えます。

| | Chrome 版 LINE（拡張機能） | ya-line |
|---|---|---|
| 2027 年 1 月 26 日以降 | 提供終了 | 影響なし：Windows 版 LINE を動かします |
| 通話 | 非対応 | 双方向に音声が届きます。ya-line の推奨ランタイムで |

## 特長

#### インストールと保守

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📦</h3>
<strong>AppImage 1 つで完結</strong><br>
<sub>ファイルを 1 つダウンロードして実行するだけ。完全版はランタイムを内蔵。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🧭</h3>
<strong>インストールガイド</strong><br>
<sub>Doctor がコンピューターを確認し、あとは「次へ」で LINE のサーバーから LINE をインストール。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔄</h3>
<strong>自分で更新</strong><br>
<sub>同意したときだけ。2 つの署名で確かめ、前の版は隣に残します。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🛡️</h3>
<strong>専用の Wine</strong><br>
<sub>ディストリビューションの Wine 更新で壊れず、戻すときもダウンロード不要。</sub>
</td>
</tr>
</table>

#### チャットとファイル

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📥</h3>
<strong>ドラッグ＆ドロップ</strong><br>
<sub>ファイル マネージャーからチャットへ直接。どのフォルダーからでも。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>📋</h3>
<strong>ファイルを貼り付け</strong><br>
<sub>ファイル マネージャーでコピーして、チャットに貼り付け。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🗂️</h3>
<strong>デスクトップのファイル選択</strong><br>
<sub>LINE の「開く」「保存」のダイアログが、デスクトップ自身のものに。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔗</h3>
<strong>お使いのアプリで開く</strong><br>
<sub>リンク、ファイル、「フォルダーを開く」をお使いのアプリで。</sub>
</td>
</tr>
</table>

#### 通話とメディア

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📞</h3>
<strong>通話</strong><br>
<sub>双方向に音声が届きます。ya-line の推奨ランタイムで。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>✂️</h3>
<strong>スクリーンショット</strong><br>
<sub>LINE のスクリーンショット機能に画面が映ります。Wayland でも、デスクトップのポータル経由で。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🎬</h3>
<strong>動画メッセージ</strong><br>
<sub>再生も送信も。GStreamer の libav・ugly・bad プラグインを使います。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>😀</h3>
<strong>カラー絵文字</strong><br>
<sub>推奨ランタイムで Twemoji Mozilla を使います。</sub>
</td>
</tr>
</table>

#### デスクトップとの連携

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>🧩</h3>
<strong>トレイ</strong><br>
<sub>パネルのトレイに、または トレイ ブリッジで waybar に。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔔</h3>
<strong>デスクトップ通知</strong><br>
<sub>何かが届いたことだけを伝え、送り主や内容は出しません。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>⌨️</h3>
<strong>日本語・中国語・韓国語の入力</strong><br>
<sub>fcitx5、または XIM 経由の ibus。設定は不要。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>↔️</h3>
<strong>端からサイズ変更</strong><br>
<sub>辺ごとに設定でき、上端はウィンドウの移動用に残します。</sub>
</td>
</tr>
</table>

<p align="center"><sub>🙈 メッセージを読みません · 🕵️ 送る要求は誰も特定しません · 🧾 レポートはあなたが送る先にだけ</sub></p>

<p align="center"><sub>🖥️ GNOME · KDE Plasma · Xfce · i3 · sway など。詳しくは<a href="#デスクトップ">デスクトップ</a></sub></p>

## しくみ

<p align="center">
  <img src="docs/images/how-it-works-ja.svg" width="100%" alt="ya-line のしくみ：AppImage が ya-line ウィンドウを開き、そこから公式のまま変更のない Windows 版 LINE をインストールして起動します。ランタイム（ya-line 独自の Wine のビルド）がそれを動かし、ya-line がデスクトップのトレイ、通知、ファイルと連携させます">
</p>

ya-line は LINE のサーバーから公式インストーラーをダウンロードし、LINE を独自の環境にインストールして、ランタイム（ya-line 独自の Wine のビルド）で動かします。LINE の動作中、ya-line は LINE のプロセスの外側から、アイコンをトレイに、通知をデスクトップに出し、ウィンドウをデスクトップが期待する位置に置きます。

## クイックスタート

1. [最新のリリース](../../releases/latest)から `ya-line-x86_64.AppImage` を**ダウンロード**します。回線が遅いときや従量制の回線では、ランタイムを内蔵した `ya-line-full-x86_64.AppImage` を使ってください。更新するとファイルがその場で置き換わるので、ファイル名にバージョンは入っていません。自分でビルドするには [CONTRIBUTING.md](CONTRIBUTING.md) を参照してください。
2. **実行できるようにします：**

   ```bash
   chmod +x ya-line-x86_64.AppImage
   ```

3. **実行します：**

   ```bash
   ./ya-line-x86_64.AppImage
   ```

ya-line ウィンドウがインストールガイドを開きます。表示は英語、繁体字中国語、日本語のいずれかです。各ページには ya-line が見つけたことが表示され、尋ねるのは 3 つだけです。上のお知らせに同意するか、LINE にどのフォルダーを見せるか、ログイン時に LINE を起動するか、です。あとは「次へ」を押していくだけで、使える状態までインストールされます。ランタイム、LINE に必要なフォント、LINE のサーバーからの LINE のインストーラー、そして LINE 本体の順で、各手順の進み具合が表示されます。失敗した手順はその理由を示し、「再試行」でそこから続けられます。終わったら「LINE を起動」を押し、Windows と同じようにログインしてください。

<details>
<summary>

## 必要なもの

</summary>

- 64 ビットの x86 コンピューターと、glibc 2.35 以降のディストリビューション（Ubuntu 22.04 や Fedora 36 以降など）。
- X11 のデスクトップ セッション、または XWayland のある Wayland セッション。[デスクトップ](#デスクトップ)を参照してください。
- 通常のデスクトップのインストールに含まれるもの：AppImage が自身をマウントするのに使う FUSE、Wine に必要な X11、FreeType、GnuTLS のライブラリ、セッションバス、リンクを開くための `xdg-open`。
- LINE の一部の機能に必要なもの：アイコンを表示するトレイ、デスクトップ通知のための通知サービス、通話のためのサウンドサーバー、日本語・中国語・韓国語を入力するための fcitx5 または XIM サーバーを有効にした ibus、LINE のダイアログでデスクトップのファイル選択画面を使い、Wayland でスクリーンショット機能に画面を映すためのデスクトップのポータル（xdg-desktop-portal とデスクトップ自身のバックエンド）、動画メッセージを再生するための GStreamer の libav プラグイン（Debian と Ubuntu では `gstreamer1.0-libav`、Arch Linux では `gst-libav`）。
- ダウンロードのためのディスク容量とネットワーク接続：ランタイム、つまり ya-line が LINE を動かす Wine のビルド（約 98 MB、フル版の AppImage は内蔵）、LINE のインストーラー（約 78 MB）、コンピューターにフォントがない LINE の言語のフォント、そして LINE が自分でダウンロードする通話とメディアのプラグイン（約 255 MB）。

ya-line の Doctor は、何かをインストールする前にコンピューターを確認し、足りないものと、お使いのディストリビューションでそれをインストールするコマンドを示します。インストールガイドの「お使いのコンピューター」ページか、`ya-line doctor` で確認できます（すべての確認項目は [docs/doctor.md](docs/doctor.md) にあります）。

</details>

<details>
<summary>

## 日々の使い方

</summary>

- **起動**：アプリケーション メニューの項目、ya-line ウィンドウの「起動」、または `ya-line start` で LINE を起動します。LINE のウィンドウを閉じると、Windows と同じようにトレイに隠れ、LINE は動き続けます。
- **表示**：トレイ アイコン、メニューの項目、ya-line ウィンドウの「表示」、または `ya-line show` でもう一度表示します。**停止**：ya-line ウィンドウの「停止」か `ya-line stop` で停止します。ya-line ウィンドウを閉じても、何も停止しません。
- **トレイ**：デスクトップのパネルにトレイがあれば、LINE のアイコンはそこに表示されます。waybar のように StatusNotifierItem しか表示しないパネルでは、ya-line のトレイ ブリッジがアイコンを表示します。そのメニューには「LINE を表示」「ya-line を開く」「LINE を終了」があり、LINE に未読メッセージがある間は注意を促します。
- **通知**は、LINE 自身のポップアップです。「通知」の設定で、代わりにデスクトップ通知にすることも、両方にすることもできます。デスクトップ通知は何かが届いたことだけを伝え、誰からか、何かは伝えません。クリックすると LINE が表示されます。
- **リンク、ファイル、フォルダー**はデスクトップで開きます。Web のリンクはブラウザーで、LINE が開くファイル（受け取った文書や動画など）はその種類のアプリケーションで開きます。LINE がフォルダーを開くときは、ファイル マネージャーで開きます。
- **共有フォルダー**：LINE の「デスクトップ」「ドキュメント」「ダウンロード」「ピクチャ」「ビデオ」は、あなた自身のフォルダーです。LINE が自分の「ダウンロード」に保存したファイルはあなたの「ダウンロード」にあり、ファイルを添付するときもあなたのフォルダーから選べます。「ファイル」の設定で、どれかの共有をやめたり、別のフォルダーをドライブとして共有したりできます。共有フォルダーは LINE のダイアログを整理するためのもので、保護ではありません。
- **チャットへのファイル**：ファイル マネージャーからファイルをチャットにドラッグするか、そこでコピーしてチャットに貼り付けます。どのフォルダーからでもかまいません。LINE のファイルを選ぶ・保存するダイアログは、デスクトップのポータルを通したデスクトップ自身のファイル選択画面です。「ファイル」の設定で Wine のダイアログに戻すこともできます。
- **LINE のスクリーンショット機能**には画面が映ります。Wayland では、デスクトップのスクリーンショット用ポータルを通して画面を取得します。その前に共有してよいか聞かれることがあり、GNOME 42 では毎回聞かれます。
- **設定**：ya-line ウィンドウの歯車から開きます。「一般」にはウィンドウの言語、ログイン時の起動、互換性リスト、ya-line 自身の更新、LINE のトレイ アイコンとウィンドウの扱い、「通知」には新着メッセージの知らせ方、「入力」「表示」「ファイル」には入力メソッド、表示倍率、フォント、共有フォルダー、「ランタイム」にはランタイムとその更新、「メンテナンス」には修復と診断レポート、「情報」にはバージョンとライセンスがあります（[docs/launcher.md](docs/launcher.md)）。
- **更新**：LINE は Windows と同じように自分で更新します。ya-line は動作が確認された LINE のバージョンを記した互換性リストを持ち、「一般」でオフにしない限り 1 日に 1 回プロジェクトから取得します。その要求には誰かを特定できる情報は含まれません。お使いの LINE が動かないとわかっているときは警告し、どうすればよいかを示します。新しいランタイムが推奨されると、「ランタイム」の設定がそのサイズとともに更新を案内し、ダウンロードせずに前のランタイムに戻すこともできます。ya-line 自身の新しいリリースも同じように確認し、ya-line ウィンドウで知らせます。「更新」を押したときだけ AppImage をその場で置き換え、前の版を隣に残します（[docs/update.md](docs/update.md)）。

</details>

<details>
<summary>

## コマンドライン

</summary>

ya-line のコマンドはすべて AppImage からも実行できます。以下の `ya-line COMMAND` は `./ya-line-x86_64.AppImage COMMAND` のことです。インストールガイドと同じインストールを、同じ既定値でシェルから行うには：

```bash
./ya-line-x86_64.AppImage provision --acknowledge   # お知らせに同意してインストール
./ya-line-x86_64.AppImage start
./ya-line-x86_64.AppImage --help                    # すべてのコマンド
```

ほかのコマンドの例：

```bash
ya-line show                       # LINE のウィンドウを表示
ya-line stop                       # LINE を終了
ya-line restart                    # LINE を終了して起動し直し、変更した設定を反映
ya-line status                     # LINE と ya-line がインストールしたものの状態
ya-line doctor                     # コンピューター、インストール、LINE を確認
ya-line config get                 # すべての設定。config set KEY VALUE で 1 つを変更
ya-line runtime use recommended    # ya-line が推奨するランタイムを選ぶ
ya-line fonts download twemoji     # カラー絵文字のフォントをダウンロード
ya-line report > ya-line-report.txt
ya-line reset repair               # ya-line の設定をもう一度適用
```

各コマンドが出力する内容は [docs/records.md](docs/records.md) にあります。

</details>

<details>
<summary>

## デスクトップ

</summary>

ya-line は LINE を X11 で、Wayland では XWayland 経由で動かします。下の表は、ya-line のテストが各デスクトップ専用の Bench（テスト用の独立したデスクトップ セッション）で、LINE の代わりに ya-line 自身のテスト用プログラムである Stand-in を使って確認した結果です（バージョン、テスト、日付は [docs/desktops.md](docs/desktops.md) にあります）。

<!-- BEGIN desktops: scripts/desktop-table makes this table from docs/desktops.md -->

| デスクトップ | セッション | トレイ | デスクトップ通知 | 影の枠を隠す | ポップアップがフォーカスを奪わない |
|---|---|---|---|---|---|
| i3 4.23 (X11) | 確認済み | デスクトップのトレイまたは ya-line のブリッジ経由 | 確認済み | 確認済み | 確認済み |
| sway 1.9 | 確認済み | デスクトップのトレイまたは ya-line のブリッジ経由 | 確認済み | 確認済み | 確認済み |
| GNOME Shell 42.9, Ubuntu 22.04.5, Ubuntu's session | 確認済み | デスクトップのトレイ | 確認済み | 確認済み | 確認済み |
| GNOME Shell 42.9, Ubuntu 22.04.5, GNOME's own session | 未確認 | なし | 未確認 | 未確認 | 未確認 |
| KDE Plasma 5.24.7 (KWin 5.24.7, Frameworks 5.92), Kubuntu 22.04.5 | 確認済み | デスクトップのトレイ | 確認済み | 確認済み | 確認済み |
| Xfce 4.16 (panel 4.16.3, xfwm4 4.16.1), Xubuntu 22.04.5 | 確認済み | デスクトップのトレイ | 確認済み | 確認済み | 確認済み |
| Hyprland | 未確認 | 未確認 | 未確認 | 未確認 | 未確認 |

<!-- END desktops -->

- **確認済み**：そのデスクトップでテストに合格しました。**未確認**：そのデスクトップではまだテストしていません。
- **セッション**：ya-line が LINE を起動、表示、停止できます。**トレイ**：「デスクトップのトレイ」はデスクトップ自身のトレイに、「ya-line のブリッジ経由」は ya-line のトレイ ブリッジを通して StatusNotifierItem のホストにアイコンが表示されることを示します。「なし」はトレイがまったくないことを示し、LINE はメニューの項目か ya-line ウィンドウから表示します。**デスクトップ通知**：デスクトップ通知で知らせられます。**影の枠を隠す**：LINE がウィンドウの周りに描き、下のウィンドウへのクリックを妨げる影の枠が隠されます。**ポップアップがフォーカスを奪わない**：LINE のポップアップが出ている間も、入力した文字はあなたのウィンドウに届きます。
- 実際の LINE で手作業で確認したもの：i3 と sway。Xfce ではファイルダイアログとスクリーンショット機能、GNOME ではスクリーンショット機能。KDE Plasma はまだです。

</details>

<details>
<summary>

## 既知の問題と不具合の報告

</summary>

Windows と同じようには動かないことと、それぞれの対処法は [docs/known-issues.md](docs/known-issues.md) にあります。特に出会いやすいもの：

- [通話には ya-line の推奨ランタイムが必要です](docs/known-issues.md#calls-do-not-start-and-emoji-show-in-one-colour-on-another-wine)。ほかの Wine では通話が始まらず、絵文字も単色になります。
- [動画メッセージの再生と送信には GStreamer の libav、ugly、bad プラグインが必要です](docs/known-issues.md#video-messages-need-gstreamers-libav-ugly-and-bad-plugins)。これらがないと、送った動画はファイルとして送られます。
- [sway と i3 では、コンポジター ルールをオンのままにしてください](docs/known-issues.md#windows-under-a-full-screen-main-window-on-sway-and-i3)。オフにすると、LINE のメイン ウィンドウが全画面になり、ほかのウィンドウを隠します。
- [GNOME では、AppIndicator 拡張機能がないとトレイ アイコンが表示されません](docs/known-issues.md#no-tray-icon-on-gnome-without-an-appindicator-extension)。
- [コンポジターのない X11 では、LINE のメニューの周りに黒い枠が出ます](docs/known-issues.md#a-black-frame-around-lines-menus-on-x11-without-a-compositor)。
- [終わった通話が、LINE を起動し直すまで続いているものとして扱われることがあります](docs/known-issues.md#a-call-that-ended-still-counts-as-going-on)。
- [メールのリンクは開きません](docs/known-issues.md#mail-links-the-application-opens)。

困ったときは：

1. まず Doctor の結果を見てください。「お使いのコンピューター」ページか `ya-line doctor` です。不合格の項目には、どうすればよいかが書かれています。ya-line が報告するエラーにはすべてコードがあり、[docs/error-codes.md](docs/error-codes.md) がコードごとの意味と対処法を説明しています。このページは ya-line がコードの一覧から生成しています（`ya-line codes --markdown`）。
2. 何かが壊れたときは、「メンテナンス」の設定の「修復」が ya-line の設定をもう一度適用し、「再インストール」がログインを残したまま LINE のプログラムを入れ直します（[docs/reset.md](docs/reset.md)）。
3. 不具合を報告するときは、診断レポートを作成してください。「メンテナンス」の設定で「レポートを作成」を押し、「コピー」か「保存…」を使うか、`ya-line report > ya-line-report.txt` を実行します。レポートには、ya-line、ランタイム、LINE のバージョン、お使いのディストリビューション、デスクトップ、入力メソッド、表示倍率、グラフィックス ドライバー、Doctor の結果、設定、ya-line のログの最後の数行が入ります。ホームフォルダーのパス、ユーザー名、コンピューター名は `<home>`、`<user>`、`<host>` に置き換えられ、LINE のウィンドウやメッセージの内容は一切含まれません（[docs/report.md](docs/report.md)）。ya-line はレポートをどこにも送りません。読んで確認してから、何をしたか、何を期待したか、実際に何が起きたかと一緒に報告に貼り付けてください。

</details>

<details>
<summary>

## よくある質問

</summary>

- **ya-line は LINEヤフー株式会社が作ったものですか？** いいえ。非公式のランチャーで、LINEヤフー株式会社はこの方法での LINE の利用をサポートしていません（上の注意を参照）。
- **LINE を変更したり、代わりにログインしたりしますか？** いいえ。公式の Windows 版 LINE を LINE のサーバーからインストールし、変更せずに動かします。ログインは Windows と同じように LINE 自身のウィンドウで行います。
- **使うと LINE のアカウントに影響しますか？** 影響しないとは約束できません。LINEヤフー株式会社はこの方法での LINE の利用をサポートしておらず、ya-line は同社に代わって答えられません。
- **ya-line はメッセージを読みますか？** いいえ。LINE のウィンドウを種類・数・状態だけで判断し、タイトルや表示内容は読みません。見る画像は、未読の有無を知るための LINE のトレイ アイコンだけです。デスクトップ通知も、何かが届いたことしか伝えません（[SECURITY.md](SECURITY.md)）。
- **自分のデスクトップで動きますか？** GNOME、KDE Plasma、Xfce、i3、sway でテストしています。[デスクトップ](#デスクトップ)を参照してください。
- **更新はどうしますか？** 新しいリリースが出ると ya-line が知らせ、同意したときだけ、リリースの 2 つの署名を確かめてから自分自身を置き換えます（[docs/update.md](docs/update.md)）。

</details>

<details>
<summary>

## ya-line の削除

</summary>

「メンテナンス」の設定の「消去」は、ya-line がコンピューターに置いたものをすべて削除します。LINE とこのコンピューター上のそのデータ（ログイン情報を含む）、ランタイム、ya-line がダウンロードしたフォント、ログ、LINE のメニュー項目とログイン時の起動です。「設定も削除する」にチェックを入れると、設定も削除します。LINE が共有フォルダーに保存したもの（共有している「ダウンロード」の中身など）は残りますが、LINE が自分のフォルダーに保存したものは削除されます。どのフォルダーを共有しているかは「ファイル」の設定で確認できます。シェルから行うには（LINE が動いていれば先に停止します）：

```bash
./ya-line-x86_64.AppImage reset wipe --settings --stop
```

最後に AppImage を削除してください。更新したことがあれば、更新時に残した前の版 `.ya-line-x86_64.AppImage.prev` も隣にあるので、一緒に削除してください。

</details>

## ドキュメント

- [ドキュメント](docs/README.md)：利用者向けと開発者向けに分けた、すべての文書の一覧です。
- [変更履歴](CHANGELOG.md)と、[セキュリティ上の問題の報告方法](SECURITY.md)。

この README 以外の文書は英語で書かれています。

## 開発への参加

ya-line のビルド、チェックの実行、開発への参加のしかたは [CONTRIBUTING.md](CONTRIBUTING.md) にあります。設計は [CONTEXT.md](CONTEXT.md)（プロジェクトの用語集）、[docs/adr/](docs/adr/)（設計上の決定）、[docs/research/](docs/research/)（Wine とデスクトップ統合についての出典つきの調査）にまとめられています。

## ライセンス

MIT です。[LICENSE](LICENSE) を参照してください。ya-line による Wine への変更（[packaging/runtime/patches/](packaging/runtime/patches/)）は Wine のライセンス、LGPL 2.1 以降に従います。AppImage に含まれるほかのコンポーネントにはそれぞれのライセンスがあり、ya-line の「情報」の設定に一覧があります。各リリースでは、それらすべてのソースコードを AppImage と並べて `ya-line-sources.tar` として提供します。
