# Soulshale Control (`soulshale-gui`)

> Native cross-platform **Rust** desktop control utility & headless CLI launcher for **Soulshale** Minecraft servers — zero WebView, single lightweight executable.
>
> Trình điều khiển desktop **Rust thuần** & CLI launcher không giao diện cho máy chủ Minecraft **Soulshale** — không WebView, 1 file thực thi gọn nhẹ.

---

## Screenshots / Ảnh chụp giao diện

| Overview (Dark • EN) | Configuration (Light • VI) |
| :---: | :---: |
| ![Overview Dark EN](docs/screenshots/overview-dark-en.png) | ![Config Light VI](docs/screenshots/config-light-vi.png) |

| Console (Dark • EN) | Plugins Inspector (Dark • EN) |
| :---: | :---: |
| ![Console Dark EN](docs/screenshots/console-dark-en.png) | ![Plugins Dark EN](docs/screenshots/plugins-dark-en.png) |

---

## English

### Features
- **Overview Dashboard**: Live KPI cards (Status/Uptime, TPS, CPU, RAM, Players), custom vector sparkline charts with hover readouts, Quick Actions, Server Info, and clickable Recent Warnings & Errors feed.
- **Console**: ANSI + Minecraft `§` color parsing, level filter chips (`All` / `Info` / `Warn` / `Error`), live search highlighting, auto-scroll pin, copy/export log, command history (`Up`/`Down`), and `Tab` autocomplete for Soulshale native commands (`as`, `wm`, `pc`, `ba`, `mp`, `ph`, `mcmmostats`, `chunky`, `soulshale pregen`, `soulshale plugins`).
- **Configuration**: Full-width 2-column grouped layout, search/filter keys, **Form ↔ Raw Editor** modes for both `server.properties` and `soulshale.toml`, masked `rcon.password` with eye toggle, live validation, and unsaved-changes guard modal on tab/folder switch or window close.
- **Plugins**: Supports Java (`.jar`), Soulshale Rust native (`.dll`/`.so`/`.dylib`), and WASM (`.wasm`). Drag-and-drop install anywhere onto the window, master-detail inspector with filtered per-plugin logs, Open Bukkit hot-reload/enable/disable/load, and PermCore Web Editor launcher.
- **Players**: Searchable online player list with quick moderation actions (`OP`/`Deop`, `Kick`, `Ban`, `Gamemode`, `Teleport`, `Whisper`).
- **Worlds & Backups**: Cross-platform `.tar.gz` backup creation and safe restore (pre-restore safety backup + offline check), plus integrated **ChunkForge** pre-generator & trim controls.
- **Extensible i18n**: Built-in **English (`en`)** and **Vietnamese (`vi`)** embedded directly into the binary via `include_str!`. Drop additional `*.toml` translation files into `<server_dir>/locales/` or `<exe_dir>/locales/` to add or override any language without recompiling!
- **Recent Folders & Themes**: Remembers your last 8 server directories (stored in standard OS config dir: `%APPDATA%\SoulshaleGUI\prefs.toml` or `~/.config/soulshale-gui/prefs.toml`) and includes crisp **Dark** & **Light** themes with custom vector icons (`egui::Painter`).
- **Headless Fallback**: Automatically passes through to CLI mode with `--nogui` or when no desktop display is present.

### Build & Run
```bash
cargo test
cargo clippy --all-targets
cargo build --release
```

CLI options:
```bash
soulshale-gui --dir /path/to/server --server /path/to/soulshale
soulshale-gui --tab config --lang vi --theme light
soulshale-gui --nogui -- --help
```

### Adding a New Language
1. Copy [`locales/en.toml`](locales/en.toml) to `<server_dir>/locales/ja.toml` (or `<exe_dir>/locales/ja.toml`).
2. Update `[meta]` (`code`, `name`, `short`) and translate the strings you want.
3. Restart `soulshale-gui` — the new language appears automatically in the top-bar language selector. Any missing keys fall back to English automatically.

---

## Tiếng Việt

### Tính năng nổi bật
- **Bảng điều khiển Tổng quan (Overview)**: 5 thẻ KPI trực tiếp (Trạng thái/Uptime, TPS, CPU, RAM, Người chơi), biểu đồ sparkline vẽ vector kèm hover, Thao tác nhanh, Thông tin server và danh sách Cảnh báo/Lỗi gần đây (bấm để nhảy thẳng sang Console).
- **Console**: Hỗ trợ màu ANSI + mã màu Minecraft `§`, lọc theo mức (`Tất cả` / `Thông tin` / `Cảnh báo` / `Lỗi`), tìm kiếm kèm **tô sáng từ khóa**, tự cuộn, sao chép/xuất log, lịch sử lệnh (`Lên`/`Xuống`) và gợi ý `Tab` cho lệnh Soulshale gốc (`as`, `wm`, `pc`, `ba`, `mp`, `ph`, `mcmmostats`, `chunky`, `soulshale pregen`, `soulshale plugins`).
- **Cấu hình (Configuration)**: Bố cục **2 cột full-width** nhóm rõ ràng, tìm kiếm key, chuyển đổi **Biểu mẫu ↔ Sửa thô** cho cả `server.properties` lẫn `soulshale.toml`, ẩn/hiện `rcon.password` bằng nút con mắt, kiểm tra dữ liệu đầu vào (validation), và cảnh báo chưa lưu khi đổi tab/đổi thư mục/đóng app.
- **Plugin**: Hỗ trợ Java (`.jar`), Rust native (`.dll`/`.so`/`.dylib`) và WASM (`.wasm`). **Kéo thả** trực tiếp vào cửa sổ để cài đặt, panel chi tiết bên phải kèm log lọc riêng theo plugin, hot-reload/enable/disable/load cho Open Bukkit và mở nhanh PermCore Web Editor.
- **Người chơi**: Tìm kiếm người chơi online và thao tác nhanh (`OP`/`Gỡ OP`, `Đuổi`, `Cấm`, `Chế độ chơi`, `Dịch chuyển`, `Nhắn riêng`).
- **Thế giới & Sao lưu**: Tạo và **khôi phục** bản sao lưu `.tar.gz` an toàn (tự dời thế giới cũ sang bản dự phòng trước khi giải nén), tích hợp đầy đủ điều khiển tạo trước thế giới **ChunkForge**.
- **Đa ngôn ngữ mở rộng (`locales/*.toml`)**: Tích hợp sẵn **English (`en`)** và **Tiếng Việt (`vi`)** nhúng trực tiếp trong `.exe` (`include_str!`). Muốn thêm ngôn ngữ mới (JA, ZH, KO...) chỉ cần thả file `*.toml` vào `<thư_mục_server>/locales/` hoặc `<thư_mục_exe>/locales/`, không cần build lại!
- **Thư mục gần đây & Giao diện Sáng/Tối**: Tự nhớ 8 thư mục server gần nhất (lưu tại `%APPDATA%\SoulshaleGUI\prefs.toml` hoặc `~/.config/soulshale-gui/prefs.toml`), bộ icon vector sắc nét vẽ bằng `egui::Painter` (không lỗi font emoji).

### Tự thêm hoặc chỉnh sửa bản dịch
1. Sao chép [`locales/en.toml`](locales/en.toml) sang `<thư_mục_server>/locales/ja.toml` (hoặc cạnh file `.exe`).
2. Sửa mục `[meta]` (`code`, `name`, `short`) và dịch các chuỗi cần thiết.
3. Mở lại `soulshale-gui` — ngôn ngữ mới sẽ tự xuất hiện trên dropdown chọn ngôn ngữ ở thanh trên cùng. Key nào chưa dịch sẽ tự động fallback về tiếng Anh.

---

## License
MIT — see [LICENSE](LICENSE).
