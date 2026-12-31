# 檔案支配者

自 v1.0.10 起，「覽得找」更名為「檔案支配者」。原有的設定、標籤和更新來源沿用不變，Windows 安裝路徑仍使用 `comic-manager`。

本地桌面應用程式，以**標籤系統**取代傳統資料夾分類，管理大量檔案（壓縮包、圖片、影片等），並提供即時縮圖預覽與批次操作。基於 **Tauri v2 (Rust) + Vue 3** 建構，無需伺服器，所有資料完全本地儲存。

[![版本](https://img.shields.io/github/v/release/ml0427/Custom-tag-preview-software?color=orange)](https://github.com/ml0427/Custom-tag-preview-software/releases/latest)
![平台](https://img.shields.io/badge/platform-Windows-blue)
![框架](https://img.shields.io/badge/Tauri-v2-purple)

---

## 檔案管理操作

- Ctrl+T 開首頁，Ctrl+N 在新視窗打開目前位置，Ctrl+Tab 切換分頁，Ctrl+W 關分頁。Ctrl+L 輸入路徑，Alt+↑ 回上一層。設定可選擇啟動位置或還原工作階段。
- 目錄搜尋預設包含子目錄，依名稱與備註逐批顯示。切換至標籤側欄可跨目錄搜尋。單擊選取標籤，Ctrl、Shift 多選，雙擊套用條件。分組可以巢狀排列，一個標籤可加入多組。
- 拖放預設同碟搬移、跨碟複製。拖回原資料夾會保留選取，不會啟動搬移。按住 Ctrl 拖回原資料夾可建立副本。Shift 強制搬移，Alt 建立捷徑。右鍵選單使用 Windows Shell，檔案支配者功能集中於子選單。
- 目錄和標籤頁預設使用「詳細資料」，搜尋沿用目前的檢視。已儲存的個別檢視與「套用至子目錄」設定會保留。
- 在「檢視 → 預覽窗格」開關右側窗格。單選時，窗格上方預覽檔案，下方顯示標籤、備註與檔案資訊。「編輯」可依資料夾管理模式修改資料或選擇 ZIP／CBZ 內的圖片作為封面。
- 多選時，預覽窗格會顯示統計、共同標籤及批次貼標功能。工具列的「快速貼標」會直接開啟同一窗格並聚焦標籤搜尋。底部狀態列顯示選取數量，按 × 取消選取。
- 拖著標籤停在「目錄」，右側會顯示上次的資料夾。停在左側其他資料夾可預覽內容，再放到右側的檔案上。放到多選中的一筆會套用至整組，取消拖曳會返回原畫面。也能反向將檔案拖到「標籤」裡的標籤名稱上。
- Ctrl+Z 復原，Ctrl+Y 重做。視窗共用最近 50 筆支援的操作，程式結束後清空。第三方選單與外部程式的改動不在復原範圍。跨碟搬移與取代可能需要額外空間保留暫存資料。請讓進行中的傳輸完成或取消後再結束程式。

## 功能概覽

### 瀏覽與收藏

從本機磁碟或快速存取開啟資料夾，直接瀏覽當層內容。可切換列表及縮圖、讀取 ZIP／CBZ、預覽圖片或重新命名。縮圖按需載入，收藏資料夾不會自動為所有檔案貼標籤。

### 資料夾管理

在「目錄」開啟資料夾後，點選左下方「資料夾管理」調整目前位置或查看已個別設定的資料夾，或在資料夾或目錄空白處按右鍵，選「檔案支配者 → 資料夾管理」。子資料夾繼承最近一層的設定，可單獨指定模式，選「改回繼承」即可取消個別設定。

| 模式 | 標籤、備註及自訂封面 | 預設縮圖 | 自動規則 |
| --- | --- | --- | --- |
| 純瀏覽（預設） | 唯讀，不建立或修改 .ctp | Windows 原生 | 關閉 |
| 僅儲存標籤 | 可手動寫入 .ctp | Windows 原生 | 關閉 |
| 完整管理 | 可寫入 .ctp | 按需建立 .ctp 縮圖快取 | 依資料夾規則執行 |

先前手動選取的封面仍會顯示，切換回純瀏覽會保留原有標籤及快取。升級後若要繼續自動套用規則，請將收藏根目錄設為「完整管理」。管理設定存於本機並依路徑比對，搬移到新位置後請確認該位置的設定。

### 設定與主題

- 左下角「主題」可切換六種配色。拖動滑桿或輸入 12–24 px 的整數調整基準字級，總管與設定視窗會同步。舊版小、中、大對應 14、16、18 px。
- 左下角「設定」開啟獨立視窗，管理啟動位置、還原分頁、記住視窗位置與大小和程式更新。底部「進階」可展開診斷日誌。
- 工具列「檢視 → 顯示」可切換副檔名、隱藏項目和受保護的系統檔案，或跟隨 Windows 設定。

### 標籤與搜尋

標籤頁未選條件時會顯示索引內所有已貼標籤的檔案及資料夾。可用包含全部、包含任一、排除或關鍵字篩選，並儲存篩選條件。支援快速貼標、常用排序及管理空標籤。

在「標籤 → 標籤規則」建立、測試或編輯規則集。在「標籤 → 更多 → 清理空標籤」確認後清理沒有連結任何檔案或資料夾的標籤。索引不完整時請先重建索引。

### 規則與異動確認

- 資料夾可指定規則集、選擇向下繼承，子目錄可覆蓋或停用。預設套用至既有檔案，通常只補缺少的標籤。若勾選清除所有標籤，手動加入的標籤也會清除，建議先預覽。
- 在程式內改名時，若規則結果有變化，可同步差異、只新增或保留原標籤。外部搬移或更名可在目錄畫面比對並確認。
- 全域標籤改名僅更新已知且可寫的位置。離線或無法寫入的項目需另外處理。

## 資料位置與移轉

每一層的隱藏資料夾 `.ctp` 包含該層資料夾自身和直屬檔案的 `metadata.json`，以及按需要建立的 `thumbnails/`。整個目錄搬移或備份時請一併保留隱藏資料夾。唯讀時仍可瀏覽，無法儲存的修改不會轉存到其他位置。請避免在多台裝置同時編輯。

本機應用程式資料目錄保存 `folder-modes.json`、`tags.json`、`rules.json`、`history.json` 和 `search.index`。快速存取、釘選及儲存篩選等偏好由 WebView 保存。從其他電腦複製目錄後，可進入該層或用右鍵重建整個目錄樹的搜尋索引。索引損壞時可選擇重建範圍並取消作業。重建只能讀取現存的標籤檔，無法復原已遺失的 `metadata.json`。

新版不會自動匯入舊版 `comic.db`。如需保留先前整理的資料，請依照[獨立移轉工具說明](tools/migrate/README.md)先預覽和核對範圍。此工具需另備 Python 3.10 以上版本。即使使用舊庫副本，寫入時仍會依照庫內記載的路徑修改原始資料夾。

### 一次性舊資料清理

主視窗啟動時若找到舊版資料庫、舊縮圖快取或可辨識的舊版程式圖示，會列出檔案數、總大小和備份位置。沒有舊資料就不顯示提示。

- **保留舊資料**（或 Esc）會保留原檔，以後不再詢問。還沒移轉或無法確認標籤完整時，請選這項。
- **備份並清除**會先在 `%APPDATA%\com.comic.manager.software\backups` 建立獨立 ZIP，逐檔核對內容，再移除清單內的舊檔。若有舊資料庫，須先勾選確認。這個動作不會移轉標籤，也不會清掉現有的 `.ctp`、設定、索引或既有備份。手動指定舊圖示的捷徑可能需要重新選擇圖示。
- 備份或驗證失敗會保留原檔。清除途中若有檔案遭鎖定，程式會停止並顯示備份位置。需要還原時，先關閉程式，從 ZIP 的 `Roaming` 和 `Local` 取出所需檔案，分別放回 `%APPDATA%\com.comic.manager.software` 和 `%LOCALAPPDATA%\com.comic.manager.software`。

---

## 主題

| 主題 | 代號 | 特色 |
|------|------|------|
| Obsidian · Amber | `obsidian` | 深黑 + 琥珀金（預設） |
| Forge · Industrial | `forge` | 深灰 + 橙紅工業風 |
| Parchment · Archive | `parchment` | 米黃暖色復古風 |
| Phosphor · Terminal | `phosphor` | 純黑 + 螢光綠終端機風 |

---

## 技術棧

| 層 | 技術 |
|----|------|
| 桌面框架 | [Tauri v2](https://v2.tauri.app/) (Rust) |
| 前端 | [Vue 3](https://vuejs.org/) + Vite + TypeScript |
| 狀態管理 | [Pinia](https://pinia.vuejs.org/) |
| 本機儲存 | 資料夾 JSON、可重建的搜尋索引、WebView 偏好 |
| 樣式 | Vanilla CSS + CSS Design Tokens（4 主題系統） |

---

## 開發

### 環境需求

- [Node.js](https://nodejs.org/) 18+
- [Rust 工具鏈](https://www.rust-lang.org/)（`rustup` 安裝）
- Windows：需安裝 [C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)

### 安裝依賴

```powershell
npm install
```

### 開發模式

```powershell
npm run tauri:dev
```

### 打包發佈

```powershell
npm run tauri:build
```

`npm run tauri:build` 會先停止已啟動的本專案 Tauri app 或 dev server，再開始打包。產出安裝檔位於 `src-tauri/target/release/bundle/`。

---

## 專案結構

```
src/
  components/           # UI 元件
    ActivityBar.vue     # 側邊導航 + 主題切換
    ItemGallery.vue     # 主畫面（列表/格子切換、多選、批次操作）
    FileExplorerTable.vue  # 列表檢視（虛擬捲動、欄位設定）
    ThumbnailGridView.vue  # 縮圖格子檢視
    TagSidebar.vue      # 標籤篩選側欄
    PreviewPane.vue     # 右側預覽面板
    ItemDetailModal.vue # 詳情 / 標籤編輯 Modal
    RebuildDialog.vue   # 索引重建
    ExternalChangesDialog.vue # 外部異動確認
    ...
  composables/          # 共用邏輯
  stores/
    themeStore.ts       # 主題管理（Pinia）
  api.ts                # Tauri IPC 封裝層
src-tauri/src/
  commands.rs           # Tauri command 實作（前後端橋接）
  storage.rs            # 資料夾紀錄與本機索引
  models.rs             # 資料結構定義
  thumbnail_cache.rs    # 依資料夾快取縮圖
  zip_utils.rs          # ZIP/CBZ 封面擷取
tools/migrate/          # 獨立的舊版資料移轉工具
scripts/
  stamp-build.cjs       # 自動更新版本號 + build 時間戳
src-tauri/
  app-icon.svg          # 應用程式圖示原始檔（512×512 SVG）
  icons/                # 各平台尺寸圖示（由 tauri icon 生成）
```

---

## 授權

私有專案，未經授權不得轉載或商業使用。
