# Rustamic 1.6.1 trong Meowsic

Ngày chỉnh sửa 17/12/2026. Mã gốc của [AndrewNg (AndrewQng)](https://github.com/AndrewQng/DynamicRust) lấy từ DynamicRust-main.zip do người dùng cung cấp. Xem [NOTICE](NOTICE), [GPL-3.0-only](LICENSE) và giấy phép phông chữ trong fonts. Đây là bản tích hợp riêng của Meowsic.

- Chỉ giữ mô-đun Windows, phông chữ và tài liệu đi kèm. Dùng thư viện Rust liên kết vào meowsic.exe và tài nguyên icon của Meowsic. Không cần một chương trình cài đặt riêng.
- Đổi lớp cửa sổ, mutex và tên mục khởi động để chạy độc lập với bản Rustamic cài riêng. Đã bỏ chức năng đóng các cửa sổ Rustamic đời cũ. Tham số --windows-island chỉ khởi động Island.
- Khi chạy cùng Meowsic, dùng ống stdin để mở Studio, chuyển sang độc lập hoặc thoát khi Meowsic đóng. Dùng --smoke với desktop thử riêng để kiểm tra ba trường hợp này.
- Cấu hình ở %LOCALAPPDATA%\Meowsic-Rust\Rustamic\config.json. Dùng thư mục bộ nhớ đệm lời riêng. Mặc định chọn tiếng Việt, tắt thông báo và bỏ thẻ clipboard khỏi danh sách hiển thị mặc định. Chỉ yêu cầu quyền đọc thông báo khi người dùng bật chức năng đó.
- Media và âm lượng hệ thống của Rustamic dùng dịch vụ Windows như bản gốc. Bộ chỉnh âm lượng bên trong Meowsic chỉ tác động tới bộ phát của Meowsic. Lời bài hát của Island dùng dịch vụ và độ trễ trong Studio.
