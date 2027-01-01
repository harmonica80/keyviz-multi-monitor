# Handoff：Claude 修正記錄（v1.0.26 → v1.0.27 → v1.0.28 → v1.0.29 → v1.0.30 → v1.0.31 → v1.0.32 → v1.0.33 → v1.0.34 → v1.0.35 → v1.0.36 → v1.0.37 → v1.0.38 → v1.0.39 → v1.0.40 → v1.0.41 → v1.0.42 → v1.0.43 → v1.0.44 → v1.0.45 → v1.0.46 → v1.0.47 → v1.0.48 → v1.0.49 → v1.0.50 → v1.0.51 → v1.0.52 → v1.0.53 → v1.0.54 → v1.0.55 → v1.0.56 → v1.0.57 → v1.0.58 → v1.0.59 → v1.0.60 → v1.0.61 → v1.0.62 → v1.0.63）

給後續接手的 ChatGPT / 其他 AI / 開發者。本文件記錄 Claude 對本專案做了哪些修改、改了哪些檔案、哪些刻意沒改、驗證到什麼程度。
詳細敘述見 `release-notes-v1.0.27.md`；已知議題見 `KNOWN_ISSUES.md`。

## 基準與結果
- 基準：本機 `outputs\keyviz-current-work`（原始資料夾未被動過）。
- 修正版：本機 `outputs\Claude修正`，同內容已合併到 GitHub `main`（分支 `claude-fix-1.0.27`）。
- 注意：合併前 GitHub `main` 停在 v1.0.26，比本機 current-work 少了不少檔案（例如徑向選單、繪圖主題相關檔），所以這次合併相對舊 `main` 的差異很大，並非全是 Claude 的修改。**Claude 實際改動請以下方清單為準。**
- 版本號：1.0.26 → 1.0.27（`package.json`、`src-tauri/Cargo.toml`、`Cargo.lock`、`tauri.conf.json`）。

## 新增的檔案
| 檔案 | 用途 |
|---|---|
| `src-tauri/src/app/native_loop.rs` | 事件驅動訊息迴圈：`WakeHandle`、`WakingSender<T>`（手動實作 `Clone`，不要求 `T: Clone`）、`wait_for_input`。取代原本每 16ms 輪詢。 |
| `release-notes-v1.0.27.md` | 本版修正說明。 |
| `handoff.md` | 本文件。 |
| `src-tauri/gen/schemas/*` | 建置產生的 schema（原資料夾沒有，可視需要從版本控制移除）。 |

## 修改的檔案（相對 keyviz-current-work）
| 檔案 | 修改內容 |
|---|---|
| `src-tauri/src/app/event.rs` | 重寫：rdev hook 回呼只送 channel，worker 執行緒處理；移除 `GetAsyncKeyState` 40ms 輪詢器，所有繪圖快捷鍵（開關／游標／清除／復原／重做／關閉）統一在事件流判斷；Esc 關閉繪圖改為「繪圖工具作用中，或前景視窗是 Keyviz 自己」才生效；輸入事件只 `emit_to("main")`；游標更新執行緒閒置時改 150ms 心跳。 |
| `src-tauri/src/app/state.rs` | `toggle_listener` 先改狀態、隱藏按鍵覆蓋層，其餘 UI（選單文字、系統匣圖示、視窗停放、事件）改用 `run_on_main_thread`，避免鎖與主執行緒互等的死結。 |
| `src-tauri/src/app/native_drawing.rs` | 改用 `WakingSender`；訊息迴圈改為「處理訊息→取空 channel→等待」；新增 `lock_overlay_state()`（thread-local 防重入）；新增 `RaiseIfDemoted`（只在被降級時才重排 TOPMOST）；`Resize` 可在顯示中就地重建各螢幕表面並保留標註；處理 `WM_DISPLAYCHANGE`（400ms 去抖）；補非 Windows stub。 |
| `src-tauri/src/app/drawing_radial.rs` | sender 型別改為 `WakingSender<DrawingCommand>`，測試同步更新。 |
| `src-tauri/src/app/native_cursor.rs` | 改用 `WakingSender`＋喚醒式迴圈。 |
| `src-tauri/src/app/native_keys_software.rs` | 改用 `WakingSender`＋喚醒式迴圈；佇列命令只保留最新的。 |
| `src-tauri/src/app/diagnostics.rs` | 新增 `init_file_logging`（寫 `app_log_dir/keyviz.log`，>1MB 輪替）、panic hook、`record_event`/`record_error` 同步寫檔。 |
| `src-tauri/src/app/commands.rs` | 移除死碼 `update_overlay_window`；`set_toggle_shortcut`/`set_drawing_shortcuts` 改回傳 `Result<(), String>`，去掉 `unwrap`。 |
| `src-tauri/src/app/window.rs` | 移除 `OverlayAlignment`、`position_overlay_window`；`config_window` 以 `record_error` 取代 `expect`。 |
| `src-tauri/src/app/mod.rs` | 註冊 `native_loop` 模組。 |
| `src-tauri/src/lib.rs` | 移除 `set_drawing_window_bounds`；`create_drawing_toolbar` 新增 `reposition` 參數（保留使用者拖曳位置）、DPI 統一取主螢幕；1Hz 看門狗改呼叫 `raise_if_demoted()`；新增 `handle_display_change`（500ms 去抖）與 `start_monitor_watcher`（5 秒輪詢備援）；setup 呼叫 `init_file_logging`；系統匣「結束」改 `app.exit(0)`，toggle 不再 `unwrap`。 |
| `src-tauri/Cargo.toml` / `Cargo.lock` | 加入 `Win32_System_Threading` feature；版本 1.0.27。 |
| `src-tauri/tauri.conf.json`、`package.json` | 版本 1.0.27。 |
| `src/pages/settings.tsx` | 三個 store（`useKeyEvent`、`useDrawingToolbar`、`useKeyStyle`）rehydrate 完成後，`pushSettingsToBackend()` 把快捷鍵、工具列側邊、徑向選單、游標樣式推給 Rust（前端為單一真相來源）。 |
| `KNOWN_ISSUES.md` | 加上 v1.0.27 後續說明。 |
| `.github/workflows/build-portable.yml` | 僅在推送觸發分支清單加入 `claude-fix-1.0.27`（其餘不變）。 |

## v1.0.28 追加修正（相對 v1.0.27）
| 檔案 | 修改內容 |
|---|---|
| `src-tauri/src/app/native_drawing.rs` | `SetColor` 改為對所有選取物件生效（新增 `recolor_drawing`，橡皮擦線條除外，有變更才記錄復原）；懸停編輯模式下游標在工具列上時保留選取；新增 `hover_sticky`：編輯物件模式點到物件後保持選取，直到下一次點擊重新選取（`ToggleHoverEdit` 重置）。 |
| `src-tauri/src/app/drawing_radial.rs` | 右鍵圓形選單「框選物件」圖示改為與工具列相同（lucide `SquareDashedMousePointer` 的線段版）。 圖示（含清除、工具圖示）改以 `with_icon_transform` 繪製（0.1px 區域單位＋GDI+ 世界座標縮放），不再四捨五入到整數像素。 |
| `src-tauri/src/app/event.rs`、`state.rs` | 新增 `prune_stale_keys`、`key_physically_down`（`GetAsyncKeyState`）與 `AppState.pressed_key_meta`：每次新按鍵前，清除超過 300ms 且 OS 已不再按著的按鍵並通知前端放開，避免輸入法切換時漏掉的放開事件使修飾鍵「卡住」、篩選失效。記錄 `Released stale keys: ...`。**根因為依邏輯推論，未能在開發環境重現**，若仍失效請檢查 `keyviz.log`。 |
| `src-tauri/src/app/native_drawing.rs`（Delete） | `DeleteSelectionOrClear`：選取工具或任何工具下已有選取物件時只刪選取；沒選取才清除全部。另新增 `PointF`、`GdipDrawPolygon/GdipFillPolygon/GdipTranslateWorldTransform/GdipScaleWorldTransform` 宣告與 `ICON_TRANSFORM`（thread-local），`with_gdiplus_graphics` 會套用。 |
| `src-tauri/src/app/drawing_radial_render.rs` | 扇形、中心圓、右下快速面板改用浮點多邊形（`sector_points_f`／`panel_points_f`／`point_f`，弧線取樣加倍），分隔線粗細隨 DPI；右下面板圖示（含色塊圓）走 `with_icon_transform`，線寬 1.5px×scale。整數版 `sector_points`／`panel_points` 僅保留給測試。**未實機驗證**，若仍模糊請提供螢幕解析度與縮放比例。 |
| `src/App.css` | 「隱藏工具列」與底部三個按鈕 hover/active 背景改為 `border-radius: 10px`（與關閉鈕一致）。 |
| `.github/workflows/build-portable.yml` | 新增 `v*` 標籤觸發編譯並自動發佈 Release；`workflow_dispatch` 新增 `release_tag` 輸入，可把 exe 附到已存在的 Release。 |
| `package.json`、`src-tauri/Cargo.toml`、`Cargo.lock`、`tauri.conf.json` | 版本 1.0.28。 |
| `release-notes-v1.0.28.md`、`README.md` | 新增／更新說明。 |

## v1.0.29 追加（相對 v1.0.28）
| 檔案 | 修改內容 |
|---|---|
| `src-tauri/src/app/drawing_radial.rs` | 圓形選單閘門 `GetAsyncKeyState(0xa4) || (0xa5)`：左／右 Alt 都可叫出；`extra` 清單移除 0xa5（Ctrl 仍在，AltGr 不誤觸）。 |
| `src-tauri/src/app/export_io.rs`（新） | 與平台無關：`write_numbered`（`YYYYMMDD-NN.ext` 自動遞增、`create_new` 避免覆蓋）、PNG 編解碼（`png` crate）、base64；含單元測試。 |
| `src-tauri/src/app/drawing_export.rs`（新，`include!` 進 `native_drawing.rs` 的 `platform`） | `export_screen`：以 `SetWindowDisplayAffinity(0x11)` 暫時把自家 overlay／工具列排除於擷取，`BitBlt|CAPTUREBLT` 擷取游標所在螢幕；繪圖物件先畫在透明圖層再合成（橡皮擦行為與畫面一致）。JSON 座標為螢幕左上角為 0,0 的相對座標。`import_json`：還原繪圖物件（可復原）並以 `ScreenBackground` 當底圖。 |
| `src-tauri/src/app/native_drawing.rs` | 新增 `DrawingCommand::Export/Import`、`OverlayState.background`；alpha 轉換迴圈在透明處改取底圖；`Clear` 在無繪圖物件時移除底圖，`Hide` 重置。 |
| `src-tauri/src/app/commands.rs`、`lib.rs` | 新增命令 `drawing_export(kind)`、`drawing_import(path)`、`drawing_export_dir`。 |
| `src/components/drawing-toolbar-view.tsx`、`src/pages/screen-drawing.tsx`、`src/App.css`、`src/lib/i18n.ts` | 工具列新增三顆按鈕（存 PNG／存 JSON／開啟 JSON，開啟用 `@tauri-apps/plugin-dialog`）與中文字串；說明文字改為「左或右 Alt」。 |
| `drawing_export.rs`（續） | `blend_layer_pixel`：圖層像素為預乘 alpha，與 `UpdateLayeredWindow` 相同方式混合到螢幕圖（先前強制不透明造成黑邊）。儲存資料夾由設定 `saveDir`（空字串＝Downloads）傳入 `drawing_export(kind, dir)`；`export_io::export_directory` 解析。 |
| `src/stores/drawing_toolbar.ts`、`settings/drawing-toolbar.tsx` | 新增 `saveDir`（persist 版本 8）；Q 快捷鍵移除（`radialShortcut` 一律為空，欄位僅為相容舊設定檔）；快捷顏色區塊縮小。 |
| `Cargo.toml`／`Cargo.lock` | 新增直接依賴 `png 0.17`、`base64 0.22`（原本已是間接依賴），windows 啟用 `Win32_System_SystemInformation`。版本 1.0.29。 |

**未實機驗證**：擷取排除（需 Win10 2004+）、DWM 套用延遲（目前 `Sleep(180)`）、多螢幕座標換算、底圖疊合。若截圖含有 Keyviz 自己的視窗，優先檢查 `capture_screen`。

## v1.0.30 追加（相對 v1.0.29）
| 檔案 | 修改內容 |
|---|---|
| `export_io.rs`、`drawing_export.rs`、`native_drawing.rs`、`commands.rs`、`lib.rs` | `drawing_export` 回傳 `ExportResult{path, closed}`；`OverlayState.opened_json` 記住開啟的 JSON，存 JSON 時覆蓋原檔並清除底圖／繪圖／歷史（`closed=true`）；新增命令 `reveal_in_explorer`（`explorer /select,`）。 |
| `src/pages/screen-drawing.tsx`、`capabilities/default.json`、`lib/i18n.ts` | 以 `@tauri-apps/plugin-dialog` 的 `ask`／`message` 顯示儲存成功／開啟成功對話方塊（新增 `dialog:allow-ask`、`dialog:allow-message`）；`closed` 時前端切回游標工具。 |

## v1.0.31 追加（相對 v1.0.30）
| 檔案 | 修改內容 |
|---|---|
| `src-tauri/src/app/event.rs` | `start_clear_shortcut_poller` 擴充為備援輪詢：回到滑鼠模式（F7）、清除、關閉（Esc）；`claim_shortcut(&AtomicU64)` 各動作獨立防重複（hook 與輪詢誰先到誰執行）。drawing_visible 時才輪詢（滑鼠模式 80ms、繪圖工具 40ms）。F7 失效根因為推測（hook 漏事件，與 Delete 同型），未實機驗證。 |
| `src/pages/screen-drawing.tsx`、`lib/i18n.ts` | 開啟 JSON 成功後切到框選物件工具；說明改為三點條列。 |
| `src/components/settings/general.tsx` | `ShortcutRow` 說明文字改為整列寬度。 |

發佈流程備註：Claude 的雲端環境無法推送標籤或建立 Release。流程為：在 GitHub 網頁建立 Release／標籤 `v1.0.36`（目標 `main`），再到 Actions 手動執行 `Build portable exe`，`release_tag` 填 `v1.0.36`，exe 會自動附到該 Release。

## v1.0.36（正式版：存檔自動選擇有繪圖的螢幕、設定頁調整、JSON 修正；含 v1.0.34／v1.0.35）

- 使用者實測 v1.0.35：邊緣平移與放大時操作電腦都正常，代表「Windows 會把指標畫在放大後的位置」這個假設成立。
- 條紋色塊：放大時指標右下方出現過彩色條紋。使用者表示可能是同時執行的其他螢幕擷取工具造成，暫不處理。若之後確認是 Keyviz 造成，可先懷疑放大時銷毀舊的自訂指標（`destroy_retired_cursors`）。
- 存檔：`export_targets` 的規則依序為：開啟中的 JSON 用其背景螢幕；只有一個螢幕有繪圖時用該螢幕；`all_drawn` 時用所有有繪圖的螢幕；其餘情況用工具列所在螢幕（`toolbar_monitor` 取工具列視窗中心點）。是否有繪圖以 `drawing_bounds` 與螢幕相交判斷，橡皮擦筆跡不算。多螢幕時每個螢幕各存一個檔案，JSON 只含與該螢幕相交的物件。前端先呼叫 `drawing_export_monitor_count`，數量大於等於 2 時用 `ask` 詢問。
- 設定頁：12 色預設選色器（`PresetColorPicker`）；移除「滑鼠移入編輯物件」區塊，`hoverEdit` 欄位保留但不再有 UI，預設全部啟用；放大鏡按鈕成為工具列項目 `zoom`（`ToolbarItemId`），可排序或隱藏。送給後端的圓形選單工具清單會用 `isDrawingToolItem` 濾掉 `zoom`。
- JSON 編輯：工具列穿透矩形原本把像素設為 0（透明），有 `background` 時會露出即時桌面；改為填入背景像素（滑鼠輸入仍穿透到工具列）。`import_json` 改為重設 `history`，不再以 `record_change` 記錄，避免還原到開啟前的物件。
- 擷取一律排除滑鼠圓形外框視窗（`KeyvizNativeCursorOverlay`）。使用者回報它被存進 PNG 正中央。按鍵顯示仍維持會被擷取（既有行為）。

## v1.0.35（放大鏡：邊緣平移、放大時可操作電腦，測試版）

- 使用者實測 v1.0.34 正常，並確認全螢幕放大會同時放大兩個螢幕。
- 只放大單一螢幕：`MagSetFullscreenTransform` 作用於整個桌面，無法限定單一螢幕。改用放大鏡視窗控制項則輸入座標無法對齊（`MagSetInputTransform` 需 UIAccess），因此不做。
- 邊緣平移：offset 與 target 分開維護。指標的放大位置為 `(c−o)·z`，進入邊距（螢幕寬高的 12%，至少 40px）時移動 target，offset 每 15ms 以 0.22 係數趨近。換螢幕時重設為跟隨 offset。滾輪縮放用 `rezoom_offset` 讓指標位置不動。另有「跟隨」模式（`ZOOM_EDGE_PAN=false`），即 v1.0.34 的行為。
- **關鍵假設（待實機確認）**：Windows 全螢幕放大會把滑鼠指標畫在放大後的位置，因此 offset 任意時點擊仍對準。若邊緣平移模式下點擊或畫筆位置偏移，表示此假設不成立，請改用「跟隨」模式（設定頁可切換）。
- 放大時可操作電腦：即時放大不再強制 `click_through=false`。游標工具時輸入穿透到底下的程式；縮放改用 Ctrl＋滾輪，由獨立執行緒的 `WH_MOUSE_LL` 掛鉤攔截。掛鉤常駐，只在 `LIVE_ZOOM` 時吞掉 Ctrl＋滾輪；繪圖工具時 `WM_MOUSEWHEEL` 照舊縮放。凍結模式維持只能檢視。

## v1.0.34（螢幕放大鏡第二階段：即時放大＋放大時繪圖，測試版）

- 改用 `MagSetFullscreenTransform` 做即時全螢幕放大。DWM 會連同 overlay 與工具列一起放大，而輸入座標仍是真實螢幕座標，所以所有繪圖工具不必轉換座標就能使用。offset = 游標 ×(1−1/z)（以主螢幕原點為準，等於虛擬座標原點），游標下的點固定不動、顯示位置等於真實位置。
- 訊息迴圈在即時放大時以 15ms 週期呼叫 `zoom_tick`，並在 `WM_MOUSEMOVE` 時立即更新。所有 Mag* 呼叫都在 overlay 執行緒（`MagInitialize` 同一執行緒）。
- `zoom_view_only`（凍結模式或游標工具）時才擋滑鼠點擊、圓形選單與 Hook 轉送的指標事件。即時放大加繪圖工具時，右鍵仍開圓形選單；凍結模式選繪圖工具會由原生端自動離開放大。
- 備援：`MagInitialize` 或 `MagSetFullscreenTransform` 失敗時，以及開啟 JSON（有 background）時，使用 v1.0.33 的凍結模式。
- **未實機驗證**：多螢幕時其他螢幕的顯示（全螢幕放大作用於整個虛擬桌面）、行程異常結束時放大是否自動還原、與 Windows 放大鏡同時使用時的情況、系統游標顯示。

## v1.0.33（螢幕放大鏡，第一階段）

- 需求：類似 ZoomIt 的放大鏡。快速鍵或工具列按鈕放大滑鼠位置，滾輪往前放大、往後縮小。預設快速鍵 F6（使用者討論後選定；F4 因 Alt+F4 誤觸排除）。
- 設計：凍結式放大（擷取當下畫面＋繪圖物件，不做 LiveZoom）。放大狀態是 `OverlayState.zoom: Option<ZoomSession>`，與繪圖工具正交；期間強制 `click_through = false` 以接收滑鼠，離開時還原 `saved_click_through`。放大中收到的 `SetTool`／`SetClickThrough` 只更新離開後要還原的值。
- 從桌面（未開繪圖）按 F6：`toggle_screen_zoom` 以隱藏工具列的游標模式開啟繪圖工作階段，再送 `Zoom{close_on_exit:true}`；離開放大鏡即關閉該工作階段。
- 放大運算在 `zoom_math.rs`（跨平台，可在 Linux 跑單元測試）；游標下的像素固定（`start = (c+0.5)(1-1/z)`）。
- 擷取：`capture_screen(.., all_own_windows=true)` 以 `EnumWindows` 排除本程式所有可見頂層視窗（按鍵顯示、點擊特效）。PNG 存檔仍傳 `false`，行為不變。
- 快速鍵：Hook 路徑＋備援輪詢共用 `LAST_ZOOM_SHORTCUT_MS`；放大中的 Esc 走 `exit_zoom_by_close_shortcut`（共用 `LAST_CLOSE_SHORTCUT_MS`），不會關掉整個繪圖。
- 同版另含：工具列顏色改為四色可自訂（`toolbarColors`，persist v9）；選取物件時工具列勾選物件顏色（`DrawingSelectionPayload.color`，混色或不在四色中則不勾）；`resize_drawing_toolbar` 高度上限由固定 820 改為所在螢幕高度（原本加入放大鏡按鈕後底部被截斷）。
- **未實機驗證**：4K 螢幕平移效能（每次滑鼠移動整面重繪＋`UpdateLayeredWindow`）、「捲動非使用中視窗」關閉時滾輪是否仍送到放大層、多螢幕。第二階段候選：放大中繪圖、放大畫面存 PNG、放大動畫。

## v1.0.32（Ctrl+Z 還原失效修正）

- 使用者回報：繪圖中 Ctrl+Z 還原失效。根本原因與 v1.0.31 的 F7/Delete/ESC 相同：還原只走低階 Hook 路徑，Hook 在部分環境會漏掉按鍵。
- 修正：`start_clear_shortcut_poller` 新增還原／重做偵測（GetAsyncKeyState，邊緣觸發）；新增 `LAST_UNDO_SHORTCUT_MS` 與 `claim_shortcut_window(slot, ms)`，Hook 與輪詢共用防重入時間窗。還原用 150ms（其他 300ms），以保留連按 Ctrl+Z 逐步還原。
- 檔案：`src-tauri/src/app/event.rs`。詳見 `release-notes-v1.0.32.md`。已於實機測試確認。

## 刻意沒改（以及原因）
- `fs:allow-write-text-file` 未加 scope：鍵帽主題匯入／匯出透過對話框存任意路徑，加 scope 會壞。
- `screen-drawing.tsx` 的舊 canvas 繪圖模式與 capabilities 的 `"drawing"` 視窗：與工具列共用檔案，刪除風險大於收益，建議日後單獨重構。
- rdev fork（winapi）與主程式（windows 0.48）兩套綁定並存：牽動範圍大，非行為問題。

## 驗證狀態
- 前端：`tsc --noEmit` 通過；`scripts/test-radial-shortcut.mjs`、`scripts/test-drawing-themes.mjs` 通過。
- GitHub Actions（windows-latest）：編譯成功，`cargo test hover_tests` 通過。第一次編譯失敗是 `WakingSender<T>` 用了 `derive(Clone)`（會要求 `T: Clone`），已改成手動實作。
- **尚未做實機測試**：多螢幕顯示、拔插螢幕後覆蓋層重建、各繪圖快捷鍵、設定存檔後重開還原、Esc 在其他程式不誤清標註。實測有問題請附 `keyviz.log`。

## 接手注意
- 不要把 hook 回呼改回在回呼內鎖 `AppState` 或呼叫 Tauri/視窗 API（會觸發 hook timeout 與死結）。
- 往 `native_*` 執行緒送命令請用 `WakingSender::send`，直接用裸 `mpsc::Sender` 會讓執行緒睡到 1 秒安全逾時才處理。
- 在持有 `OVERLAY_STATE` 鎖期間呼叫會同步派發訊息的 Win32 API 是已知重入來源，處理函式請一律用 `lock_overlay_state()`。

## v1.0.37（測試版：繪圖輸入自我修復）
- 問題：偶爾選了繪圖工具卻畫不出物件，圓圈與滑鼠正常，需 Esc + F8 重開。keyviz.log 無原生層錯誤（無 `lost TOPMOST`、無 UpdateLayeredWindow／GetDC 失敗），所以不是 surface 被隔離或降級。
- 靜態檢視排除：舊版 webview 畫布頁（`set_drawing_click_through(true)` 那條）不再被建立；放大鏡退出只在凍結模式還原 `click_through`，且 `SetTool` 之後會重設。
- 修改：`native_drawing.rs` 新增 `repair_input_state(state)`，由既有 1 秒看門狗（`RaiseIfDemoted`）先呼叫。檢查：(1) 非 Pointer 工具卻 `click_through == true`；(2) 輸入視窗不可見；(3) `WindowFromPoint(游標)` 的頂層視窗不屬於本程式 → `apply_command_inner_raise`（每 5 秒最多一次）。放大鏡、probe、Pointer 工具時不檢查。每次修復寫入 `record_event("Drawing input repaired: ...")`。
- 此程式碼在 Windows 專用區塊，host 上的 `cargo check` 不會編譯到，需由 CI 驗證。
- 若仍復發：請使用者提供 keyviz.log，依 `Drawing input repaired` 的原因再處理；若日誌沒有該行但問題仍在，下一個懷疑對象是 Alt 觸發的「移入編輯」(`hover_edit_active`) 殘留選取，以及 `radial`／`edit` 狀態卡住。

## v1.0.38（測試版：截取螢幕畫面＋便利貼釘選）
- 需求：工具列新增「剪刀＋圖釘」按鈕。框選（可調整）→ 取消／釘選／儲存影像／儲存 JSON／複製影像；便利貼可滾輪縮放、拖曳、上方出現 取消釘選／儲存／複製。
- 流程：`snip_start`（前端，帶存檔資料夾）→ overlay 執行緒 `DrawingCommand::SnipCapture` → `drawing_snip.rs::snip_capture` 擷取工具列所在螢幕（`capture_screen` 排除自己的視窗；有開啟 JSON 時用其背景圖），疊上繪圖層得到 composite，另存 raw（無繪圖）與每個物件的 JSON/範圍 → `snip::set_session`。再開 `snip` 視窗（無邊框、置頂、覆蓋該螢幕，實體像素定位）。
- `snip.rs`：`snip_get_image`（PNG bytes，`tauri::ipc::Response`）、`snip_action(kind, x,y,w,h)`（影像像素座標，`png|json|copy|pin`）、`snip_cancel`；便利貼 `pin-{id}` 視窗與 `snip_note_*` 命令（拖曳用 `start_dragging`、縮放用 `snip_note_zoom`，以滑鼠位置為不動點，寬度 64px～原圖 4 倍）。
- Esc：`snip_active()`（開啟中＋關閉後 500ms 寬限）併入 `radial_consumes_close()`，避免 Esc 同時關閉繪圖模式。`close_screen_drawing_impl` 會呼叫 `snip::close_selection`（便利貼不受影響）。
- JSON：新增 `image.region`；`import_json` 把裁切圖放到該區域，其餘填灰（0x404040）。
- 剪貼簿：`arboard`（image-data）。`capabilities/default.json` 的 windows 加入 `snip`、`pin-*`。
- 驗證：host 上 `cargo test --lib`（含 snip 單元測試）、`tsc`、node 測試、vite build 通過；Windows 專用程式碼（`drawing_snip.rs`、`raise_topmost`）由 CI 編譯。實機待測：多螢幕／高 DPI 下視窗定位、便利貼滾輪與拖曳手感、複製到剪貼簿。

## v1.0.39（測試版）：工具列自適應（橫式／圖示縮小／3/4 長度＋「…」）
- 見 `release-notes-v1.0.39.md`。分支 `claude-fix-1.0.39`，README 維持 v1.0.36（尚未正式發行）。
- 修改：`src/components/drawing-toolbar-view.tsx`（unit 結構、測量容器、「…」面板）、`src/App.css`（`.drawing-shell/.horizontal/.drawing-panel/.drawing-measure/.drawing-single`）、`src/pages/screen-drawing.tsx`（orientation、拖曳結束判斷、面板側、貼邊 snap、shell 尺寸回報）、`src-tauri/src/lib.rs`（`resize_drawing_toolbar` 寬高＋錨點、`place_drawing_toolbar`、side 變更重設橫式）、`src/stores/drawing_toolbar.ts`（`iconSize`，store version 11）、設定頁圖示大小、`src/lib/toolbar-layout.ts` 與測試。
- 驗證：tsc、vite build、node 測試、`cargo check` 通過；Windows 視窗行為（拖到上下緣切橫式、貼邊位置、面板展開錨點、多螢幕／高 DPI）待實機確認。

## v1.0.40（測試版）：v1.0.39 回饋修正
- 見 `release-notes-v1.0.40.md`。分支 `claude-fix-1.0.40`。圓形選單新增截圖扇區（slot 20，Text 扇區對半切）、橫式觸發改用工作區 130 px、跨螢幕 DPI 空白修正（`GetDpiForWindow`＋`verifyFit`）、設定頁選中底色與區塊順序。
- 驗證：tsc、vite、node 測試、`cargo check`（Linux，不含 Windows 專屬程式碼）；Windows 部分待 CI／實機。

## v1.0.41（測試版）：感應區域與跨螢幕空白再修
- 見 `release-notes-v1.0.41.md`。分支 `claude-fix-1.0.41`。橫／直式改為依螢幕比例的上下左右感應區，中間自由擺放；視窗大小改以 `devicePixelRatio` 計算並在拖曳／縮放變更後持續校正。

## v1.0.42（測試版）：直式下方空白根因修正
- 見 `release-notes-v1.0.42.md`。`screen-drawing.tsx` 的 `resizeToolbar` 不再使用 `scrollWidth/scrollHeight`（會包含隱藏的量測容器）。分支 `claude-fix-1.0.42`。

## v1.0.42 正式版
- 使用者實機確認 v1.0.37～v1.0.42 正常後，將 `claude-fix-1.0.42` 快轉合併進 `main`，標記 tag `v1.0.42` 發行；README 更新為 v1.0.42，`release-notes-v1.0.42.md` 改寫為含 v1.0.37～v1.0.41 的正式版說明。

## v1.0.43（測試版）：預設位置加上/下、序號標記圓角矩形
- 見 `release-notes-v1.0.43.md`。分支 `claude-fix-1.0.43`；README 維持 v1.0.42（正式版）。

## v1.0.44（測試版）：文字外框
- 見 `release-notes-v1.0.44.md`。分支 `claude-fix-1.0.44`；README 維持 v1.0.42。v1.0.43（上/下預設位置、序號圓角矩形）尚待使用者實機確認。

## v1.0.45（測試版）：文字外框外觀修正
- 見 `release-notes-v1.0.45.md`。分支 `claude-fix-1.0.45`。

## v1.0.45 正式版
- v1.0.43～v1.0.45 經使用者實機確認後，`claude-fix-1.0.45` 快轉合併進 `main`，以 workflow_dispatch（release_tag=v1.0.45）發行（本環境推送 tag 常連線中斷）；README 更新為 v1.0.45。

## v1.0.46（測試版）：顏色色塊隨圖示大小縮放
- 見 `release-notes-v1.0.46.md`。分支 `claude-fix-1.0.46`；README 維持 v1.0.45（正式版）。

## v1.0.46 正式版
- 使用者實機確認後，`claude-fix-1.0.46` 快轉合併進 `main`，以 workflow_dispatch（release_tag=v1.0.46）發行；README 更新為 v1.0.46。

## v1.0.47（測試版）：圖示預設大小改 2/3
- 見 `release-notes-v1.0.47.md`。分支 `claude-fix-1.0.47`；README 維持 v1.0.46（正式版）。

## v1.0.47 正式版
- `claude-fix-1.0.47` 快轉合併進 `main`，以 workflow_dispatch（release_tag=v1.0.47）發行；README 更新為 v1.0.47。

## v1.0.48（正式版）：F8 重新進入時還原上次工具

- 需求：離開繪圖模式（F8）時若在矩形等工具，下次進入應回到該工具而非畫筆。
- 原因：`src-tauri/src/lib.rs` 的開啟流程固定 `set_tool(Pen)`、`drawing_tool = "pen"`。
- 修正：`AppState` 新增 `last_drawing_tool`（預設 `"pen"`）；`drawing_set_tool`（commands.rs，工具列與圓形選單都經過此處）在工具不是 pointer/select 時更新它；開啟流程（非 hidden_pointer）改用 `parse_tool(last_drawing_tool)` 並同步發出 `drawing-tool-changed`。
- 僅記憶體內保存，不寫入設定檔。

- 已發佈為正式版 v1.0.48（main fast-forward，workflow_dispatch release_tag=v1.0.48）。

## v1.0.49（測試版）：序號 123/ABC、馬賽克工具

- 序號字母：`DrawingItem::Number` 新增 `letters: bool`（JSON 欄位 `letters`，預設 false）；`number_label(value, letters)`（native_drawing.rs）產生 1/2/3 或 A…Z、AA…；`OverlayState.number_letters`；`DrawingCommand::SetNumberStyle(rounded, letters)`；tauri 指令 `drawing_set_number_style(rounded, letters?)`。前端 store 新增 `numberLabel: "digits"|"letters"`，`drawing-toolbar-view.tsx` 新增 `number-label` 單元。
- 馬賽克：新增 `NativeTool::Mosaic`（"mosaic"），以 `DrawingItem::Shape { tool: Mosaic }` 儲存，沿用矩形的選取／移動／縮放邏輯（各 matches! 清單已加入 Mosaic）。繪製在新檔 `drawing_mosaic.rs`（由 native_drawing.rs `include!`）：第一次開始馬賽克手勢時 `mosaic_prepare` 用 `capture_screen` 凍結該螢幕（全域 `MOSAIC_SOURCES`，座標為相對 `OverlayState.bounds`），`draw_mosaic` 依方塊大小（`width*3` 限制 6–45）取平均色、`FillRect` 填色並以 `IntersectClipRect` 裁切。沒有馬賽克物件時下一次會重新擷取；Hide 時清除。
- 圓形選單：新增 `RADIAL_MOSAIC_SLOT = 21`，Select 扇區（index 10）分為 120–150°（框選）與 150–180°（馬賽克）；`radial_sector`、`hit`、`radial_slots`、`radial_action`、`draw_radial_icon` 已對應。
- 前端：`DrawingTool` 加入 "mosaic"、`MosaicIcon`、i18n「馬賽克」。
- 注意：Windows 專用程式碼無法在 Linux 編譯，需看 CI 結果。

## v1.0.50（正式版）：序號選項列高度與 123/ABC 文字色

- App.css：`.drawing-number-style button` 高度 24px 並設 `min-height:0; min-width:0; padding:0`（先前被全域按鈕最小高度撐高）；`.drawing-number-label` 的文字 `fill: currentColor`（原本用白色 fill，在淺色工具列上看不見），選取狀態僅改底色。

- 已發佈為正式版 v1.0.50（含 v1.0.49 的序號 123/ABC 與馬賽克；main fast-forward，workflow_dispatch release_tag=v1.0.50）。

## v1.0.51（正式版）：序號文字循環按鈕（123→ABC→羅馬）、外框色塊

- `DrawingItem::Number.letters: bool` 改為 `label: u8`（0/1/2），`number_label` 新增 `roman_numeral`；`drawing_set_number_style(rounded, label?: u8)`；JSON `label`（相容舊 `letters`）。前端 `NumberLabel = "digits"|"letters"|"roman"`，`drawing-toolbar-view.tsx` 改為單一循環按鈕。
- store version 14：舊版外框色（原預設白）migrate 時重設為黑；`.drawing-outline-swatch` 框線 1.5px rgb(0 0 0 / 60%)，disabled 不透明度 0.55。

## v1.0.52（正式版）：序號文字循環按鈕加寬

- App.css：`.drawing-unit > .drawing-number-label` 寬度 100%，按鈕與 svg 填滿；`drawing-toolbar-view.tsx` 的 svg viewBox 改 42x24、字級 16。

## v1.0.53（正式版）：修正序號文字模式未傳到繪圖端

- 前端 `screen-drawing.tsx` 呼叫 `drawing_set_number_style` 仍傳 `letters`（v1.0.51 後端改為 `label: Option<u8>`，Tauri 以 camelCase 對應，未知欄位被忽略而一律為 0）。改傳 `label`（0 數字／1 字母／2 羅馬）。注意：Tauri 指令改參數名時前端必須同步。

- 已發佈為正式版 v1.0.53（含 v1.0.51、v1.0.52；main fast-forward，workflow_dispatch release_tag=v1.0.53）。

## v1.0.54（正式版）：托盤選單、設定頁整理、寶藍主題

- 托盤選單（lib.rs / commands.rs / state.rs）：`toggle` 文字為「停止顯示鍵盤按鍵／顯示鍵盤按鍵」（`toggle_listener`、`set_tray_locale`、初始化三處）；原 `drawing` 項目（`TrayMenuItems.drawing`，id 改 `cursor-highlight`）為游標醒目效果切換，文字由 `cursor_highlight_label(is_chinese, active)` 決定，`commands::toggle_cursor_highlight` 翻轉 `cursor_keep_highlight`、呼叫 `set_cursor_settings` 並 emit `cursor-highlight-changed`，`pages/settings.tsx` 監聽後更新 `useKeyStyle.mouse.keepHighlight`；設定項目文字為「開啟設定視窗」。`set_cursor_settings` 結尾會更新托盤文字。
- 設定頁：新增 `components/settings/accordion.tsx`（`useAccordion` 一次只展開一個、`AccordionSection` 含箭頭）；`keycap.tsx`（預設展開 Preset）與 `appearance.tsx`（預設展開 Position）使用；`PresetColorPicker` 色塊 `h-3.5 w-6`；`drawing-toolbar.tsx` 的「繪圖工具主題」「自訂繪圖工具」各有 h2 標題，主題區塊移到圓形選單設定之前。
- 主題 `ocean`（id 不變）改為 Royal Blue：fill #1e62d8、accent #e8f0ff、selectedInk #1e62d8、divider #6b98e6（drawing-themes.json 前後端共用）；i18n「03 Royal Blue」→「03 寶藍色」。

- 已發佈為正式版 v1.0.54（main fast-forward，workflow_dispatch release_tag=v1.0.54）。

## v1.0.55（測試版）：箭頭／線條樣式、直尺、量角器

- 原生（`native_drawing.rs` + 新檔 `drawing_extras.rs`，`include!` 在 drawing_mosaic.rs 之後）：`NativeTool` 新增 `ArrowDouble`、`ArrowDot`、`LineDashed`、`LineMeasure`、`LineMeasureDashed`、`Ruler`（選擇用）、`RulerMm/Cm/M/In`、`Protractor`（兩份 enum 都要加）。`as_str` 把樣式變體映射回 `arrow`／`line`／`ruler`／`protractor`。樣式變體是一般的 `DrawingItem::Shape`，所以存檔、復原、移動、縮放、旋轉全部沿用既有邏輯。
- 樣式選擇：`DrawingCommand::SetExtraStyles(arrow, line, ruler)`（Tauri 指令 `drawing_set_extra_styles(arrow, line, ruler)`）。arrow 0 單邊（原錐形箭頭）/1 雙邊/2 圓點；line bit0=測量線、bit1=虛線；ruler 0 mm/1 cm/2 m/3 inch。`begin_drawing_at` 的通用分支以 `styled_tool` 轉成實際變體。
- 繪製：`draw_shape` 在錐形箭頭之後呼叫 `draw_extra_shape`。直尺為空心外框（寬 `RULER_THICKNESS`=52px）加刻度與數字，實際尺寸以 96 dpi 換算（1 mm = 3.78 px、1 inch = 96 px、公尺尺每 1 cm 一小格、每 10 cm 標數字）；量角器為半圓外框，每度刻度、每 10° 數字（外圈 0→180、內圈 180→0），rect-like（加入五處 rect-like 清單），可縮放旋轉。兩者皆不填色（避免遮住底下畫面）。
- 直尺流程：選直尺後第一次點擊設起點（`ruler_armed`，`active` 為預覽 Shape），滑鼠移動（不需按住）更新終點；第二次點擊（距離 ≥ 8px）呼叫 `ruler_second_click`。`on_left_button_up` 在 armed 時忽略；`SetTool`、`Hide` 會取消。量角器單擊即 `protractor_place`（預設半徑 180px，點擊處為基線中心）。
- 加入後：`insert_bottom_and_select` 把物件 `insert(0, …)`（最底層）、`record_change`、切到 `Select` 工具並選取該物件、發出 `drawing-tool-changed: select`（前端只更新本地狀態，不會再 invoke，所以選取不會被清掉）。AppState 的 `drawing_tool` 不更新（Select 不算最後使用工具）。
- 物件範圍：`drawing_bounds` 與 `drawing_selection_padding` 對尺／雙箭頭／測量線加大 padding（`extra_shape_bounds_padding`）。
- 前端：`drawing-tools.tsx` 新增 `ruler`（lucide Ruler）、`protractor`（自製圖示）；store 新增 `arrowStyle/lineKind/lineDash/rulerUnit`（merge/migrate 皆有 normalize，不需升 version）；`drawing-toolbar-view.tsx` 新增 `OptionGrid` 元件（箭頭 3 選 1 直列、線條兩組 2 欄、尺規單位 2×2）；`screen-drawing.tsx` 以 effect 呼叫 `drawing_set_extra_styles`；i18n 新增對應中文。
- 已知限制／假設：公𨤳＝公釐；實際尺寸以 96 dpi 為準（未讀取螢幕實際 DPI／縮放）；公尺尺在螢幕上很長（1 m ≈ 3780px）；尺規第二次點擊前的游標仍是十字游標，尺以預覽跟隨。
- Windows 專用程式碼無法在 Linux 編譯，需看 CI；新增單元測試 `ruler_units_and_extra_tools_map_to_their_names`。

## v1.0.56（測試版）：箭頭／形狀樣式、尺規背景、截圖多螢幕與 R 鍵

- 雙向箭頭修正：新的 `draw_arrow_line`（drawing_extras.rs）讓細桿在箭頭內 30% 處停止，不再超出尖端；箭頭頭部大小改為 `14 + 2.6*width`。
- 新增 `NativeTool` 變體（兩份 enum 都要加）：`ArrowDashed`、`ArrowDoubleDashed`、`ArrowDotDashed`、`PolyArrowEnd`、`PolyArrowEndDashed`、`RectangleDashed`、`EllipseDashed`、`RulerMmF/CmF/InF`（不透明白底）、`ProtractorF`；移除 `RulerM`（公尺）。矩形類清單（旋轉框、命中測試、邊界）都已補上 Dashed 與 `ProtractorF`。
- 存檔名稱：`as_str` 仍把樣式變體映射回基本工具（偏好設定用），JSON 存檔改用 `save_tool_name`／`parse_save_tool`（如 `arrow-dot-dashed`、`ruler-cm-fill`），舊檔仍可讀。
- `drawing_set_extra_styles(arrow, arrowDash, line, ruler, shapeDash, rulerFill)`：arrow 0 單邊/1 雙邊/2 圓點/3 折線；ruler 0 mm/1 cm/2 inch；其餘 0/1。
- 折線箭頭：`poly_start`／`poly_click`／`finish_poly`。每次點擊加一段 `Line`（或 `LineDashed`）並共用 group，連點兩下（點在最後一個節點 10px 內）結束，最後一段改成 `PolyArrowEnd(Dashed)`（細桿＋箭頭）。重用 `ruler_armed` 讓滑鼠移動預覽，整段只記一筆復原；切換工具或隱藏時自動結束。
- 尺規／量角器背景：透明（空心）或不透明白色（`fill_polygon_aa` 白色）；預設不透明。前端 `rulerBg`。尺規單位只剩 mm／cm／in（舊設定的 m 會被正規化為 cm）。
- 前端：箭頭 4 種兩個一行＋實線/虛線；矩形、圓形實線/虛線；線條種類改斜線圖示、樣式維持橫線圖示；尺規單位三選一＋背景選項；量角器背景選項。store 新增 `arrowDash`、`shapeDash`、`rulerBg`。
- 截圖：`snip_capture` 現在以所有螢幕的外接矩形（`all_surfaces_rect`）為範圍，選取視窗跨所有螢幕（開啟 JSON 背景時仍只用單一螢幕）。選取視窗按 R 套用上一次範圍（`localStorage` 的 `keyviz-snip-last-region`，影像像素，依目前版面夾限）。
- 截圖後 Windows 工作列無法點按：未能在本機重現，推測是全螢幕 topmost 視窗讓工作列被降層。`snip::close_selection` 在關閉後呼叫 `restore_taskbar`（對 `Shell_TrayWnd` 與 `Shell_SecondaryTrayWnd` 重新 `SetWindowPos(HWND_TOPMOST)`）。需使用者實測確認。
- Windows 專用程式碼無法在 Linux 編譯，需看 CI；測試 `ruler_units_and_extra_tools_map_to_their_names` 已更新。

## v1.0.57（測試版）：量角器背景與截圖 R 鍵

- 量角器背景無效的原因：`protractor_place`（`drawing_extras.rs`）放置時固定建立 `NativeTool::Protractor`（無底色），從未使用 `ProtractorF`。改為 `state.ruler_fill` 為真時建立 `ProtractorF`。已放置的量角器不會因之後切換背景選項而改變。
- 截圖「重複上一次範圍」快速鍵由 B 改為 R（`src/pages/snip.tsx`、`src/lib/i18n.ts` 提示文字）；v1.0.56 段落中的 B 鍵敘述已同步改為 R 鍵。
- 驗證：Linux 只能編譯 stub，Windows 實際繪製以 CI 與實機為準。

## v1.0.58（測試版）：截圖 R 鍵歷史、設定、工作列重新同步

- 使用者回報：截圖後滑鼠移到 Windows 工作列仍無法點按，切換到其他工具再切回游標或關閉工具列才恢復。推測是截圖視窗關閉後繪圖層的輸入視窗／z-order 狀態未重整。新增 `DrawingCommand::ResyncAfterSnip`（`native_drawing.rs`；`resync_after_snip()`，stub 為空），做 `ReleaseCapture` + `sync_input_surface_visibility` + `replace_tool_cursor` + `apply_command_inner_raise` + `refresh_overlay`，由 `snip::close_selection` 在 `restore_taskbar()` 之後呼叫（`try_state`/`try_lock`，避免死鎖）。未能在 Linux 驗證，需實機回報。
- 歷史範圍：store 新增 `snipHistory`（1–50，預設 10，`normalizeSnipHistory`），設定頁 `settings/drawing-toolbar.tsx` 在「預設儲存位置」下新增數字輸入。`snip_start` 新增 `history` 參數，經視窗網址 `?mode=snip&history=N` 傳給 `snip.tsx`。歷史存在 `localStorage` 的 `keyviz-snip-history`（影像像素，新→舊，相同範圍去重），R 鍵每按一次往更舊的一筆（索引存在元件 ref，每次開啟截圖視窗從最新開始），到底顯示「沒有更早的範圍了」。舊的 `keyviz-snip-last-region` 不再使用。
- 截圖按鈕提示（`drawing-toolbar-view.tsx`）加入 R 鍵說明；i18n 已補。

## v1.0.59（正式版）：關閉全部便利貼、截圖後工作列（第三次嘗試）

- 新增 `snip_note_close_all`（`snip.rs`、`lib.rs` 註冊）與 `pin-note.tsx` 的「關閉全部釘選的便利貼」按鈕（Trash2 圖示，位於取消釘選旁）。
- 工作列問題（游標狀態截圖後工作列無法點按，切換工具再切回游標或關閉工具列才恢復）：v1.0.58 的 `ResyncAfterSnip` 在 `close_selection` 內立即送出，但 `window.destroy()` 非同步，視窗尚未真的消失；且游標狀態下 `sync_input_surface_visibility` 對本來就隱藏的輸入視窗是 no-op，與「切換工具」實際流程（輸入視窗先 SW_SHOWWINDOW|TOPMOST 再 SW_HIDE）不同。改為：`close_selection` 啟動執行緒，延遲 200ms 與 700ms 各呼叫一次 `restore_taskbar()` + `resync_after_snip()`；`ResyncAfterSnip` 在 `click_through` 時暫時設 false 呼叫 sync（顯示輸入視窗）再設回 true（隱藏）。根本原因仍未能在 Linux 上確認，需實機回報；若仍無效，下一步可考慮在截圖期間不對 input/display 視窗設 `WDA_EXCLUDEFROMCAPTURE`（`capture_screen`）或改以 `SetWindowPos` 重新排列工作列 z-order。

- 已發佈為正式版 v1.0.59（含 v1.0.55～v1.0.58；main fast-forward，workflow_dispatch release_tag=v1.0.59）。使用者實測確認截圖後工作列問題已修好。

## v1.0.60（測試版）：截圖歷史影像（webp）與 , . 快速鍵

- `snip.rs`：新增 `history_push`（寫 `capture_history_01.webp`，舊檔 NN→NN+1，超過 `limit` 刪除，`HISTORY_LOCK` 保護）、`history_read`、`remember_capture`（`snip_action` 的 png／copy／pin 都會在背景執行緒存一份；json 不存）、命令 `snip_history_image(number)`（`lib.rs` 已註冊）。資料夾固定為系統「下載」（`app.path().download_dir()`），不跟「預設儲存位置」設定。上限 `HISTORY_LIMIT` 由 `snip_start` 的 `history` 參數設定（1–50，預設 10）。WebP 以新增依賴 `image-webp 0.2`（無損）編碼；單元測試 `capture_history_keeps_newest_first_and_limit`。
- `snip.tsx`：逗號／句號（`event.key` 或 `event.code`）切換 `viewNumber`（0＝凍結畫面，n＝第 n 張歷史），歷史影像以 `.snip-history` 蓋層置中顯示（不攔截滑鼠，仍可框選）；沒有更早的會顯示「沒有更早的截圖了」。
- 說明文字：i18n 英文鍵與中文已更新（設定頁說明、工具列按鈕提示、框選提示）。

## v1.0.61（測試版）：歷史截圖位置、結束清除、儲存提醒開關

- 歷史資料夾：`snip.rs` 的 `HISTORY_DIR`（`snip_start` 傳入的 `dir`）→ `export_directory`。每張影像旁新增 `capture_history_NN.json`（`HistoryMeta{left,top,width,height}`，螢幕座標），與 webp 一起平移／刪除。新命令 `snip_history_info`（回傳相對於目前凍結畫面的像素位置）、`snip_history_action`（pin／copy，解碼 webp 後不再寫入歷史）。R 鍵改用 `snip_history_info(n)`，不再使用 localStorage `keyviz-snip-history`（因此「存成 JSON」不再記錄範圍）。位置超出目前畫面時前端置中縮放。
- 新增 `confirm.rs`：自製確認視窗（`mode=confirm`，`src/pages/confirm.tsx`；命令 `confirm_dialog` / `confirm_dialog_info` / `confirm_dialog_answer`），因為外掛對話框沒有核取方塊；按 X 視為第二個按鈕。結束流程 `request_quit`（系統匣 quit 與設定視窗關閉選「是」）：有歷史檔才詢問；勾選「不再顯示」時由後端 emit `exit-prefs`，設定視窗（唯一寫入者）更新 `askClearOnExit`/`clearOnExit` 並等 1.5 秒讓 store 存檔。設定視窗以 `set_exit_prefs` 把設定與已翻譯文字推給後端。
- 儲存提醒：`screen-drawing.tsx` `saveScreen` 改用 `confirm_dialog`；勾選後 emit `save-dialog-pref`，設定視窗接收並寫入 `showSaveDialog`（store 同步到其他視窗）。關閉時以 `setOperationHint` 顯示「已儲存: 檔名」。
- 設定頁：一般（`askClearOnExit` 開關，位於顯示／隱藏快速鍵與螢幕繪圖快速鍵之間）、繪圖工具列（`showSaveDialog` 開關，位於截圖範圍歷史記錄之後）。
- 未實機驗證：自製視窗在系統匣觸發時的焦點／置頂行為、結束時 store 是否來得及存檔。

## v1.0.62（測試版）：對話框空白修正、截圖提示位置、單一位置檔

- 對話框空白原因：`capabilities/default.json` 的 `windows` 沒有 `confirm-*`，新視窗無法載入 store 外掛（`storage.ts` 頂層 await）。已加入。
- 截圖提示位置：`snip.rs` 新增 `cursor_monitor_rect()`（`GetCursorPos`+`MonitorFromPoint`，非 Windows 回傳 None），`open_selection_window` 把該螢幕相對截圖視窗的位置以 `&hint=x,y,w,h` 傳給 `snip.tsx`；提示在該螢幕右上角（最寬 360px、自動換行），通知與歷史截圖說明在右下角。`snip_start` 的 `history` 參數目前僅用於寫入上限（`HISTORY_LIMIT`），網址不再帶 `history`。
- 位置記錄：改為單一 `capture_history.json`（`Vec<HistoryMeta>`，最新在前，`history_push` 更新並截到 limit；`history_meta(n)` 取第 n 筆；清除時一併刪除）。限制：記錄以順序對應 `capture_history_NN.webp`，若使用者手動刪除或改名其中的 webp，位置可能對不上。

## v1.0.63（正式版）：「存成 JSON」也記入歷史截圖

- `snip.rs` `snip_action` 的 `"json"` 分支新增 `remember_capture`（與 png／copy／pin 相同，影像為 `region_rgba`）。

- 已發佈為正式版 v1.0.63（含 v1.0.60～v1.0.62；main fast-forward，workflow_dispatch release_tag=v1.0.63）。

## Mac 版（claude-mac-1.0.64 分支，僅 macOS，Windows 路徑不變）
- 第一階段：截圖＋釘選。`snip.rs` 的 `capture_screen_mac`（`#[cfg(target_os="macos")]`）用 `/usr/sbin/screencapture -x -R` 逐螢幕擷取後拼成 `SnipSession`，其餘選取視窗／儲存／複製／釘選／歷史沿用共用程式碼。
- 需要「螢幕錄製」權限；App 未簽署，首次需「仍要打開」。尚未在實機驗證，待虛擬 Mac 回報。
- 後續：第二階段基本繪圖工具列（canvas 覆蓋層）、第三階段進階工具。
- 第二階段（Mac 基本繪圖）：`src-tauri/src/app/mac_drawing.rs`。每個螢幕一個透明置頂 webview（`index.html?mode=drawing&i=N`，label `drawing-canvas-N`），用 `screen-drawing.tsx` 的畫布模式繪製；工具列透過 `drawing-command` 事件控制（tool/color/width/clear/undo/redo）。復原／重做為跨螢幕全域堆疊（畫布完成筆畫後呼叫 `mac_drawing_push`）。pointer/select 工具時畫布 `set_ignore_cursor_events(true)` 讓滑鼠穿透。視窗層級：畫布 3（floating）、工具列 25、截圖選取與便利貼 26。支援工具：筆、橡皮擦、直線、箭頭、矩形、橢圓、文字、編號、勾、叉；
- 第三階段：圓形選單、折線箭頭、尺、量角器、馬賽克、存 PNG。
- 第四階段：選取物件（點選／框選／拖曳移動／八個控制點縮放／上方旋轉鈕（Shift 每 15°；點狀工具直接轉點，其餘存 rot）／滾輪縮放／編號 +- 按鈕／Delete 刪除所選、改色套用到所選；畫布端以動作式歷史〔add/delete/move/recolor〕支援復原重做，每個動作仍呼叫 `mac_drawing_push` 保持全域堆疊一致）、Alt 單按切換「物件編輯」（`hoverEditRef`，任何繪圖工具下點到物件即選取移動）、存成 JSON（`export_json`：畫布回傳 `collect` 結果→乾淨螢幕截圖〔暫時隱藏工具列與畫布〕＋ `canvasDrawings`；沿用 `keyviz-drawing` 外層格式，Windows 版讀取時只會看到圖片）、開啟 JSON（`open_json`：還原背景圖與物件，之後存檔覆寫原檔並關閉；釘選用的區域 JSON 仍開成便利貼）、螢幕放大鏡（`set_zoom`：畫布顯示快照放大，滾輪調倍率，Esc 離開）。選取狀態由 `mac_drawing_selection` 回報，`delete_selection_or_clear` 依此決定刪選取或清除。
- 第五階段：按鍵顯示與游標醒目圈（`mac_overlays.rs`）。Windows 用原生視窗繪製，Mac 原本是空殼；現在各用一個透明、可點穿、層級 1000 的 webview（`index.html?mode=keys` / `mode=cursor`，label `key-overlay-web` / `cursor-overlay-web`，頁面在 `src/pages/mac-overlays.tsx`）。`NativeKeyOverlay::update/hide` 與 `NativeCursorOverlay::update` 的非 Windows 版本轉呼叫 `mac_overlays`；按鍵需要「輸入監控／輔助使用」權限。右鍵圓形選單改成 Windows 版配置（`radial-menu.tsx`）；放大模式可用繪圖工具（視窗固定、游標靠邊時平移），滾輪可縮回 1 倍。
- 設定視窗「Mac 權限」分頁（僅 Mac 顯示，`mac-permissions.tsx`）：列出螢幕錄製／輸入監控／輔助使用／隱私權與安全性各需要的功能，按鈕呼叫 `open_mac_privacy` 以 `open x-apple.systempreferences:com.apple.preference.security?Privacy_*` 開啟對應頁面（只允許固定四種 pane）。

## v1.0.64 正式版
- 已發佈為正式版 v1.0.64（含 Mac 版；main fast-forward，Windows 以 workflow_dispatch release_tag=v1.0.64 發行，Mac 以 `Build macOS app` 的 release_tag=v1.0.64 附上 .dmg）。Windows 雙向／折線箭頭尖端修正已完成（`drawing_extras.rs` 的 `draw_arrow_line`：線段縮到箭頭底部、箭頭加大）。
- 待辦：無。

## v1.0.65
- 見 `release-notes-v1.0.65.md`。分支 `claude-fix-1.0.65`（Windows／Mac 共同建置）。工具列方向記憶：`drawing_toolbar.ts` 新增持久化 `lastEdge`（top/bottom/null），`handleToolbarDrag` 記錄，`screen-drawing.tsx` 開啟時（mount 與 `drawing-toolbar-reset-orientation`）優先套用；設定「開啟位置」`setSide` 會清除。已發佈為正式版 v1.0.65（main fast-forward，Windows 與 Mac 皆以 workflow_dispatch release_tag=v1.0.65 發行）。

## v1.0.66（開發中，分支 claude-fix-1.0.66）
- 局部放大（Windows）：`drawing_lens.rs`（以 BitBlt+StretchBlt 取游標周圍畫面，點陣遮罩成圓形／圓角矩形，UpdateLayeredWindow 顯示；視窗設 WDA_EXCLUDEFROMCAPTURE 避免拍到自己）。設定 `zoomShape`（full/circle/rounded）→ `set_zoom_lens_shape`；`ZoomSession.lens` 為 Some 時沿用 live 流程（不擋輸入、Ctrl+滾輪／滾輪調倍率）。Mac 尚無局部放大。
- 序列號工具游標改為純十字（`create_tool_cursor` Number → None）。
- 尚未實機測試。
- JSON 互通：新增 `src-tauri/src/app/json_convert.rs`（`mac_to_shared` / `shared_to_mac`，有單元測試）。Mac 匯出同時寫 `drawings`（共用）與 `canvasDrawings`（Mac 無損）；Mac 開檔優先 canvasDrawings，否則由 `drawings` 轉換；Windows 開檔若 `drawings` 為空則由 `canvasDrawings` 轉換。擴充版 v0.3.4 已自行支援兩種寫法。Mac arrow `style.arrow` 2 = 尾端圓點（Windows 的 arrow-dot）。

### v1.0.66 追加
- `drawing_lens.rs`：`exclude_ring_from_capture` 在 lens 存活期間對 `KeyvizNativeCursorOverlay` 視窗設 WDA_EXCLUDEFROMCAPTURE，destroy 時還原。
- Mac lens：`mac_drawing.rs` 的 `zoom_lens`（0/1/2）；前端 `lensRef` + `drawLens`（screen-drawing.tsx），`zoom` 指令帶 `lens: "circle"|"rounded"`，指標座標來自 `zoomPointer`。lens 模式不切換工具、pointer 工具仍可穿透。
- Windows `on_mouse_wheel`：`NativeTool::Select` 也可用滾輪縮放選取物件。
- 放大鏡形式切換鈕在 `drawing-toolbar-view.tsx`（zoomShape / onCycleZoomShape），設定頁已移除。Windows lens 視窗四周加 `LENS_MARGIN`=16px 透明邊給陰影；倍率標籤 `badge_until` 3 秒；Mac `drawLens` 同步（`badgeUntil`）。
- 全螢幕放大：`zoom_tick` 在游標位於 `toolbar_passthrough` 內時凍結視角（邊緣平移會把貼邊的工具列推出視野）。形式選項改為 OptionGrid（zoomActive 時顯示），切換時前端先關再開放大鏡。
- Mac：zoom 指令一律先清除 zoomRef/lensRef 並遞增 zoomGenRef（舊的非同步擷取作廢），修正全螢幕⇄局部切換後殘留狀態導致無法切回。

### v1.0.67 工具快速鍵
- `src/lib/tool-hotkeys.ts`：`hotkeyTools`（可見、非 pointer／text 的繪圖工具，前 12 個）、`hotkeyToolForCode`、`hotkeyToolForSlot`。實體鍵位判斷（Digit/Numpad/Minus/Equal/KeyT）。
- Mac：`screen-drawing.tsx` canvas `keydown` 直接 `drawing_set_tool`。Windows：`native_drawing.rs` `on_key_down` 以掃描碼／VK 算 slot（-1=T），`emit_to("drawing-toolbar","drawing-hotkey",{slot})`，工具列頁面 listener 換算並 `drawing_set_tool`。
- 觸發條件：非 Pointer 工具、非文字編輯、無進行中繪製、無修飾鍵、非長按。
- `DRAWING_TOOLS` 預設順序 text 移到 line 之後（只影響新安裝／未自訂者）。按鈕角標 `.drawing-hotkey-badge`。
- 工具操作提示：store `toolHints`（預設 true）、`src/lib/tool-hints.ts`（每工具一句，英文 key + i18n）、`drawing-tool-changed` listener（僅工具列頁）顯示 4 秒 operationHint；設定頁 general.tsx 有開關。

### v1.0.68 多國語言
- `src/lib/i18n.ts`：`Locale` = en/zh-TW/zh-CN/ja/ko；`LocalePreference` = auto 或固定語言（預設 auto）。`detectSystemLocale()` 依 `navigator.languages`（zh-Hant/TW/HK/MO→繁中，其餘 zh→簡中）。persist key `keyviz-locale` v1，舊格式 `{locale}` migrate 為固定語言。
- 字典：`i18n-zh-cn.ts`（OpenCC 轉換+人工修正）、`i18n-ja.ts`、`i18n-ko.ts`（各 387 key，缺漏回退英文）。ja/ko 為 AI 翻譯，建議母語者校閱。
- `locale-toggle.tsx`：地球圖示下拉，「跟隨系統」+ 5 語言。
- Rust 托盤：`lib.rs` `TrayStrings`/`tray_strings(locale)` 支援 5 語言；`set_tray_locale` 在 locale 變動時由前端呼叫。
- Windows 快速鍵修正：覆蓋層不一定擁有鍵盤焦點，WM_KEYDOWN 路徑收不到。`event.rs` 的 `start_clear_shortcut_poller` 加入以 GetAsyncKeyState 邊緣偵測 1…0 - = T，經 `native_drawing::hotkey_allowed()`（非文字編輯、非繪製中、非 Pointer）後 emit `drawing-hotkey`（與原路徑並存，設定同一工具為冪等）。
- 快速鍵三條路徑（皆送到工具列頁換算工具，同一工具略過）：①`event.rs` 全域監聽 `tool_hotkey_slot`（Windows／Mac，不受焦點影響；Mac 需「輸入監控」權限）②工具列網頁自己的 `keydown`（點過工具列後焦點在這裡，不需權限）③畫布（Mac canvas keydown／Windows WM_KEYDOWN＋輪詢）。Mac 文字編輯中由 `mac_drawing_set_editing` 擋下。
- 工具提示改為獨立小視窗 `tool-hint`（`tool_hint.rs` + `pages/tool-hint.tsx`）：工具列視窗與工具列同大，橫向時原提示（bottom:-18px）會被裁掉。頁面量測文字後呼叫 `tool_hint_place` 定位（不搶焦點），計時由 Rust 控制。橫向時其他 operationHint 也走這裡。
- v1.0.69 = v1.0.68 測試版同一份程式，只改版號（1.0.68 前後建置過數次，無法分辨）。已在 GitHub macos-latest runner 實機驗證：以 CGEvent 模擬點擊／按鍵，1～5、數字鍵盤 1、T、畫線後按 3 皆切換工具並顯示提示。
- v1.0.70：「工具操作提示」開關由 general.tsx 移至 drawing-toolbar.tsx（圖示大小與工具列顏色之間）。使用者已實測 1.0.69 的快速鍵與提示在 Windows、Mac 皆正常。
- v1.0.70 為正式版（1.0.67～1.0.69 僅測試，未發佈）。

### v1.0.71 截圖釘選快速鍵
- `tool-hotkeys.ts` 改為 `hotkeyItems`（含 "snip"，排除 pointer/text/zoom），預設順序 snip 在 ruler 前。Mac 畫布按到 snip 時 emit `drawing-radial-snip` 交給工具列頁。
- 同一按鍵可能由多條路徑送達：`snip_start` 以 `STARTING` 旗標只執行一次。`hotkey_allowed()` 在 `snip_active()` 時回 false。截圖前先 `tool_hint::hide`（有顯示時等 80ms）。
- Mac `radial_consumes_close()` 原本固定 false，全域監聽收到 Esc 會直接結束繪圖；改接 `mac_drawing::consumes_close()`（截圖／文字編輯／環形選單＋關閉後 500ms）。
