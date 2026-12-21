<div align="center">

<img src="docs/images/banner-zh-TW.svg" width="100%" alt="ya-line：在 Linux 桌面上安裝與執行官方 Windows 版 LINE">

[![授權：MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
[![平台：Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-informational)](#系統需求)
[![顯示：X11，或透過 XWayland 的 Wayland](https://img.shields.io/badge/display-X11%20%7C%20Wayland%20%28XWayland%29-informational)](#桌面環境)
[![執行環境：Wine 11.21，ya-line 的組建](https://img.shields.io/badge/runtime-Wine%2011.21-8b5cf6)](docs/runtime.md)

**[快速開始](#快速開始)** · **[功能](#功能)** · **[運作方式](#運作方式)** · **[桌面環境](#桌面環境)** · **[已知問題](#已知問題與回報問題)** · **[文件](docs/README.md)**

[English](README.md) · **繁體中文** · [日本語](README.ja.md)

</div>

ya-line（yet-another-line）會在 Linux 桌面上安裝官方的 Windows 版 LINE，並透過 Wine 執行，讓它用起來像桌面原生的應用程式：圖示在系統匣裡，通知出現在桌面上，連結與檔案由您自己的程式開啟。整個 ya-line 就是一個 AppImage 檔案，由它的視窗（ya-line 視窗）安裝、啟動、停止與設定 LINE。

在 Ubuntu 22.04 的 GNOME 上執行的真正 LINE，接著是 KDE Plasma、Xfce、i3 與 sway：

https://github.com/user-attachments/assets/bb19dc43-a8f0-4061-b81b-25430e9511fa

> [!IMPORTANT]
> ya-line 是非官方的啟動器，與發行 LINE 的 LY Corporation 沒有關係。它會從 LINE 的伺服器下載 LINE 的官方安裝程式，並安裝在這台電腦上。LY Corporation 不支援以這種方式使用 LINE。安裝 LINE 即表示您同意 LY Corporation 的服務條款。
>
> ya-line 在安裝任何東西之前，都會先顯示這四句話（[docs/notice.md](docs/notice.md)）。它不隨附 LINE 的任何檔案，也不修改 LINE 的任何檔案；LINE 是其所有者的商標。

## 為什麼用 ya-line

LINE 的 Chrome 與 Whale 瀏覽器擴充功能，是在 Linux 上使用 LINE 的官方方式，將於 2027 年 1 月 26 日停止服務。LY Corporation 建議改用的 Windows、Mac、iPad 版與 Android 的子裝置功能，都不是為 Linux 而做。ya-line 則讓官方的 Windows 版 LINE 直接在您的 Linux 桌面上執行，連擴充功能從來沒有的通話也能用。

| | LINE 的 Chrome 擴充功能 | ya-line |
|---|---|---|
| 2027 年 1 月 26 日以後 | 停止服務 | 不受影響：它執行的是 Windows 版 LINE |
| 通話 | 從未支援 | 雙方都聽得到聲音，使用 ya-line 建議的執行環境 |

## 功能

#### 安裝與維持運作

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📦</h3>
<strong>單一 AppImage</strong><br>
<sub>下載一個檔案就能執行；完整版內含執行環境。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🧭</h3>
<strong>安裝導覽</strong><br>
<sub>Doctor 先檢查電腦，再按「下一步」，就從 LINE 的伺服器裝好 LINE。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔄</h3>
<strong>自我更新</strong><br>
<sub>您同意時才更新，並以兩個簽章驗證，前一版保留在旁邊。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🛡️</h3>
<strong>自己的 Wine</strong><br>
<sub>發行版的 Wine 更新不會弄壞它；退回也不必下載。</sub>
</td>
</tr>
</table>

#### 聊天與檔案

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📥</h3>
<strong>拖放檔案</strong><br>
<sub>從檔案管理員直接拖進聊天，任何資料夾都可以。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>📋</h3>
<strong>貼上檔案</strong><br>
<sub>在檔案管理員複製檔案，再貼到聊天裡。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🗂️</h3>
<strong>您的檔案選擇視窗</strong><br>
<sub>LINE 開啟與儲存檔案時，用的是桌面自己的對話框。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔗</h3>
<strong>交給您的應用程式</strong><br>
<sub>連結、檔案和「開啟資料夾」都由您自己的程式開啟。</sub>
</td>
</tr>
</table>

#### 通話與媒體

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>📞</h3>
<strong>通話</strong><br>
<sub>雙方都聽得到聲音，使用 ya-line 建議的執行環境。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>✂️</h3>
<strong>螢幕截圖</strong><br>
<sub>LINE 的截圖工具看得到畫面，在 Wayland 上也一樣，透過桌面的 portal。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🎬</h3>
<strong>影片訊息</strong><br>
<sub>可以播放和傳送，需要 GStreamer 的 libav、ugly 和 bad 外掛。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>😀</h3>
<strong>彩色表情符號</strong><br>
<sub>在建議的執行環境上，使用 Twemoji Mozilla。</sub>
</td>
</tr>
</table>

#### 融入您的桌面

<table>
<tr>
<td width="25%" align="center" valign="top">
<h3>🧩</h3>
<strong>系統匣</strong><br>
<sub>放在面板本身的系統匣，或透過系統匣橋接放進 waybar。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>🔔</h3>
<strong>桌面通知</strong><br>
<sub>只說有新內容送達，不顯示是誰傳的或內容是什麼。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>⌨️</h3>
<strong>中文、日文、韓文輸入</strong><br>
<sub>fcitx5，或透過 XIM 的 ibus，不必另外設定。</sub>
</td>
<td width="25%" align="center" valign="top">
<h3>↔️</h3>
<strong>從邊緣改變大小</strong><br>
<sub>每個邊都能單獨設定；上方保留給移動視窗。</sub>
</td>
</tr>
</table>

<p align="center"><sub>🙈 從不讀取您的訊息 · 🕵️ 發出的請求不會辨識出任何人 · 🧾 報告只會到您自己送去的地方</sub></p>

<p align="center"><sub>🖥️ GNOME · KDE Plasma · Xfce · i3 · sway，更多請見<a href="#桌面環境">桌面環境</a></sub></p>

## 運作方式

<p align="center">
  <img src="docs/images/how-it-works-zh-TW.svg" width="100%" alt="ya-line 的運作方式：AppImage 開啟 ya-line 視窗，由它安裝並啟動官方原版、不做修改的 Windows 版 LINE；執行環境（ya-line 自己的 Wine 組建）執行它；ya-line 再把它接上您桌面的系統匣、通知與檔案">
</p>

ya-line 從 LINE 的伺服器下載官方安裝程式，把 LINE 安裝在它自己的環境裡，由執行環境（ya-line 自己的 Wine 組建）來執行。LINE 執行時，ya-line 在 LINE 的程序之外，把它的圖示放進您的系統匣、把通知送到您的桌面，並讓它的視窗出現在桌面預期的位置。

## 快速開始

1. 從[最新版本](../../releases/latest)**下載** `ya-line-x86_64.AppImage`。網路較慢或按流量計費時，請改用內含執行環境的 `ya-line-full-x86_64.AppImage`。檔名不含版本號，因為更新時會直接取代原本的檔案。想自行建置，請見 [CONTRIBUTING.md](CONTRIBUTING.md)。
2. **加上執行權限：**

   ```bash
   chmod +x ya-line-x86_64.AppImage
   ```

3. **執行：**

   ```bash
   ./ya-line-x86_64.AppImage
   ```

ya-line 視窗會以安裝導覽開啟，介面可以是英文、繁體中文或日文。各頁會顯示 ya-line 找到的情況，而且只問三件事：您是否接受上面那段說明、LINE 可以看到您的哪些資料夾，以及登入時是否啟動 LINE。只要一路按「下一步」，就能完成可用的安裝：執行環境、LINE 需要的字型、從 LINE 伺服器下載的安裝程式，最後是 LINE 本身，每個步驟都會顯示進度。某個步驟失敗時會說明原因，按「重試」就會從那裡繼續。完成後按「啟動 LINE」，再像在 Windows 上一樣登入即可。

<details>
<summary>

## 系統需求

</summary>

- 64 位元 x86 電腦，以及 glibc 2.35 或更新版本的發行版，例如 Ubuntu 22.04 或 Fedora 36 以後的版本。
- X11 的桌面工作階段，或有 XWayland 的 Wayland 工作階段：請見[桌面環境](#桌面環境)。
- 一般桌面安裝都有的東西：AppImage 用來掛載自己的 FUSE、Wine 需要的 X11、FreeType 與 GnuTLS 函式庫、工作階段匯流排（session bus），以及開啟連結用的 `xdg-open`。
- LINE 的部分功能還需要：顯示圖示的系統匣；顯示桌面通知的通知服務；通話用的聲音伺服器；輸入中文、日文或韓文用的 fcitx5，或啟用 XIM 伺服器的 ibus；讓 LINE 的對話框使用桌面的檔案選擇視窗、在 Wayland 上讓截圖工具看得到畫面的桌面 portal（xdg-desktop-portal 與桌面自己的後端）；以及播放影片訊息用的 GStreamer libav 外掛（Debian 與 Ubuntu 為 `gstreamer1.0-libav`，Arch Linux 為 `gst-libav`）。
- 下載需要的磁碟空間與網路連線：執行環境，也就是 ya-line 用來執行 LINE 的 Wine 組建（約 98 MB，完整版 AppImage 已內含）；LINE 的安裝程式（約 78 MB）；您的電腦缺少字型的 LINE 語言所需的字型；以及 LINE 自行下載的通話與媒體外掛（約 255 MB）。

在安裝任何東西之前，ya-line 的 Doctor 會檢查電腦，說明缺少什麼，並提供在您的發行版上安裝它的指令：就在安裝導覽的「您的電腦」頁面，或執行 `ya-line doctor`（[docs/doctor.md](docs/doctor.md) 列出所有檢查項目）。

</details>

<details>
<summary>

## 日常使用

</summary>

- **啟動** LINE：從應用程式選單中的項目、ya-line 視窗中的「啟動」，或 `ya-line start`。關閉 LINE 的視窗會把它隱藏到系統匣，和在 Windows 上一樣；LINE 會繼續執行。
- **顯示**：從系統匣圖示、選單項目、ya-line 視窗中的「顯示」或 `ya-line show` 再次叫出 LINE。**停止**：用 ya-line 視窗中的「停止」或 `ya-line stop`。關閉 ya-line 視窗不會停止任何東西。
- **系統匣**：桌面的面板有系統匣時，LINE 的圖示就放在那裡。面板只顯示 StatusNotifierItem 時（像 waybar），由 ya-line 的系統匣橋接在那裡顯示圖示，選單中有「顯示 LINE」「開啟 ya-line」「結束 LINE」，LINE 有未讀訊息時也會提示。
- **通知**預設是 LINE 自己的彈出視窗。在「通知」設定中可以改用桌面通知，或兩者並用。桌面通知只說有新內容送達，不會說是誰或是什麼，點一下就會顯示 LINE。
- **連結、檔案與資料夾**都在您的桌面上開啟：網頁連結在瀏覽器開啟；LINE 開啟的檔案，例如收到的文件或影片，以該類型的應用程式開啟；LINE 要開啟資料夾時，則在您的檔案管理員開啟。
- **共用資料夾**：LINE 的「桌面」「文件」「下載」「圖片」「影片」就是您自己的資料夾，所以 LINE 存到它的「下載」的檔案就在您的「下載」裡，您也可以從自己的資料夾附加檔案。「檔案」設定可以停止共用其中一個，或把另一個資料夾以磁碟機的形式共用。它們讓 LINE 的對話框保持整齊，但並非安全防護。
- **把檔案放進聊天**：從檔案管理員把檔案拖進聊天，或在那裡複製後貼到聊天裡，任何資料夾都可以。LINE 選擇與儲存檔案的對話框是您桌面的檔案選擇視窗，透過桌面的 portal 開啟；「檔案」設定也可以改回 Wine 自己的對話框。
- **LINE 的截圖工具**看得到您的畫面。在 Wayland 上，它透過桌面的截圖 portal 取得畫面，桌面可能會先問您要不要分享：GNOME 42 每次都會問。
- **設定**：ya-line 視窗右上角的齒輪。「一般」包含視窗的語言、登入時啟動、相容性清單、ya-line 本身的更新，以及 ya-line 如何處理 LINE 的系統匣圖示與視窗；「通知」是新訊息的提示方式；「輸入」「顯示」「檔案」是輸入法、縮放比例、字型與共用資料夾；「執行環境」是執行環境與它的更新；「維護」是修復與診斷報告；「關於」是版本與授權（[docs/launcher.md](docs/launcher.md)）。
- **更新**：LINE 會自行更新，和在 Windows 上一樣。ya-line 保有一份相容性清單，記錄已知可以運作的 LINE 版本，除非在「一般」中關閉，每天會向專案取得一次，請求中不含任何可辨識身分的資訊；您的 LINE 已知無法運作時，它會提出警告並說明該怎麼做。有建議的新執行環境時，「執行環境」設定會連同大小一起提供更新，也可以不必下載就退回前一個。ya-line 也用同樣的方式查詢自己有沒有新版，有的話會在 ya-line 視窗中通知您；只有在您按下「更新」時，才會直接取代原本的 AppImage，並把前一版保留在旁邊（[docs/update.md](docs/update.md)）。

</details>

<details>
<summary>

## 命令列

</summary>

ya-line 的每個指令也都能透過 AppImage 執行；以下的 `ya-line COMMAND` 代表 `./ya-line-x86_64.AppImage COMMAND`。在終端機中進行和安裝導覽相同、預設值也相同的安裝：

```bash
./ya-line-x86_64.AppImage provision --acknowledge   # 接受說明並安裝
./ya-line-x86_64.AppImage start
./ya-line-x86_64.AppImage --help                    # 所有指令
```

其他幾個常用指令：

```bash
ya-line show                       # 顯示 LINE 的視窗
ya-line stop                       # 結束 LINE
ya-line restart                    # 結束 LINE 再重新啟動，讓變更的設定生效
ya-line status                     # LINE 與 ya-line 安裝內容的狀態
ya-line doctor                     # 檢查電腦、安裝內容與 LINE
ya-line config get                 # 所有設定；config set KEY VALUE 可以變更其中一項
ya-line runtime use recommended    # 選擇 ya-line 建議的執行環境
ya-line fonts download twemoji     # 下載彩色表情符號的字型
ya-line report > ya-line-report.txt
ya-line reset repair               # 重新套用 ya-line 的設定
```

每個指令輸出的內容記載於 [docs/records.md](docs/records.md)。

</details>

<details>
<summary>

## 桌面環境

</summary>

ya-line 在 X11 上執行 LINE，在 Wayland 上則透過 XWayland 執行。下表是 ya-line 的測試在各桌面環境自己的 Bench（測試用的獨立桌面工作階段）上，用 ya-line 自己的測試程式 Stand-in 代替 LINE 所驗證的結果（版本、測試與日期請見 [docs/desktops.md](docs/desktops.md)）：

<!-- BEGIN desktops: scripts/desktop-table makes this table from docs/desktops.md -->

| 桌面環境 | 工作階段 | 系統匣 | 桌面通知 | 隱藏陰影框 | 彈出視窗不搶焦點 |
|---|---|---|---|---|---|
| i3 4.23 (X11) | 已驗證 | 原生系統匣或經 ya-line 橋接 | 已驗證 | 已驗證 | 已驗證 |
| sway 1.9 | 已驗證 | 原生系統匣或經 ya-line 橋接 | 已驗證 | 已驗證 | 已驗證 |
| GNOME Shell 42.9, Ubuntu 22.04.5, Ubuntu's session | 已驗證 | 原生系統匣 | 已驗證 | 已驗證 | 已驗證 |
| GNOME Shell 42.9, Ubuntu 22.04.5, GNOME's own session | 尚未驗證 | 無 | 尚未驗證 | 尚未驗證 | 尚未驗證 |
| KDE Plasma 5.24.7 (KWin 5.24.7, Frameworks 5.92), Kubuntu 22.04.5 | 已驗證 | 原生系統匣 | 已驗證 | 已驗證 | 已驗證 |
| Xfce 4.16 (panel 4.16.3, xfwm4 4.16.1), Xubuntu 22.04.5 | 已驗證 | 原生系統匣 | 已驗證 | 已驗證 | 已驗證 |
| Hyprland | 尚未驗證 | 尚未驗證 | 尚未驗證 | 尚未驗證 | 尚未驗證 |

<!-- END desktops -->

- **已驗證**：測試在該桌面環境通過；**尚未驗證**：還沒在該桌面環境測試。
- **工作階段**：ya-line 能啟動、顯示與停止 LINE。**系統匣**：「原生系統匣」表示圖示放在桌面自己的系統匣；「經 ya-line 橋接」表示透過 ya-line 的系統匣橋接，顯示在 StatusNotifierItem 主機上；「無」表示完全沒有系統匣，要從選單項目或 ya-line 視窗叫出 LINE。**桌面通知**：能以桌面通知提示新訊息。**隱藏陰影框**：LINE 畫在視窗四周、會擋住下方視窗點擊的陰影框會被隱藏。**彈出視窗不搶焦點**：LINE 的彈出視窗出現時，您輸入的文字仍會送到您的視窗。
- 搭配真正的 LINE 人工檢查過的：i3 與 sway；Xfce 上的檔案對話框與截圖工具；GNOME 上的截圖工具。KDE Plasma 還沒有。

</details>

<details>
<summary>

## 已知問題與回報問題

</summary>

哪些地方和在 Windows 上不一樣，以及各自的因應方式，都記載在 [docs/known-issues.md](docs/known-issues.md)。最可能遇到的有：

- [通話需要 ya-line 建議的執行環境](docs/known-issues.md#calls-do-not-start-and-emoji-show-in-one-colour-on-another-wine)：在其他 Wine 上無法開始通話，表情符號也只有單色。
- [影片訊息需要 GStreamer 的 libav、ugly 與 bad 外掛](docs/known-issues.md#video-messages-need-gstreamers-libav-ugly-and-bad-plugins)才能播放與傳送；少了它們，你傳送的影片會以檔案的形式送出。
- [在 sway 與 i3 上，請讓合成器規則保持開啟](docs/known-issues.md#windows-under-a-full-screen-main-window-on-sway-and-i3)：關閉時，LINE 的主視窗會進入全螢幕，蓋住它的其他視窗。
- [在 GNOME 上，沒有 AppIndicator 擴充功能就沒有系統匣圖示](docs/known-issues.md#no-tray-icon-on-gnome-without-an-appindicator-extension)。
- [在沒有合成器的 X11 上，LINE 的選單周圍會有黑框](docs/known-issues.md#a-black-frame-around-lines-menus-on-x11-without-a-compositor)。
- [已結束的通話可能仍被當作進行中](docs/known-issues.md#a-call-that-ended-still-counts-as-going-on)，直到 LINE 重新啟動。
- [郵件連結不會開啟](docs/known-issues.md#mail-links-the-application-opens)。

遇到問題時：

1. 先看 Doctor 怎麼說：「您的電腦」頁面，或 `ya-line doctor`。未通過的檢查會說明該怎麼做。ya-line 回報的每個錯誤都有代碼，[docs/error-codes.md](docs/error-codes.md) 說明每個代碼與處理方式；這一頁是 ya-line 從它的代碼清單產生的（`ya-line codes --markdown`）。
2. 有東西壞掉時，「維護」設定中的「修復」會重新套用 ya-line 的設定，「重新安裝」會放回 LINE 的程式檔案，並保留您的登入（[docs/reset.md](docs/reset.md)）。
3. 要回報問題，請產生診斷報告：在「維護」設定中按「產生報告」，再按「複製」或「儲存…」，或執行 `ya-line report > ya-line-report.txt`。報告包含 ya-line、執行環境與 LINE 的版本，您的發行版、桌面、輸入法、縮放比例與顯示卡驅動程式，Doctor 的檢查結果、設定，以及 ya-line 記錄檔的最後幾行。您的家目錄路徑、使用者名稱與電腦名稱會換成 `<home>`、`<user>` 與 `<host>`，報告中也沒有任何 LINE 視窗或訊息的內容（[docs/report.md](docs/report.md)）。ya-line 不會把它傳送到任何地方：請先讀過一遍，再貼到您的問題回報中，並寫下您做了什麼、預期的結果，以及實際發生的狀況。

</details>

<details>
<summary>

## 常見問題

</summary>

- **ya-line 是 LY Corporation 做的嗎？** 不是。它是非官方的啟動器，LY Corporation 不支援以這種方式使用 LINE（見上方的說明）。
- **它會修改 LINE，或替我登入嗎？** 不會。它從 LINE 的伺服器安裝官方的 Windows 版 LINE，原封不動地執行；您在 LINE 自己的視窗裡登入，和在 Windows 上一樣。
- **使用它會影響我的 LINE 帳號嗎？** ya-line 無法保證不會：LY Corporation 不支援以這種方式使用 LINE，ya-line 也無法代替它回答。
- **ya-line 會讀我的訊息嗎？** 不會。它只依 LINE 視窗的種類、數量與狀態判斷，從不讀取標題或畫面內容；它唯一會看的圖片是 LINE 的系統匣圖示，用來判斷有沒有未讀訊息。它的桌面通知也只說有新內容送達（[SECURITY.md](SECURITY.md)）。
- **我的桌面環境能用嗎？** 已在 GNOME、KDE Plasma、Xfce、i3 與 sway 上測試過，請見[桌面環境](#桌面環境)。
- **怎麼更新？** 有新版時 ya-line 會通知您；在您同意時，它會先驗證新版的兩個簽章，再替換自己（[docs/update.md](docs/update.md)）。

</details>

<details>
<summary>

## 移除 ya-line

</summary>

「維護」設定中的「清除」會移除 ya-line 放在電腦上的所有東西：LINE 與它在這台電腦上的資料（包括您的登入）、執行環境、ya-line 下載的字型、它的記錄檔，以及 LINE 的選單項目與登入時啟動。勾選「也移除我的設定」，就連設定也一併移除。LINE 存到共用資料夾裡的東西會保留，例如共用中的「下載」；存在 LINE 自己資料夾裡的則會一併移除。「檔案」設定會顯示哪些資料夾有共用。在終端機中執行時，若 LINE 正在執行，會先停止它：

```bash
./ya-line-x86_64.AppImage reset wipe --settings --stop
```

最後刪除 AppImage 檔案即可；更新過的話，旁邊還有更新時保留的前一版 `.ya-line-x86_64.AppImage.prev`，也一併刪除。

</details>

## 文件

- [說明文件](docs/README.md)：所有文件的索引，分為使用者與貢獻者兩部分。
- [變更記錄](CHANGELOG.md)，以及[如何回報安全性問題](SECURITY.md)。

這份 README 以外的文件都以英文撰寫。

## 參與貢獻

如何建置 ya-line、執行檢查與參與開發，請見 [CONTRIBUTING.md](CONTRIBUTING.md)。設計記錄在 [CONTEXT.md](CONTEXT.md)（專案用語）、[docs/adr/](docs/adr/)（設計決策）、以及 [docs/research/](docs/research/)（Wine 與桌面整合的背景研究，附出處）。

## 授權

MIT，見 [LICENSE](LICENSE)。ya-line 對 Wine 的修改（[packaging/runtime/patches/](packaging/runtime/patches/)）採用 Wine 的授權：LGPL 2.1 或更新版本。AppImage 內附的其他元件各自採用自己的授權，列在 ya-line 的「關於」設定中；每次發佈都會在 AppImage 旁邊附上這些元件全部的原始碼，檔名是 `ya-line-sources.tar`。
