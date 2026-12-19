# Meowsic Rust

Trình nghe nhạc **Windows native** viết bằng Rust (`egui`/`eframe` + `wgpu`/DX12 + `rodio`), **không cần Node.js, Electron hay WebView2**.

> **Trạng thái:** Bản thử nghiệm (`v0.1.0`). Các luồng YouTube / SoundCloud / TikTok phụ thuộc vào API công khai và kết nối mạng.

## Tính năng chính

- **Phát nhạc trực tuyến & cục bộ:** hỗ trợ YouTube (AAC streaming `sidx` theo từng đoạn HTTP Range), SoundCloud, TikTok và tệp nhạc trên máy (`wav`, `mp3`, `m4a`, `flac`, `ogg`).
- **Chống ngắt quãng YouTube 403/410:** dùng `VISIONOS` kèm `visitorData` (tự retry lấy `visitorData` nếu lỗi), backoff ngắn hủy được và tự chuyển đổi giữa `Range` header ↔ `?range=s-e` khi nối tiếp giữa bài.
- **Gợi ý & Radio thông minh:** xếp hạng theo phiên nghe, giữ mạch V-Pop, lọc trùng nghệ sĩ/kênh, học gu dài hạn/ngắn hạn cục bộ trong SQLite.
- **Lời bài hát (Lyrics):** hỗ trợ tệp LRC, LRCLIB và dùng chung cache/nguồn lời với Rustamic (Dynamic Island).
- **Giao diện hiện đại:** 3 chế độ **Đen / Trắng / Liquid Glass** (Acrylic/DWM mờ nền desktop, có fallback), chế độ **Cinema** với nền chuyển màu theo ảnh bìa.
- **Tích hợp Windows:** SMTC (phím media hệ thống), chọn thiết bị đầu ra âm thanh, Dynamic Island tùy chọn (**Rustamic**, tắt mặc định) và overlay OBS (`/obs`).

## Tải về & Chạy nhanh

1. Tải **`Meowsic-Rust-Windows.zip`** ở mục [Releases](https://github.com/MinhQuangdeptrai/Meowsic-Rust/releases/latest).
2. Giải nén và mở **`meowsic.exe`** (Windows 10 / 11 64-bit).
   - Nếu Windows SmartScreen hiện cảnh báo do file chưa ký số: chọn **More info → Run anyway**.
3. Dữ liệu thư viện và cài đặt tự lưu tại:
   ```text
   %LOCALAPPDATA%\Meowsic-Rust\library.db
   ```

## Phím tắt

| Phím / Thao tác | Chức năng |
| --- | --- |
| `L` | Mở / đóng Lời bài hát |
| `Q` | Mở / đóng Hàng đợi |
| `H` | Thích bài đang phát |
| Bấm ảnh bìa ở thanh phát | Mở chế độ Cinema |

## Tự build từ mã nguồn

Yêu cầu Windows 10/11 và Rust toolchain (xem `rust-toolchain.toml`):

```powershell
cargo build --release --locked
```

Tệp thực thi nằm tại `target\release\meowsic.exe` (đã nhúng sẵn font, icon, `obs.html` và module Dynamic Island).

Chạy unit test:

```powershell
cargo test -j1 --locked
```

## Cấu trúc chính

- `src/` — mã nguồn lõi Meowsic (UI `egui`, audio `rodio`, YouTube/SoundCloud/TikTok, lyrics, recommendations, OBS overlay).
- `vendor/dynamic-rust/` — Dynamic Island Rustamic tích hợp sẵn.
- `vendor/egui-wgpu/`, `vendor/egui-winit/` — bản chỉnh cho DirectComposition trên DX12 và cửa sổ không viền trong suốt trên Windows.
- `assets/` — icon, hình ảnh và font `Be Vietnam Pro` (OFL 1.1).

## Giấy phép & Ghi công

- `vendor/egui-wgpu`, `vendor/egui-winit`: MIT (xem `LICENSE-MIT` trong từng thư mục).
- `vendor/dynamic-rust`: xem `vendor/dynamic-rust/LICENSE`, `NOTICE`, `MEOWSIC.md`.
- Font **Be Vietnam Pro**, **Inter**, **Plus Jakarta Sans**: SIL Open Font License 1.1.
