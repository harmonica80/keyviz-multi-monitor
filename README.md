# Keyviz 鍵盤按鍵顯示器與螢幕繪圖

這是基於 [mulaRahul/keyviz](https://github.com/mulaRahul/keyviz) 修改的 Windows 版本，適合教學、簡報、錄影與直播展示使用。此版本加強了多螢幕支援、繁體中文介面、滑鼠醒目提示，以及可直接在螢幕上標註的繪圖工具。

This is a customized Windows build based on [mulaRahul/keyviz](https://github.com/mulaRahul/keyviz). It is designed for tutorials, presentations, screen recording, and live teaching workflows, with multi-monitor support, Traditional Chinese UI, cursor highlighting, and on-screen drawing tools.

## 下載最新正式版（v1.0.71）

**[下載 Keyviz Windows 免安裝版（keyviz-portable.exe）](https://github.com/harmonica80/keyviz-multi-monitor/releases/latest/download/keyviz-portable.exe)**

目前最新正式版為 **v1.0.71**（Claude 修正版）。上方連結直接下載 EXE，不必登入 GitHub，也不必從 Actions 下載測試產物。

**macOS 版**：到 [Releases 頁面](https://github.com/harmonica80/keyviz-multi-monitor/releases/latest) 下載 `Keyviz_1.0.71_mac-apple-silicon.dmg`（M 系列晶片）或 `Keyviz_1.0.71_mac-intel.dmg`（Intel）。需在「系統設定 → 隱私權與安全性」授予螢幕錄製、輸入監控、輔助使用權限，設定視窗的「Mac 權限」分頁有說明與連結。

**瀏覽器擴充功能**：[Chrome](https://chromewebstore.google.com/detail/keyviz-%E9%8D%B5%E7%9B%A4%E6%8C%89%E9%8D%B5%E9%A1%AF%E7%A4%BA%E5%99%A8%E8%88%87%E8%9E%A2%E5%B9%95%E7%B9%AA%E5%9C%96/iipmglaomlchnjeadhhpoaapgnhdfgec)、[Firefox](https://addons.mozilla.org/zh-TW/firefox/addon/keyviz-%E9%8D%B5%E7%9B%A4%E6%8C%89%E9%8D%B5%E9%A1%AF%E7%A4%BA%E5%99%A8%E8%88%87%E8%9E%A2%E5%B9%95%E7%B9%AA%E5%9C%96/)，[功能說明](#瀏覽器擴充功能chromefirefox)。

**v1.0.71** 更新內容：
- 「截圖與釘選」加入快速鍵：和其他繪圖工具一起依工具列順序使用 `1`～`0`、`-`、`=`（共 12 個，分配給前 12 個顯示中的工具，不含游標、文字、放大鏡）。
- 修正 macOS 在截圖、輸入文字或環形選單中按 Esc，會連同繪圖模式一起結束的問題。

**v1.0.70** 更新內容（含 v1.0.67～v1.0.69）：
- 新增多國語言：English、繁體中文、简体中文、日本語、한국어，預設跟隨系統語言，可按設定視窗左下角的地球圖示切換。
- 繪圖工具快速鍵：選了繪圖工具後，按 `1`～`0`、`-`、`=` 依工具列順序切換工具，按 `T` 切換到文字工具；主鍵盤與數字鍵盤都可用。
- 工具操作提示：選擇工具時，工具列旁會顯示簡短操作說明，可在「設定 → 繪圖工具列」開關。

**v1.0.66** 更新內容：
- 新增局部放大鏡（圓形／圓角矩形，Windows 與 macOS）：啟用放大鏡後，工具列下方可即時切換「全螢幕／圓形／圓角矩形」；淺灰邊框＋微陰影，倍率標籤調整後顯示 3 秒；Windows 放大區域內不顯示滑鼠醒目圓環。
- 序號工具的游標改為與其他繪圖工具相同的十字；框選物件工具可直接用滾輪縮放物件。
- Windows 全螢幕放大時，滑鼠在工具列上不再平移畫面，可正常選按。
- Windows 與 macOS 的 JSON 檔、瀏覽器擴充功能可互相開啟。

**v1.0.65** 更新內容：
- 繪圖工具列記住上次的方向與上／下邊（橫式），下次開啟維持原樣（Windows、macOS）。

**v1.0.64** 更新內容（含 macOS 版）：
- 新增 macOS 版（繪圖、放大鏡、圓形選單、按鍵顯示、游標醒目圈）。
- Windows：修正雙向箭頭與折線箭頭的尖端被粗線圓頭凸出的問題。

**v1.0.63** 更新內容（含 v1.0.60～v1.0.62）：
- 截圖會把截取的影像存成儲存資料夾中的 `capture_history_01.webp`、`02`…（含「存成 JSON」；張數可在設定調整，預設 10），位置記錄在單一 `capture_history.json`。
- 框選畫面按 `,` / `.` 瀏覽歷史截圖，影像回到原截取位置，滑鼠移上去可釘選或複製；按 R 重複上一次範圍，再按往前推。
- 截圖說明文字改放在工具列所在螢幕的角落，不會被兩個螢幕切開。
- 結束 Keyviz 時可選擇是否清除歷史截圖記錄與圖檔；儲存 PNG／JSON 的提醒對話框可勾選「不再顯示」，兩者都可在設定中改回。

**v1.0.59** 更新內容（含 v1.0.55～v1.0.58）：
- 箭頭新增雙邊、圓點、折線箭頭與實線／虛線；線條新增測量線條與虛線；矩形、圓形可選實線／虛線。
- 新增直尺（公釐／公分／公吋）與量角器，背景可選透明或不透明白色。
- 截圖範圍涵蓋所有螢幕；按 R 重複上一次範圍，繼續按 R 往前推回歷史範圍（次數可在設定調整，預設 10）；修正截圖後工作列無法點按。
- 釘選便利貼新增「關閉全部」圖示。

**v1.0.54** 更新內容：
- 系統匣右鍵選單：「停止顯示鍵盤按鍵／顯示鍵盤按鍵」與「停止游標醒目效果／顯示游標醒目效果」依狀態自動切換，「設定」改為「開啟設定視窗」。
- 設定視窗：色塊縮小為 1/4；「繪圖工具主題」「自訂繪圖工具」各自獨立成區塊；鍵盤按鍵樣式／外觀的項目加入可收合箭頭（一次只展開一個）。
- 繪圖主題「深海藍」改為較亮的「寶藍色」，與石墨黑更好區分。

**v1.0.53** 更新內容（含 v1.0.51、v1.0.52）：
- 序號文字改為**單一循環按鈕**（橫跨整個工具列寬度）：123 → ABC → 羅馬數字大寫（I、II、III…）→ 回到 123。
- 文字外框色塊預設黑色、框線加深。
- 修正循環按鈕切換後，畫面上的序號未跟著改變的問題。

**v1.0.50** 更新內容（含 v1.0.49）：
- 序號標記可選**數字 123 或字母 ABC**（與圓形／圓角矩形樣式可搭配，設定會保存）。
- 新增**馬賽克工具**：拖曳矩形把畫面做成馬賽克，可選取、移動、縮放，寬度滑桿控制方塊大小；圓形選單的框選扇區拆成「框選」與「馬賽克」兩格。
- 序號選項列高度縮減為 1/2，123／ABC 文字平常即可看見。

**v1.0.48** 更新內容：
- 按 F8 重新進入繪圖模式時，**還原上次離開時使用的工具**（例如矩形），不再固定回到畫筆（程式重新啟動後回到畫筆）。

**v1.0.47** 更新內容：
- 工具列圖示預設大小改為 **2/3**（已自行選過其他大小者維持原設定）。

**v1.0.46** 更新內容：
- 工具列的四個顏色色塊會隨「圖示大小」（2/3、1/2）一起縮放。

**v1.0.45** 更新內容（含 v1.0.43、v1.0.44）：
- 工具列預設位置新增**上方、下方**（橫式，置中貼邊）。
- **序號標記**可切換為圓角矩形（選取序號工具時，在顏色區上方切換）。
- **文字外框**：選取文字工具時勾選「外框」，預設黑色細外框，可改色（黑、白、黃、紅、藍、綠）。

**v1.0.42** 更新內容（含 v1.0.37～v1.0.41）：
- 新增**截圖並釘選**（工具列剪刀＋圖釘，圓形選單也有）：框選螢幕範圍後可釘選成便利貼（滾輪縮放、拖曳移動）、儲存影像、複製影像，或存成 JSON。
- 工具列可適應小螢幕與大字體：拖到螢幕上下緣變**橫式**、左右緣變直式、中間自由擺放；設定可將單一圖示縮成 2/3 或 1/2；長度超過螢幕 3/4 時，多出的工具收進「…」。
- 修正偶爾無法加入繪圖物件（自我修復）、直式工具列下方空白。

**v1.0.36** 更新內容（含 v1.0.34、v1.0.35）：
- 螢幕放大鏡改為**即時放大**：影片會繼續播放；放大時可以直接用繪圖工具標註，游標工具時可以照常操作電腦（Ctrl+滾輪縮放）。畫面預設在滑鼠靠近邊緣時才平滑移動，可在設定中改為隨滑鼠移動。
- 存成 PNG／JSON 時，自動擷取有繪圖的螢幕；多個螢幕都有繪圖時，會詢問是否全部擷取（每個螢幕各存一個檔案）。存檔時不再擷取滑鼠的圓形外框。
- 設定頁：點色塊會先出現 12 種預設顏色，「自訂…」才開啟完整選色器；放大鏡加入「自訂繪圖工具」清單，可排序或隱藏；移除「滑鼠移入編輯物件」區塊。
- 修正：開啟 JSON 時，工具列周圍露出即時桌布；開啟 JSON 後按還原，會還原到開檔前的物件。

**v1.0.33** 更新內容：
- 新增**螢幕放大鏡**（類似 ZoomIt）：按 **F6** 或工具列的放大鏡按鈕，以滑鼠位置為中心放大；滾輪往前放大、往後縮小（1～8 倍），移動滑鼠查看其他位置；再按 F6、Esc 或右鍵離開。不必先開繪圖工具列也能使用，快速鍵可在設定中更改。
- 工具列顏色改為**四色**，可在設定 →「繪圖工具列」→「工具列顏色」自訂。
- 選取物件時，工具列的勾勾會自動移到該物件的顏色（不在四色中則不勾選）。
- 修正工具列底部按鈕被截斷的問題（高度上限改為所在螢幕高度）。

**v1.0.32** 更新內容：
- 修正繪圖中 Ctrl+Z 還原／Ctrl+Shift+Z 重做偶爾失效的問題（與 F7/ESC 同樣改用直接讀取鍵盤狀態的備援偵測）。

**v1.0.31** 更新內容（含 v1.0.29、v1.0.30）：
- 新增「存成 PNG／存成 JSON／開啟 JSON」：PNG 含畫面與繪圖物件；JSON 把影像與繪圖物件存在同一個檔，可再開啟編輯。檔名為「日期+序號」（如 `20261112-01.png`），預設存到「下載」資料夾，可在設定中更改。
- 儲存成功會顯示資料夾與檔名，並可一鍵開啟檔案總管；開啟 JSON 後顯示操作說明，編輯完按「存成 JSON」即以原檔名覆蓋並自動關閉，按 ESC 則不儲存離開。
- 按住右邊 Alt + 滑鼠右鍵也能叫出圓形選單；移除 Q 快速鍵；快捷顏色區塊縮小；設定中快捷鍵說明改為整行顯示。
- 修正 F7 切換游標工具與 ESC 離開偶爾失效的問題；圓形選單更銳利。

**v1.0.28** 更新內容：
- 選取物件後，點工具列的顏色色塊即可更換該物件顏色（線條、形狀、文字、數字皆適用，可復原）。
- 編輯物件（懸停編輯）模式下，用任何繪圖工具點到物件後會保持選取，滑鼠移到工具列也不會消失；點空白處或另一個物件才會重新選取。
- 修正輸入法切換（例如無蝦米）後，按鍵篩選失效、每個按鍵都顯示的問題：每次按鍵前會用 Windows 實際鍵盤狀態清除沒有收到放開事件的按鍵。
- 「隱藏工具列」與最下方三個按鈕的滑過／按下背景，改為與紅色關閉鈕相同的圓角矩形。
- 右鍵圓形選單的「框選物件」圖示，改為與工具列相同的圖示。

**v1.0.27** 重點（穩定性與多螢幕）：低階鍵鼠 Hook 回呼瘦身、移除 40ms 快捷鍵輪詢並統一單一路徑、Esc 關閉繪圖只在繪圖中或 Keyviz 自己為前景時生效、置頂看門狗改為「被降級才重排」、支援螢幕接上／拔除時就地重建覆蓋層、設定以前端為單一真相來源、原生執行緒改事件驅動，並新增 `keyviz.log` 診斷記錄。

- [v1.0.71 正式版與更新說明](https://github.com/harmonica80/keyviz-multi-monitor/releases/tag/v1.0.71)
- [v1.0.71 更新說明檔](release-notes-v1.0.71.md)、[v1.0.70](release-notes-v1.0.70.md)、[v1.0.66](release-notes-v1.0.66.md)、[v1.0.65](release-notes-v1.0.65.md)、[v1.0.64](release-notes-v1.0.64.md)、[v1.0.63](release-notes-v1.0.63.md)、[v1.0.59](release-notes-v1.0.59.md)、[v1.0.54](release-notes-v1.0.54.md)、[v1.0.53](release-notes-v1.0.53.md)、[v1.0.52](release-notes-v1.0.52.md)、[v1.0.51](release-notes-v1.0.51.md)、[v1.0.50](release-notes-v1.0.50.md)、[v1.0.49](release-notes-v1.0.49.md)、[v1.0.48](release-notes-v1.0.48.md)、[v1.0.47](release-notes-v1.0.47.md)、[v1.0.46](release-notes-v1.0.46.md)、[v1.0.45](release-notes-v1.0.45.md)、[v1.0.42](release-notes-v1.0.42.md)、[v1.0.36](release-notes-v1.0.36.md)、[v1.0.35](release-notes-v1.0.35.md)、[v1.0.34](release-notes-v1.0.34.md)、[v1.0.33](release-notes-v1.0.33.md)、[v1.0.32](release-notes-v1.0.32.md)、[v1.0.31](release-notes-v1.0.31.md)、[v1.0.30](release-notes-v1.0.30.md)、[v1.0.29](release-notes-v1.0.29.md)、[v1.0.28](release-notes-v1.0.28.md)、[v1.0.27 更新說明檔](release-notes-v1.0.27.md)
- [修正檔案與交接說明（handoff.md）](handoff.md)
- [v1.0.71 對應原始碼](https://github.com/harmonica80/keyviz-multi-monitor/tree/v1.0.71)
- 更新前請先結束舊版，再執行下載的 `keyviz-portable.exe`，並確認標題列顯示 `v1.0.71`。
- 發生異常時，診斷記錄位於應用程式日誌資料夾下的 `keyviz.log`，回報問題時請一併附上。

The latest stable release is **v1.0.71**: interface in five languages (follows the system language), number-key shortcuts for the drawing tools and the screenshot button, and short how-to hints beside the toolbar.

Earlier highlights: v1.0.63 (screenshot history with `,` `.` browsing and R-key area history, quit-time history cleanup, "don't show again" for the save dialog; also arrow/line/shape styles, ruler and protractor, multi-monitor screenshots, close-all for pinned notes; also includes tray menu toggles, collapsible settings sections, Royal Blue theme) (number markers cycle 123 → ABC → Roman numerals with one full-width button); the direct EXE download above needs no GitHub sign-in. v1.0.49/v1.0.50 add number markers in letters (ABC) or digits (123) and a mosaic tool (also a Mosaic slot in the circular menu). v1.0.48 restores the last used drawing tool when re-entering drawing mode with F8. v1.0.47 makes 2/3 the default toolbar icon size. v1.0.46 also scales the toolbar color swatches with the icon size setting. v1.0.45 let the drawing toolbar open at the top or bottom of the screen (horizontal), adds a rounded-rectangle style for number markers and an optional outline (default black) for text. v1.0.42 added screenshot-and-pin sticky notes (toolbar button and radial menu) and a toolbar that adapts to small screens and large system fonts (horizontal near the top/bottom edge, icon size 2/3 or 1/2, overflow "…" panel at 3/4 of the screen), and fixes the blank strip under the vertical toolbar and the occasional "cannot add objects" state. v1.0.36 made the magnifier live (videos keep playing; draw while zoomed; with the pointer tool the computer stays usable, Ctrl+wheel zooms; the view glides only near the edges), saves the screen(s) that have drawings (asking when several do), never captures the mouse highlight circle, and adds a 12-color preset picker in settings. v1.0.33 added a ZoomIt-style screen magnifier (F6 or the toolbar button; wheel to zoom, move the mouse to pan, F6/Esc/right-click to leave), four configurable toolbar colors, and a toolbar check mark that follows the selected object's color. v1.0.32 fixed Ctrl+Z undo / Ctrl+Shift+Z redo sometimes not responding while drawing. v1.0.29–v1.0.31 added saving the screen as PNG or JSON (date+sequence file names, reopen JSON to edit) and right Alt + right-click for the radial menu. Exit the old version before running the new EXE and confirm `v1.0.71` in the title bar. See [release-notes-v1.0.71.md](release-notes-v1.0.71.md) and [handoff.md](handoff.md).

## 瀏覽器擴充功能（Chrome／Firefox）

不想安裝桌面版，或只需要在網頁上示範時，可以改用瀏覽器擴充功能：

| 瀏覽器 | 安裝連結 |
| --- | --- |
| Chrome | **[Chrome 線上應用程式商店](https://chromewebstore.google.com/detail/keyviz-%E9%8D%B5%E7%9B%A4%E6%8C%89%E9%8D%B5%E9%A1%AF%E7%A4%BA%E5%99%A8%E8%88%87%E8%9E%A2%E5%B9%95%E7%B9%AA%E5%9C%96/iipmglaomlchnjeadhhpoaapgnhdfgec)** |
| Firefox（121 以上） | **[Firefox 附加元件](https://addons.mozilla.org/zh-TW/firefox/addon/keyviz-%E9%8D%B5%E7%9B%A4%E6%8C%89%E9%8D%B5%E9%A1%AF%E7%A4%BA%E5%99%A8%E8%88%87%E8%9E%A2%E5%B9%95%E7%B9%AA%E5%9C%96/)** |

- 在網頁分頁上顯示快速鍵、醒目游標，並直接繪圖標註（畫筆、箭頭、形狀、文字、馬賽克、直尺、量角器等），也有放大鏡與截圖釘選。
- 按 `Alt+Shift+K` 或點工具列圖示，啟用或停用目前分頁的 Keyviz。
- 標註可存成 JSON，與 Windows、macOS 桌面版互相開啟。
- 介面支援繁體中文、簡體中文、英文、日文、韓文。
- 只在一般網頁上運作，不適用於瀏覽器內建頁面（如 `chrome://`、`about:`）與其他應用程式；要在整個螢幕上使用，請下載上方的桌面版。

Browser extensions are also available for [Chrome](https://chromewebstore.google.com/detail/keyviz-%E9%8D%B5%E7%9B%A4%E6%8C%89%E9%8D%B5%E9%A1%AF%E7%A4%BA%E5%99%A8%E8%88%87%E8%9E%A2%E5%B9%95%E7%B9%AA%E5%9C%96/iipmglaomlchnjeadhhpoaapgnhdfgec) and [Firefox](https://addons.mozilla.org/zh-TW/firefox/addon/keyviz-%E9%8D%B5%E7%9B%A4%E6%8C%89%E9%8D%B5%E9%A1%AF%E7%A4%BA%E5%99%A8%E8%88%87%E8%9E%A2%E5%B9%95%E7%B9%AA%E5%9C%96/). They show shortcuts, highlight the cursor and let you draw on ordinary web pages; use the desktop build to work across the whole screen.

## v1.0.26：一致預覽與自訂圓形選單顏色

- 設定頁的工具列預覽與實際工具列共用顯示元件，主題、按鈕順序、顯示項目、色盤與底部功能保持一致；預覽不執行繪圖操作。
- 「設定 → 繪圖工具列 → 圓形選單設定」可自訂兩個快捷顏色，預設為紅色與藍色，設定會保存；恢復預設工具列時一併還原。
- 兩個快捷色不改動工具列的六色色盤，也不跟隨主題變色。
- 選單中央移除叉號，改為空白，仍可點擊中央、按 Esc 或右鍵關閉；外圈叉號印章保留。
- 已晉升正式版，沿用測試通過的同一個 EXE；49 項原生測試、47 項快捷鍵檢查及主題／顏色偏好測試通過。

The v1.0.26 stable build shares the real toolbar renderer with the settings preview, adds two persistent customizable quick colors (red/blue defaults), and leaves the dismissible radial hub blank. The cross-mark drawing tool remains unchanged. The stable EXE is identical to the tested artifact.

## v1.0.25：統一繪圖主題

- 設定 → 繪圖工具列 → 繪圖工具主題，可同步切換工具列與圓形選單配色。
- 六款依序為：01 珍珠白（預設）、02 石墨黑、03 深海藍、04 鵝黃色、05 亮橘色、06 暖沙色。
- 珍珠白與鵝黃色底色為 `#fcfbfc`；亮橘色採淺粉紅底色搭配橘色重點。
- 圓角工具列、圓形工具選取效果及圓角選單功能按鈕；不使用霧面模糊材質。
- 舊圓形選單專用樣式已由統一主題取代，升級後預設為 01；工具順序、顯示項目、快捷鍵與繪圖顏色不變。
- 已晉升正式版，沿用測試通過的同一個 EXE；47 項原生測試、47 項快捷鍵檢查及主題偏好測試通過。

The v1.0.25 stable build unifies toolbar and circular-menu colors with six themes (Pearl by default), rounded controls, and shared palette data. Legacy menu-only styles reset to Pearl; tool order, visibility, shortcuts and drawing colors are preserved. The stable EXE is identical to the tested artifact.

## 功能介紹

### 畫面存檔（v1.0.29）

- 繪圖工具列新增三顆按鈕：存成 PNG（畫面＋繪圖物件）、存成 JSON（原始螢幕圖與繪圖物件分開儲存）、開啟 JSON（還原物件並可繼續編輯，螢幕圖鋪在最底層）。
- 預設存到「下載」資料夾（設定 → 繪圖工具列 → 預設儲存位置可更改），檔名為日期＋序號，例如 `20261112-01.png`、`20261112-02.png`，JSON 另外獨立編號。
- 擷取的是游標所在螢幕；需要 Windows 10 2004 以上。再按一次「全部清除」（沒有繪圖物件時）會移除開啟的底圖。

### 圓形選單與隱藏工具列

- 工具列原關閉列左右分為「隱藏」與「關閉」，不增加高度。隱藏保留目前工具與標註；關閉仍結束繪圖並清除標註。
- 程式啟動後即可在游標模式按左或右 Alt＋滑鼠右鍵叫出選單，不必先開啟工具列；一般右鍵與其他繪圖工具的 Alt／右鍵操作維持原功能。
- 選單面板包含兩個可自訂快捷色（預設紅、藍）、復原、重做、眼睛圖示切換工具列、鍵盤按鍵顯示切換及設定入口；選色或復原／重做後保持開啟，選工具後關閉。
- 舊圓形選單專用樣式已由統一主題取代，可在設定 → 繪圖工具列 → 繪圖工具主題選擇六款配色並保存。
- 隱藏後可用 F7 或自訂回到游標快捷鍵返回正常滑鼠操作，再以左 Alt＋右鍵選工具。六種樣式均有局部柔和陰影。
- 49 項原生測試及 47 項快捷鍵相關檢查通過；不同電腦的鍵鼠、焦點、多螢幕及錄影互動仍需驗證。

The circular menu supports Left Alt + right mouse immediately after startup, hidden-toolbar drawing, an eye toggle, keyboard-display and settings controls, plus shadows on all six styles.

### 文字大小

文字預設與最小大小為 15，最大為 45（字型像素高度 60～180），可用滑鼠滾輪放大至原預設的 3 倍，工具列大小控制同步支援新範圍。既有文字不會自動改大小；調整時才套用新範圍，其他工具不變。

- 37 項原生測試及 47 項快捷鍵檢查通過，不同電腦的實際操作仍需驗證。

### 文字編輯功能

- 新文字預設大小為 15，可在 15～45 之間調整，不自動改變既有文字。
- 啟用物件編輯與文字類型偏好後，可雙擊文字修改內容，保留位置、旋轉、顏色及群組，支援復原／重做。
- 文字內容可點擊中間插入／刪除、拖曳選取、方向鍵移動、Shift 選取與 Ctrl+A 全選；文字物件可在編輯／選取時換色，顏色套用至整個文字物件。
- 已通過 37 項原生測試與 47 項快捷鍵相關檢查；不同電腦的實際鍵鼠操作仍需驗證。

以下整理 v1.0.26 起的主要功能（v1.0.27 為穩定性與多螢幕修正；v1.0.28 的新增行為見上方）；各版本更新內容請參閱對應的 Release 說明或 release-notes 檔案。

- 即時顯示鍵盤按鍵與快速鍵，方便教學、簡報、錄影與直播。
- 支援多螢幕環境，可選擇按鍵顯示所在螢幕與位置。
- 免安裝單一執行檔，Windows 可直接執行。
- 設定介面支援英文、繁體中文、簡體中文、日文、韓文，預設跟隨系統語言。
- 系統通知列右鍵選單會跟隨語系顯示中文或英文。
- 可自訂按鍵篩選、顯示歷史記錄、排列方向、最大顯示數量與顯示/隱藏快速鍵。
- 內建多種按鍵樣式，並可在設定畫面預覽。
- 可調整按鍵顯示時間、動畫效果與動畫速度。
- 滑鼠游標醒目效果可調整大小、顏色、透明度與線條粗細。
- 內建螢幕繪圖工具，可直接在影片、網頁、簡報或任何視窗上標註。
- 螢幕繪圖採用原生 Windows 透明繪圖視窗，不會抓取靜態畫面，影片可持續播放。
- 繪圖工具包含游標、框選物件、畫筆、橡皮擦、直線、箭頭、矩形、圓形、文字、序號標記、勾選與叉號印章，並提供顏色、大小、復原、重做與清空操作。
- 繪圖工具列可移動，並可在設定中選擇開啟於主要螢幕的左側或右側（預設右側）。
- 可拖曳調整工具列按鈕順序，並選擇要顯示或隱藏的工具；游標工具固定保留。
- 可依物件類型開啟或關閉「滑鼠移入編輯物件」；移入物件後可拖曳移動、以滾輪縮放。畫筆、矩形與圓形只在線條附近觸發，方便在空白內部繼續繪圖。
- 雙圈純圖示工具選單可在滑鼠附近開啟，支援自訂快捷鍵（預設 `Q`）及畫布右鍵操作，減少移動到工具列的距離（詳見下方）。
- 繪圖色塊會在目前選取顏色上顯示勾選標記，並保留原本顏色。
- 快速鍵 `F8` 可開啟或關閉螢幕繪圖。
- 在螢幕繪圖模式下按 `F7` 可切回游標/滑鼠模式。
- `Delete` 只在繪圖工具狀態下作用：框選工具刪除選取物件，其他繪圖工具清空標註；游標工具不處理 Delete。文字輸入時也不刪除繪圖。
- 支援繪製、移動、縮放、旋轉、序號加減、群組、刪除與清空的復原／重做，重做快捷鍵為 `Ctrl + Shift + Z`。
- v1.0.16 起，單按並放開 `Alt` 切換「滑鼠移入編輯物件」開／關，不必持續按住。每次開始繪圖及切回游標時關閉；各物件類型偏好仍生效，切換繪圖工具保留本次狀態。繪圖工具提示附有 Alt 操作說明，游標與框選工具除外。v1.0.17 補上繪圖視窗取得焦點後的 Alt 處理。
- v1.0.17 起，文字輸入時按右鍵會先完成文字再開啟圓形選單；工具列區域從繪圖輸入層排除，避免被文字工具取得焦點後的視窗擋住。
- 開啟或重新切回設定視窗時先切換游標工具，保留繪圖；開啟過程暫不接受切換繪圖工具，避免輸入層擋住設定。
- 圓形選單下方偏左的垃圾桶可清除全部標註，之後可用復原取回；原有直線工具保留在相鄰的下方偏右區域。
- 工具列與關於頁提供「恢復透明顯示層」，重新建立繪圖及游標醒目視窗並保留標註。
- 「設定 → 關於 → 匯出診斷資料」可匯出螢幕、繪圖狀態、視窗、滑鼠 hook 與近期錯誤資訊，協助排查教室電腦的顯示問題。

## 復原快捷鍵模式限制

- 游標工具：Ctrl+Z 與 Ctrl+Shift+Z 由目前應用程式處理，不改變螢幕繪圖。
- 繪圖工具：快捷鍵仍可復原／重做繪圖；設定視窗在前景或正在輸入文字標註時不觸發。
- 工具列上的復原／重做按鈕仍可在游標模式使用；自訂復原快捷鍵也遵循上述限制。
- [v1.0.15 操作檢查項目](https://github.com/harmonica80/keyviz-multi-monitor/blob/codex/fix-drawing-toolbar-editable/release-notes-v1.0.15.md)

## 雙圈圓形工具選單

使用繪圖工具時，無須記住每個工具的快捷鍵，也不用把滑鼠移回工具列：

1. 按 `F8` 開啟繪圖工具列，選擇畫筆或其他繪圖工具。
2. 按 `Q`，或在畫布按滑鼠右鍵，在滑鼠附近開啟雙圈選單。剛從工具列切換工具後，也可直接按 Q，不必先點畫布。
3. 點選圖示切換工具並收起選單；只是移過圖示不會切換工具。
4. 再按快捷鍵、按 `Esc`、按右鍵、點空白中央或點選單外側，可取消選單，不會新增繪圖。選單開啟時 Esc 只取消選單，未開選單時 Esc 可離開繪圖工具列。

| 圈別 | 工具 |
| --- | --- |
| 內圈 | 畫筆、箭頭、序號標記、橡皮擦、矩形、圓形 |
| 外圈 | 勾選記號、叉號記號、文字、直線、清除畫面、框選物件、游標 |

在「**設定 → 繪圖工具列 → 圓形工具選單快捷鍵**」可調整：

- **鍵盤快捷鍵**：預設 Q，可改為其他按鍵或搭配 Ctrl、Shift、Alt。點選錄製區後按 Backspace 或 Delete，可停用鍵盤觸發。
- **滑鼠右鍵開啟圓形選單**：預設啟用，可獨立關閉；關閉右鍵觸發後，鍵盤快捷鍵仍可使用。設定會保存，恢復預設工具列時會還原為 Q 與右鍵啟用。

選單保留固定的雙圈位置，隱藏的工具留下空格，不會讓其他工具重新排列。v1.0.16 將外圈底部區域分成直線與清除兩格，清除按鈕固定顯示。小尺寸選單直徑為 156 邏輯像素，依螢幕縮放比例調整，靠近邊緣時會向螢幕內側移動。

**操作範圍：**游標模式、設定視窗、按住左鍵繪圖，以及黑幕分層測試期間，不開啟選單。文字標註輸入期間不以鍵盤快捷鍵開啟選單；v1.0.17 起可按右鍵完成文字並開啟選單。右鍵開啟只適用於繪圖畫布，不改動工具列既有右鍵功能，例如恢復顯示按鈕的分層測試。

此版本已通過自動化檢查，但不同教室電腦、多螢幕與錄影軟體的實際互動仍需驗證；此功能不代表所有黑幕或置頂問題均已解決。

## Features

This list describes the v1.0.26 feature set (v1.0.27 and v1.0.28 changes are listed above), including unified drawing themes, a matching toolbar preview, customizable radial quick colors, a blank radial hub, hidden-toolbar drawing, text sizes 15–45, double-click editing, caret navigation, text selection, and whole-object text color changes. See each Release's notes for version-specific changes.

- Real-time keyboard and shortcut visualization for tutorials, presentations, screen recording, and live demos.
- Multi-monitor support with configurable display and overlay position.
- Portable Windows single executable; no installer required.
- Settings UI in English, Traditional Chinese, Simplified Chinese, Japanese and Korean, following the system language by default.
- System tray menu follows the selected language.
- Configurable key filtering, key history, layout direction, maximum display count, and show/hide shortcut.
- Multiple keycap styles with visual previews in the settings window.
- Adjustable key display duration, animation type, and animation speed.
- Cursor highlight with adjustable size, color, opacity, and line thickness.
- Built-in screen drawing tools for annotating videos, webpages, slides, or any application window.
- Native Windows transparent drawing overlay, so videos keep playing while you draw on top.
- Drawing tools include pointer, object selection, pen, eraser, line, arrow, rectangle, ellipse, text, numbered markers, check/cross stamps, colors, sizes, undo, redo, and clear.
- Movable drawing toolbar with a setting to open it on the left or right side of the primary display (right by default).
- Reorder toolbar tools and choose which tools are visible; the pointer tool always remains available.
- Hover-edit preferences for each object type allow dragging and wheel resizing. Pen, rectangle, and ellipse hit testing follows the outline rather than the empty interior.
- Selected drawing color is marked with a check while keeping the original color visible.
- Press `F8` to toggle screen drawing.
- Press `F7` while screen drawing is active to return to pointer/mouse mode.
- `Delete` only affects drawings while a drawing tool is active: the selection tool deletes selected objects, while other drawing tools clear annotations. Pointer mode and text entry do not delete drawings.
- Undo/redo covers drawing and object edits; redo uses `Ctrl + Shift + Z`. Since v1.0.16, tap and release `Alt` to toggle hover editing. New sessions and pointer mode reset it to off; object-type preferences still apply. Alt combinations do not toggle it.
- Settings opening/focus returns to pointer mode before further drawing input. A clear-all button in the lower-left part of the circular menu shares the toolbar's undoable clear action; Line remains next to it.
- Since v1.0.17, right-clicking while typing commits text and opens the circular menu. The input surfaces exclude the toolbar region to keep its buttons clickable after canvas activation. Pointer and selection tooltips omit the Alt hint.
- Restore transparent overlays without discarding annotations, and export diagnostic JSON from Settings > About.

### Undo/Redo Shortcut Scope

Since v1.0.15, undo/redo keyboard shortcuts only edit drawings with a drawing tool selected. Pointer mode leaves these keys to the current application. Foreground settings and active text annotation entry do not trigger drawing history shortcuts. Explicit toolbar undo/redo buttons still work in pointer mode.

### Two-Ring Circular Menu

- Press the configurable shortcut (default `Q`) or right-click the drawing canvas to open a compact icon menu near the pointer. Q also works immediately after clicking a toolbar tool, without first clicking the canvas.
- Click an icon to select a tool. Press the shortcut again, Esc, or the right mouse button, or click the center/outside area to dismiss the menu without drawing.
- Inner ring: pen, arrow, number marker, eraser, rectangle, ellipse. Outer ring: check mark, cross mark, text, line, object selection, pointer.
- Configure the shortcut and the independent right-click toggle in Settings > Drawing Toolbar. Right-click opening is enabled by default; resetting the toolbar restores it and Q.
- The 156-logical-pixel menu scales with display DPI. Hidden tools leave empty sectors so other icons retain their positions.
- Pointer mode, settings, text entry, held-left-button drawing, and layer diagnostics do not open the menu. Existing toolbar context menus remain unchanged.
- Windows hardware, mixed-DPI monitors, and recording workflows still require real-world testing; this feature does not claim to resolve every overlay issue.

## 下載與使用

Windows 使用者可直接執行：

```text
release/keyviz-portable.exe
```

不需要安裝。使用者設定會儲存在目前 Windows 使用者設定檔中。

## Download And Use

For Windows, run the portable executable directly:

```text
release/keyviz-portable.exe
```

No installer is required. User settings are stored in the current Windows user profile.

## 建置方式

```powershell
npm install
npm run build
npx tauri build --no-bundle
```

執行檔會產生於：

```text
src-tauri\target\release\keyviz.exe
```

更多免安裝版本的建置說明請參考 [PORTABLE.md](PORTABLE.md)。

## Build

```powershell
npm install
npm run build
npx tauri build --no-bundle
```

The executable is generated at:

```text
src-tauri\target\release\keyviz.exe
```

See [PORTABLE.md](PORTABLE.md) for more portable build notes.

## 授權與致謝

本專案基於開放原始碼專案 [Keyviz](https://github.com/mulaRahul/keyviz) 修改，感謝 Rahul Mula 與所有貢獻者。

## Credits

This project is based on the open-source [Keyviz](https://github.com/mulaRahul/keyviz). Thanks to Rahul Mula and all contributors.
