# Meowsic Rust — bàn giao T-018 · 18/12/2026, 21:59 (UTC+7)

**Bản thử nghiệm native.** Đã sửa lỗi phát các bản indie dài, bỏ icon Play cuối dòng và thêm gợi ý theo phiên nghe. Đã thêm Cinema, Cài đặt PC và chuyển màu theo ảnh bìa. Không đưa 3D Space vào. Đã bỏ PRE theo yêu cầu. Bấm kết quả YouTube để nghe trong Meowsic, có ảnh ở danh sách và thanh phát. Một giao diện duy nhất theo MotlySCL, thanh phát dưới, màu và chữ theo hướng Apple Music. Đã kiểm chứng điều khiển Windows trên bản Release, sửa lỗi tua khi tạm dừng, sửa hiển thị tiếng Việt và bố cục hẹp, thêm hủy tải bản nghe thử. Còn lỗi đóng quá hạn trên desktop thử riêng chưa rõ nguyên nhân, RAM cao hơn mục tiêu và chưa có đường phát đầy đủ từ ba nền tảng.

## 1. Nhận đúng dự án

- Làm việc tại `D:\Meowsic-Rust`, nhánh `feat/T-018-native`. **Chưa có commit nào**. Mã nguồn, Cargo.lock, tài liệu đang untracked. Bàn giao cả thư mục làm việc, không chỉ gửi Git diff hoặc clone. Không clean/reset, không tạo lại project. Giữ `target\probe.wav` nếu chuyển máy (không nằm trong Git).
- `C:\Users\a\Downloads\antigravity\pc` chỉ để tham khảo. Không sửa, đóng app, cài đè, đọc thông tin đăng nhập hoặc dùng dữ liệu thật để test. Repo gốc đang có thay đổi của người khác. Dữ liệu bản Rust: `%LOCALAPPDATA%\Meowsic-Rust\library.db`. Smoke dùng SQLite trong RAM.
- Đã tạm dừng goal cũ sau 20 vòng; không job build còn chạy khi bàn giao. Xem [nhật ký theo mốc](docs/agents/HANDOFF.md) và [trạng thái](docs/agents/STATUS.md). Agent nhận việc tự nhận khóa trước khi sửa.
- Yêu cầu: Windows 10 và 11, Rust native + wgpu, không Node.js/Electron/WebView2 khi chạy. Ưu tiên mới nhất là bố cục MotlySCL, màu và chữ theo Apple Music. Bỏ hai giao diện cũ. Dùng kính làm mờ nền desktop như DynamicRust, có dự phòng. Giữ toàn bộ chức năng PC; dữ liệu local trước, cloud/đăng nhập/migration để sau. Người dùng cho chọn thư viện ngoài. Astra điều phối, worker DeepSeek/GLM được cấp qua DSH nếu có. Dùng Ponytail, báo tiếng Việt ngắn, không tự mở rộng phạm vi. Mơ hồ thì hỏi, đưa plan và chờ duyệt; khi được giao triển khai thì làm đến kết quả, báo tiến độ và số đo.

## 2. Bằng chứng gần nhất

### Gợi ý bài hát theo Meowsic PC · 18/12/2026

- Đã chuyển các phần tính điểm trong `pc/lib/recommendation.js`, `pc/public/listeningIntent.js` và cách ghi nhận lượt nghe của `pc/lib/storage.js` sang `src/recommendations.rs` và `src/recommendations/`. Ứng dụng vẫn chạy bằng Rust. Không nhập lịch sử của ứng dụng PC cũ.
- Tự phát và radio ưu tiên bài đang phát. Khám phá và gợi ý nhạc máy kết hợp gu dài hạn, gần đây và trong phiên, theo chu kỳ giảm một nửa sau 35 ngày, 7 ngày và 3 giờ. Xem 5 bài gần nhất trong 45 phút, học theo khung giờ khi có đủ dữ liệu. Nhận diện 35 thể loại từ metadata. Năng lượng và sắc thái là ước lượng từ mô tả bài hát.
- Nghe hết tự nhiên hoặc nghe ít nhất 85% được tính là hoàn thành. Bỏ qua trước 10 giây, trước 30 giây và sau đó có trọng số khác nhau. Lưu bộ đếm cho tối đa 400 bài và 800 cặp chuyển nghệ sĩ trong SQLite config `pc-listening-v1`. Tắt học hoặc đặt lại gợi ý sẽ xóa bộ đếm và mô hình cũ. Giữ thư viện, lượt thích, playlist và lịch sử hiển thị.
- Điểm số kết hợp mức tương đồng, nhóm Daily Mix, quan hệ nghe liên tiếp và cùng playlist, xác suất yêu thích theo nghệ sĩ và độ đa dạng. Mục Khám phá tiếp tục giới hạn một bài mỗi kênh hoặc nghệ sĩ, kiểm tra luồng YouTube trước khi hiện. Radio giữ bộ lọc nguồn và V-Pop, thanh Khám phá và tín hiệu chuyển bài của Rust. Khi chưa có gu, ưu tiên bài liên quan của nghệ sĩ khác. Thứ tự nguồn thay cho nhiễu ngẫu nhiên khi so các bài sát điểm. Hàng đợi tự xếp, bài ghim và playlist giữ thứ tự riêng.
- Chạy `cargo test -j1 --locked recommendations::tests::pc_reference_session` để đối chiếu thứ tự với kết quả PC cố định cho ba trường hợp. Chạy `cargo test -j1 --locked -- --ignored --test-threads=1 --nocapture vietnamese_radio_queue home_probe` để thử dữ liệu mạng và phát trực tiếp.

### Dùng chung lời bài hát với Rustamic

- Trước đây Meowsic tra LRCLIB riêng. Kênh `HNGLE / hưng lê` khiến bộ tách cũ đảo tên bài và nghệ sĩ, rồi giữ cả tên khách mời trong truy vấn. Nay truy vấn đầu cho MV trong ảnh là `Tìm em` và `Hngle`.
- Khi mở lời ở Cinema hoặc bảng bên, Meowsic giữ tệp LRC và lời đã đồng bộ, nhận lời từ đảo do Meowsic quản lý qua stdout riêng hoặc đọc cache Rustamic. So khớp tên và nghệ sĩ gốc cùng nhóm thời lượng theo khóa SMTC của Rustamic. Không ghi vào cache của đảo từ tiến trình chính. Lưu mốc mili giây và độ trễ vào SQLite của Meowsic.
- Với bài trực tuyến chưa có lời đồng bộ, thử LRCLIB rồi dùng bộ tìm của DynamicRust, kèm ID video nếu là YouTube. Đảo chạy độc lập không có kênh truyền trực tiếp. Tệp nhạc máy chỉ tự tra cục bộ. Nút tìm thủ công vẫn dùng LRCLIB.
- Chạy `cargo test -j1 --locked rustamic_hngle_probe -- --ignored --nocapture` khi có sẵn cache bản MV 273 giây. Ca này kiểm tra Cinema và SQLite trong RAM, không in lời. `tests/glass.ps1 -Island` dùng gói lời mẫu UTF-8 để kiểm tra kết nối Windows.

### Nút tìm kiếm và dọn tệp thử

- `src/ui/search.rs` hiển thị nút tải, playlist, radio, hàng đợi, tim và sao chép URL gốc. Phát tất cả lấy các bài có thời lượng đã biết dưới 6 phút trong trang đã nạp và giữ thứ tự. Nút radio bắt đầu từ bài được chọn, gợi ý từ TikTok dùng tìm kiếm YouTube. Đổi giao diện luân phiên Đen, Trắng, Liquid Glass.
- `src/online/export.rs` lưu vào thư mục người dùng chọn với giới hạn 100 MB, không ghi đè tệp trùng tên. Bản chỉ nghe thử trên SoundCloud bị từ chối. TikTok phụ thuộc dữ liệu công khai của bài, chỉ giữ URL bài gốc.
- Dùng `MEOWSIC_TEST_SEARCH=1` khi chạy `tests/glass.ps1 -Smoke`. Script tự dọn thư mục thử trên desktop riêng sau khi thành công. Nhật ký và ảnh kiểm thử cũ nhắc ở các mốc trước đã được dọn theo yêu cầu. Giữ `target/probe.wav` và bản đang chạy `meowsic-1612.exe`.

### Yêu thích và playlist

- Nút tim (H) và dấu cộng ở thanh phát, Cinema và cửa sổ nhỏ. Bấm dấu cộng ở kết quả tìm kiếm để thêm bài mà không đổi bài đang phát. Chọn dấu cộng để thêm hoặc gỡ khỏi playlist. Tạo playlist từ bài hát sẽ lưu luôn bài đó, kể cả khi radio đã chuyển sang bài khác trong lúc đặt tên. Menu ··· trên đầu playlist cho phép đổi tên hoặc xóa có xác nhận.
- SQLite thêm bảng `online_songs` liên kết URL bài gốc trong `songs` với metadata của YouTube, SoundCloud và TikTok. Playlist cũ giữ nguyên. Ảnh và âm thanh lấy lại qua mạng. Bài bị gỡ hoặc giới hạn ở nguồn vẫn có thể không phát được. Bản cũ chưa hiểu các URL trong thư viện mới.
- `src/ui/saved.rs` quản lý hộp chọn và kiểm thử. Bài online phát từ playlist có cả `current` và `preview`. Lúc đó dùng hàng đợi do người dùng chọn. Chỉ thay hàng đợi khi luồng mới mở được. Khi mở lại ứng dụng, bài trực tuyến bắt đầu từ đầu khi bấm phát.
- Chạy lại với `MEOWSIC_TEST_WAV` trỏ đến `target/probe.wav` và `cargo test -j1 --locked -- ui::saved youtube::click_result_plays_in_meowsic --include-ignored --test-threads=1`. Đặt `MEOWSIC_TEST_SAVED=1` khi chạy `tests/glass.ps1 -Smoke` để kiểm tra hai màn Cinema. Đã giữ bản cũ thành `meowsic-1535.exe` để hai phiên đang mở không bị ngắt.

### Radio và xếp hạng theo phiên

- `src/youtube/radio.rs` lấy radio YouTube Music theo mã video và lưu continuation trong phiên. Khám phá bổ sung radio từ bài YouTube gần đây vào các nhóm tìm kiếm phù hợp. `src/direct/stations.rs` đọc SoundCloud Station tối đa 50 mã và Related hai trang mỗi đợt. Chỉ lấy offset tăng dần từ next_href. Tìm kiếm văn bản là dự phòng. TikTok giữ cách phát theo link cũ.
- `src/online/radio.rs` khởi động khi phát trực tuyến bài ngắn, bật tự phát, tắt lặp và tắt tiết kiệm dữ liệu. Xin trang tiếp khi còn tối đa 5 bài. Bỏ phản hồi cũ khi chọn danh sách mới hoặc xóa bài sau. Giữ tối đa 24 bài đã qua trong danh sách radio và 60 bài sau khi có ứng viên. Không sửa nội dung playlist. Nếu tự phát lỗi tải, thử tối đa hai bài kế khác khi có thể. Các bài chọn tay báo lỗi như trước.
- Dùng điểm từ bộ gợi ý PC kết hợp thứ tự nguồn, giãn nghệ sĩ, loại trùng tên hoặc mã, giữ V-Pop, lọc ứng viên radio từ 90 đến dưới 360 giây. Hàng đợi → Khám phá hoặc Cài đặt → Mức khám phá. Mặc định 40%. Từ 60%, tra tên nghệ sĩ qua MusicBrainz, gửi mã MBID tới ListenBrainz và tìm bài trên nguồn đang phát. Xử lý riêng với bộ nhớ đệm RAM 64 nghệ sĩ, giới hạn tần suất, thử lại một lần với một số lỗi tạm thời. MusicBrainz từng trả 503. Hàng đợi vẫn dùng được khi không có dữ liệu bổ sung.
- `src/online/taste.rs` ghi số liệu tổng hợp ở SQLite config `radio-transitions-v1`. Ước lượng theo 6 nhóm tâm trạng, thời lượng và từ khóa âm nhạc. Phân biệt nghe lại, nghe hết, bỏ sớm/giữa/muộn, chọn tay và trường hợp bỏ qua tín hiệu. Chỉ nhận thay đổi khi nghe bài đích đủ lâu. Áp dụng sau ít nhất 3 nghệ sĩ riêng biệt theo trạng thái. Có suy giảm theo thời gian. Tắt học hoặc Đặt lại gợi ý xóa mô hình chuyển bài. Không trích đặc trưng âm học từ PCM, chưa có đối chứng chất lượng trên dữ liệu nghe dài hạn.
- Chạy giao diện thử bằng `$env:MEOWSIC_TEST_RADIO='1'` rồi `rtk proxy powershell -NoProfile -File tests/glass.ps1 -Smoke` trên desktop riêng. Ảnh Release `target/release/meowsic-radio.png`. Phiên cũ được giữ với tệp `meowsic-1424.exe`. Các phần tiếp theo là lịch sử triển khai.

### Giữ mạch V-Pop

- Trước đây, hàng đợi xếp theo độ gần tâm trạng và giãn nghệ sĩ trên toàn bộ danh sách, kể cả các bài quốc tế từ Khám phá. Nay `src/youtube.rs::ordered` chỉ lấy ứng viên nhạc Việt khi bài đầu được nhận diện là nhạc Việt. Áp dụng cho tìm kiếm, Nghe lại và Khám phá. Khi đổi sang một bài Việt trong hàng đợi hỗn hợp, `src/online.rs` lọc lại danh sách. Trộn, lặp và tải trước dùng cùng hàng đợi. Hết bài phù hợp thì dừng khi tắt lặp.
- `src/vpop.rs` suy đoán từ tiêu đề, tên nghệ sĩ hoặc kênh, dấu tiếng Việt, cụm từ không dấu và một số nghệ sĩ. Bỏ nhãn Vietsub và số cộng tác viên do YouTube tự thêm. Đây là ước lượng, có thể sai khi dữ liệu thiếu hoặc tên tiếng Anh, chưa phân tích âm thanh. Nhạc trong máy còn dùng thẻ V-Pop. Chỉ giới hạn gợi ý tự động và danh sách đề xuất, giữ nguyên playlist và hàng đợi tự xếp.
- Mục V-Pop và lần làm mới Tất cả với bài gần nhất là nhạc Việt khi bật học gu sẽ lọc cả ảnh và danh sách cũ lẫn kết quả mới. Không giới hạn tìm kiếm thủ công. Chọn bài quốc tế vẫn mở được.
- Kiểm thử `target/vpop-live.log` dùng SQLite trong RAM và âm lượng 0. Sau một bài Chillies có 20 bài từ 20 nghệ sĩ hoặc kênh. Trộn ba lần, tua sát cuối, ứng dụng tự chuyển từ Một Cái Tên sang Gửi em, người bất tử. Kiểm tra tải trước, lùi bài và đổi tốc độ đạt trong `target/vpop-stream.log`.

### Âm lượng, Liquid Glass và Rustamic

- Âm lượng mặc định 25% trên thanh trượt tương ứng hệ số biên độ 0,0625. Hàm bình phương dùng chung khi mở bài và chỉnh trực tiếp. Lần nâng cấp đầu giữ im lặng hoặc mức nhỏ hơn đã lưu, giới hạn các mức cũ cao hơn về mặc định. Không thay âm lượng Windows khi mở app.
- Bỏ vệt phản sáng hình thang trên các khung kính. Ảnh `target/release/meowsic-glass.png`. Đã kiểm tra -Smoke và -HomeView. Bài thử resize trên desktop riêng vẫn có lần quá hạn khi đóng (PID 39612), tương tự bản cũ.
- Tích hợp Rustamic 1.6.1 từ DynamicRust-main.zip. Xem [thay đổi](vendor/dynamic-rust/MEOWSIC.md). Cài đặt → Dynamic Island · Rustamic. Mặc định tắt ở hồ sơ mới. `tests/glass.ps1 -Island` đạt trên Debug và Release, gồm Studio, đóng theo tiến trình cha, chạy riêng và tách khỏi Meowsic. Chưa kiểm tra nghe bằng loa thật hoặc điều khiển phiên ngoài. SMTC bổ sung ảnh thu nhỏ tối đa 192 px.
- Chỉ giữ vùng ảnh vuông cần vẽ, chia sẻ ảnh giữa OBS và giao diện, giới hạn tác vụ ảnh lớn và số ảnh tìm kiếm giữ trong RAM. Ba lượt cho mỗi Release 00:03 và 00:23 với `MEOWSIC_RAM_PROBE=1` và `tests/glass.ps1 -Smoke` trên desktop riêng, trang chủ tối cao, tắt Island. Đỉnh working set lấy mẫu mỗi 50 ms lần lượt 319,6 / 300,3 / 309,4 MiB và 294,0 / 291,8 / 304,5 MiB, trung bình 310 → 297 MiB. Tiến trình Rustamic khi mở Studio khoảng 67 MiB đo riêng sau 1,8 giây. Chưa đo RAM nghe dài hạn.
- Đã đạt 76/76 kiểm thử mở rộng. Các mục dưới ghi lại những mốc trước.

### Gợi ý đa dạng và bố cục Cinema

- Lỗi cũ xuất hiện khi nghe một bài, vì truy vấn duy nhất lúc đó ghép cả nghệ sĩ và tên bài. `src/youtube/home/discovery.rs` kết hợp bốn truy vấn theo thể loại và tâm trạng với tối đa hai nghệ sĩ khác nhau từ lịch sử. Bộ lọc thể loại hoặc tâm trạng chọn tay dùng bốn biến thể của bộ lọc đó.
- Mỗi lượt chọn tối đa 20 bài, mỗi tên nghệ sĩ hoặc kênh đã chuẩn hóa chỉ xuất hiện một lần. Loại tiêu đề trùng, sáu bài gần nhất theo đường dẫn hoặc tên, đoạn dưới 90 giây, bài từ 6 phút và các từ khóa như trailer, teaser, cover, karaoke. Tên kênh có thể khác nghệ sĩ thật. Bộ lọc này dùng riêng cho gợi ý. Tìm kiếm và Nghe lại vẫn cho phép mở thủ công.
- Làm mới ưu tiên bài chưa hiện ở lượt trước. Kiểm tra luồng theo nhóm 8, tối đa 24 ứng viên, hiện bài đã kiểm tra trong lúc tiếp tục tải. Trang chủ có Dành cho bạn, Nghe nhanh và Khám phá thêm khi đủ bài. Nghe lại hiển thị tối đa bốn bài gần nhất khi bật gợi ý, chưa chọn bộ lọc.
- Cinema canh giữa cả ảnh hoặc video và cụm điều khiển, cách vùng tiêu đề 20 điểm hoặc 14 điểm ở cửa sổ nhỏ. Kiểm tra giao diện có lời và ảnh bìa trên cửa sổ cao bằng `tests/glass.ps1 -HomeView`, ảnh lưu ở `meowsic-cinema-cover.png`. Phiên cũ PID 10044 được giữ nguyên với tệp `meowsic-2346.exe`.

- home_probe với lịch sử chỉ có Đại Lộ Mặt Trời của Chillies đã trả 20 bài từ 20 nghệ sĩ hoặc kênh ở lần thử trong target/mix-final.log. Kiểm tra nút Phát ngay và dữ liệu SQLite tạm. Đã xử lý tên bài có tên kênh đứng trước dấu gạch dọc.

- Bản 00:03:28 đạt 72/72. Test Release trên desktop riêng PID 23416 (Cinema có lời), 38980 và 48540 (trang chủ), 9612 và 35892 (Glass và dự phòng), 16868 và 32348 (nghe và video) đều đạt. Riêng bài thử resize Glass có lần không đóng trong 5 giây sau CloseMainWindow, kể cả chờ thêm 6 giây trước resize (PID 47080). Tái hiện cả với bản trước 23:46 (20140). DB tạm đã có home-songs nhưng playback trống ở các lần lỗi. Chưa rõ nguyên nhân. Đã dọn đúng các tiến trình test. tests/glass.ps1 ghi PID lúc khởi động và dọn tiến trình con khi đóng quá hạn, vẫn trả mã lỗi.

### Khám phá, ảnh bìa, thanh tua và tìm kiếm

- Bài nổi bật hiển thị ảnh bìa trên đĩa vinyl, nền chuyển sắc theo màu lấy từ ảnh, có chuyển bài gợi ý, Phát ngay và Trộn bài. Các thẻ phía dưới có tên nghệ sĩ và thời lượng. Giữ ba chế độ giao diện, sáu lựa chọn tâm trạng và quy tắc hàng đợi dưới 6 phút.
- Ảnh bìa trang chủ tối đa 960 px cạnh dài. Khi đang phát, dùng tối đa 1280 px cho YouTube và tệp trên máy, thử ảnh 500×500 của SoundCloud. Ảnh YouTube ưu tiên maxresdefault, tiếp đến sddefault và hqdefault. Giảm kích thước bằng Lanczos3 và cắt viền đen đôi. Ảnh nguồn nhỏ vẫn có thể mờ khi phóng lớn.
- Thanh tua chính và Cinema dùng chung timeline. Rê chuột để xem mốc thời gian, bấm hoặc thả chuột để tua. Test egui kiểm tra cả kéo thả, bấm và khi chưa biết thời lượng.
- Tìm kiếm Tất cả gọi song song YouTube và SoundCloud. Bấm Xem thêm cạnh số kết quả hoặc ở cuối danh sách. Phân trang bằng continuation và offset, lọc trùng theo nguồn và ID. Ảnh danh sách tải theo nhóm 16 khi cuộn. Tìm SoundCloud dùng dịch vụ web công khai, có thể thay đổi, có dự phòng tìm theo HTML cho trang đầu. TikTok giữ cơ chế tìm bằng từ khóa qua hai nguồn và phát theo link.
- Dùng `tests/glass.ps1 -HomeView` để xem Khám phá trên desktop thử riêng với giao diện tối và cửa sổ nhỏ sáng. Kết quả lưu trong thư mục chứa EXE dưới tên `meowsic.png` và `meowsic-light.png`. Chế độ `-Smoke` có thể ghi đè ảnh cùng tên.

- Ba lượt thử ba trang “Sơn Tùng M-TP” trả về 176, 174 và 174 mục theo nguồn và ID. Có thể có nhiều bản đăng lại cùng bài. Coldplay Yellow lấy được bìa 1280×720. Release đã thử đổi kích thước Glass (PID 31812), kính thật và dự phòng (21348, 42316), tìm kiếm Ricky Guitar (38816), Cinema (29244) và trang chủ (46920, 1404). Ảnh chụp trang chủ sau 5,42 và 5,59 giây trên SQLite trống có mạng.

### Trang chủ có bài thật và hàng đợi ngắn

- Trang Khám phá khởi động hiện bài YouTube với ảnh bìa, tên bài, nghệ sĩ và thời lượng, bấm phát trực tiếp. Kiểm tra khả năng lấy luồng trước khi cập nhật gợi ý mới. Chỉ gợi ý bài dài từ 90 giây đến dưới 360 giây. Danh sách cũ lưu SQLite trong config home-songs để hiện ngay ở lần mở sau, nguồn cũ có thể thay đổi.
- Hàng đợi online loại bài từ 6 phút và bài chưa rõ thời lượng. Bài dài chủ động chọn vẫn phát riêng. Giữ thứ tự xen kênh và gu theo tiêu đề. SoundCloud và TikTok thiếu thời lượng được cập nhật từ luồng thực tế của bài được chọn.
- Sau 20 giây nghe thực, lưu tối đa 24 bài online gần nhất trong config online-recent nếu bật gợi ý. Khi khởi động, phối hợp nhiều truy vấn độc lập với lịch sử như mô tả ở trên. Bộ lọc thể loại tải lại gợi ý. Tạm dừng, đệm và tua không cộng thời gian nghe. Home::home_probe kiểm tra nguồn mạng, danh sách lưu và bấm thẻ phát trực tiếp.

### SoundCloud, TikTok và loa Windows

- `src/direct.rs` lấy luồng công khai dựa trên cách xử lý trong `pc/lib/soundcloud.js` và `pc/lib/tiktok.js`. SoundCloud dùng HLS AAC có init MP4 hoặc MP3, hoặc HTTP Range cho tệp trực tiếp. Trạng thái SNIP chỉ cho nghe thử. TikTok lấy nhạc gắn với đúng ID video, có thể khác bản thu đầy đủ. Link đầy đủ và link rút gọn chuyển hướng trong cùng miền được hỗ trợ. Tìm từ khóa TikTok vẫn gợi ý từ YouTube và SoundCloud. Các API web có thể thay đổi, không hỗ trợ mọi bài hoặc vùng.
- Thử giải mã và tua âm thanh TikTok 10,84 giây, SoundCloud HLS 268,86 giây và mẫu Yellow 29,75 giây. Bộ đệm PCM, EQ, tốc độ và đồng hồ dùng chung với YouTube. Hàng đợi chỉ giữ cùng nguồn, tính năng tải trước hiện dành cho YouTube.
- Cài đặt → Âm thanh → Thiết bị phát lưu lựa chọn hoặc theo Windows. Khi đổi đầu ra, gắn lại hàng đợi đang phát. Có nút Nối lại. Thử mở lại Speakers và tiếp tục phát, máy chỉ có một đầu ra. Cần thử rút tai nghe thật, kiểm tra Mute của Windows riêng. Release thử Glass PID 15712, YouTube PID 23436 và Cinema PID 28560.

### Lời bài hát, ảnh bìa và hàng đợi

- L mở lời ở bảng bên và Cinema. Với bài trực tuyến, tự tra LRCLIB theo các cặp tên bài và nghệ sĩ trong tiêu đề, xét thời lượng. Khi không khớp có thể sửa truy vấn. Lời thiếu mốc thời gian hiện dạng văn bản. Thử bấm Coldplay Yellow, mở Q rồi L, xác nhận lời được lưu theo URL. Nhạc trên máy giữ tra cứu thủ công.
- Q và trang Hàng đợi hiển thị danh sách YouTube trong phiên. Bắt đầu bằng bài chọn, lọc trùng ID hoặc cùng tên bài và kênh đã chuẩn hóa, ưu tiên cùng tâm trạng theo tiêu đề và giảm lặp kênh. Trộn chỉ tác động phần sau bài hiện tại.
- Loại hai viền đen đối xứng trước khi tạo ảnh bìa. Cắt giữa để phủ kín khung. Ảnh thử 420×506 còn 420×382, Coldplay 480×268. Test screenshot_bars dùng MEOWSIC_COVER_FIXTURE trỏ đến ảnh minh họa gốc 687×703. Không sửa tệp gốc. Release thử Glass PID 24164, YouTube PID 27244 và Cinema PID 29324 trên desktop riêng. Bản 22:22 đang dùng được giữ ở target/release/meowsic-2222.exe.

### Streaming YouTube và viền cửa sổ

- Với AAC phân mảnh có chỉ mục `sidx`, Meowsic đọc tối đa 192 KiB ban đầu rồi lấy từng vùng HTTP theo nhu cầu. Tua mở đúng đoạn MP4. Việc đọc mạng, đĩa và giải mã chạy ở luồng riêng. Hàng đợi PCM giữ khoảng 4 giây. Lúc hết dữ liệu, đồng hồ bài hát đứng yên. EQ, cân bằng âm lượng và tốc độ vẫn đi qua rodio.
- Tự phát theo hàng đợi YouTube đã xếp lúc chọn bài. Khi bật Tự phát, sau 3 giây Meowsic đệm phần đầu bài tiếp theo, trừ khi tiết kiệm dữ liệu hoặc lặp một bài. Giới hạn đệm cuộn dưới 20 MiB mỗi luồng, tối đa 12 bài và 256 MiB cho bộ nhớ đệm trong phiên. Tệp thiếu chỉ mục, HTTPS trực tiếp và bản dự phòng OAuth SoundCloud vẫn tải tạm trước khi phát. Video Cinema vẫn tải riêng.
- Release PID 45232 thử Ricky Guitar với 196.608 trên 59.597.069 byte lúc bắt đầu. Tua bài dài 9.776,67 giây tới giữa bài với 589.824 trên 158.225.323 byte trong bộ đệm. Đã thử mất kết nối giữa một vùng bằng HTTP loopback, kiểm tra chỉ tải tiếp từ byte còn thiếu. Không đảm bảo mọi nguồn YouTube sẽ trả về định dạng phù hợp.
- Giữ cả `vendor/egui-winit` và `vendor/egui-wgpu`. Khi tạo cửa sổ Windows trong suốt không viền, bật `WS_EX_NOREDIRECTIONBITMAP` để tránh lớp khung GDI cũ sau khi đổi kích thước. PID 40540 đã kiểm tra cờ cửa sổ qua hai vòng phóng to và khôi phục trên desktop Windows riêng. Cần kiểm tra bằng mắt trên desktop tương tác khi thuận tiện vì desktop riêng không cho đọc chính xác ảnh sau khi DWM ghép nền.

Bố cục 1180×760, thanh bên thu gọn, tìm kiếm trên cùng, trang Khám phá, thanh phát dưới. Bấm ảnh ở thanh phát để mở Cinema, bấm tên bài để mở Đang phát hoặc nhấn L/Q cho lời/hàng đợi. Cài đặt → Giao diện có Đen, Trắng và Liquid Glass. SQLite lưu `appearance`, thư viện mới mặc định Đen, thư viện đã chọn Apple Music cũ khởi tạo Trắng. Chạy EXE dạng Windows GUI, không mở console.

Tham khảo ảnh trong MotlySCL-main.zip và cách xử lý lớp kính, viền sáng trong DynamicRust-main.zip. `vendor/egui-wgpu` là bản 0.32.3 đã chỉnh cho DirectComposition trên DX12, có LICENSE-MIT, cần giữ khi chép dự án. `src/backdrop.rs` dùng Acrylic qua User32 nếu có, sau đó thử DWM. Khi không hỗ trợ nền trong suốt hoặc tắt Transparency effects, dùng ảnh bìa mờ hoặc dải màu. Ảnh chụp bằng egui chỉ chứa lớp ứng dụng, không có phần Windows ghép phía sau.

Logo mèo đeo tai nghe từ `icon_near_tittle.webp`, chữ từ `Meowsic_icon_tittle.webp`. Các hình gốc nằm trong `assets/`. `src/icons.rs` đổi màu theo giao diện, `build.rs` nhúng ICO 10 kích thước bằng windres. Đã trích xuất icon từ EXE bằng Windows. Ảnh đại diện mèo nằm ở `assets/launcher.png`, font Be Vietnam Pro và giấy phép OFL ở `assets/fonts/`. SMTC PID 8172 trên bản Release 21:59 qua đủ các lệnh, đóng sau 87 ms. Không cần thư mục thiết kế gốc khi build hoặc chạy.

| Hạng mục | Kết quả đã kiểm | Giới hạn |
|---|---|---|
| Release | `D:\Meowsic-Rust\target\release\meowsic.exe` · 33.220.096 bytes · 21:59:34 · SHA-256 `FCC79F0D80BD3A4FBDA4CF7788AF33604BBE60BF3399D5F525D1E6E08000254B` | EXE, chưa phải bộ cài |
| Debug | `target\debug\meowsic.exe` · 121.584.998 bytes · 21:59:47 · SHA-256 `9B9E3051F67E2386637EB5658075E207C26E94EF3B18D4CC00D09FD88FF6A7B3` | Cả Debug và Release có PE Subsystem 2 (Windows GUI) |
| Kiểm thử | fmt đạt, mặc định 85 đạt và 25 bỏ qua. Hai kiểm thử mạng riêng đạt, có 20 bài của 20 nghệ sĩ/kênh và tự phát sau 3 lượt trộn. | Release PID 7176 chạy trên desktop thử, phát Nơi này có anh và thêm 44 bài radio. |
| SMTC | Kiểm tra trên bản sao có tên duy nhất và SQLite tạm. Windows nhận tên bài, nghệ sĩ, thời lượng, Play, Pause, tua 12.000 → 12.600 ms khi đang dừng, phát tiếp, Next, Previous, Stop → Pause. Đã xác nhận đóng và gỡ phiên | PID 34196 nhận lệnh nhưng quá hạn 5 giây khi đóng. Năm lần sau đều qua, bốn lần có đo thoát sau 91–97 ms. Chưa rõ nguyên nhân |
| GPU và UI | Windows 11, RTX 4060 Laptop DX12. Đen, Trắng, Liquid Glass và dự phòng cùng qua ở 150% DPI. PID Release 33436, 11252, 15904, 29012, 31488 thoát mã 0. Test egui đổi giao diện, cuộn, mở lại | Chưa thử Windows 10 hoặc DPI khác |
| Kính desktop | PID 11552 với nền thử riêng đổi từ đỏ sang xanh, điểm trên panel đổi RGB (61,22,31) → (17,22,77), ảnh bìa giữ (255,227,164). Xem `target/release/music-glass-desktop.png` | Nền thử là cửa sổ tạo riêng, không dùng dữ liệu cá nhân |
| Âm thanh | WAV 4 giây, pause 1,695 s, sau tua 2,300 s, đổi 2× đạt 2,869 s. Kiểm tra EQ tăng 1 kHz, bỏ qua khi tắt, cân bằng âm lượng và lưu thiết lập | Chưa kiểm tra nghe bằng tai, EQ UI, thiết bị khác. Tốc độ làm đổi cao độ |
| HTTPS trước khi đổi icon | MP3 mẫu SoundHelix 8.945.229 bytes, giải mã 44.100 mẫu, phát 485 ms, tua đến 15,255 s, đổi sang WAV. Đã test xóa tệp tạm, từ chối ghi đè và bỏ phản hồi cũ | Tải hết mới phát, giới hạn 100 MB, không phải streaming |
| Tìm và nghe YouTube | Bấm Coldplay – Yellow qua egui, không có lệnh OpenUrl, ảnh 480×360, thời lượng 272,254 s, tiến tới 525 ms và tua tới 15,225 s. Release PID 25744 phát MV Chúng ta của hiện tại 890,091 s, kiểm tra ảnh và tiến trình, thoát 0. Xem `target/release/meowsic-search.png` | Số đo của bản trước streaming ở âm lượng 0. Không đảm bảo mọi video |
| Tìm kiếm và lời trước khi phân trang | Coldplay Yellow: YouTube 20, SoundCloud 10; LRCLIB 43 dòng đồng bộ. Nhạc TikTok: 20 YouTube + 10 SoundCloud, xác nhận một ID video qua oEmbed | Số đo tại thời điểm chạy, phụ thuộc mạng. Xem phần thử nghiệm phát trực tiếp ở trên |

### Phát danh sách dài và gợi ý theo tâm trạng

- Đã tái hiện HTTP 403 ở luồng Ricky Guitar, trước đây chỉ hiện “Không tải được dữ liệu”. `src/youtube/playback.rs` xử lý tối đa hai lần thử lại khi có lỗi kết nối hoặc liên kết phát hết hạn. Chỉ nối phần đã đọc khi kích thước, itag và lmt khớp. Giới hạn tải tạm 100 MiB chỉ áp dụng cho đường dự phòng và tệp âm thanh trực tiếp. UI báo tiến độ, cho hủy và hiển thị lý do nếu hết lần thử. Chuẩn hóa NFKC cho chữ cách điệu. Bỏ biểu tượng Play cuối hàng, giữ bấm cả hàng để nghe.
- Bản Release đã phát đúng DeepMusic (PID 33868, 25:59) và Ricky Guitar (PID 10352, 1:01:23) ở âm lượng 0. Xem `target/release/music-indie.png`, `music-ricky.png`. Kiểm thử giải mã và tua tới giữa hai bài này cùng bản Tan Chậm 35:06 trong `youtube::indie_mix_probe`.
- `src/mood.rs` tham khảo từ khóa và cách cân nhắc lượt bỏ qua của PC cũ. Ước lượng kiểu nhạc đang hợp gu theo tiêu đề, album, thể loại và thời gian phát. Không xác định trạng thái cảm xúc thật. Ghi nhận sau 20 giây hoặc khoảng 60% bài ngắn (tối thiểu 3 giây). Chuyển bài sau 2 đến dưới 12 giây làm giảm điểm. Tối đa 12 tín hiệu trong hai giờ gần nhất, chỉ giữ trong RAM. Tạm dừng và tua không cộng thời gian nghe. Chưa có tín hiệu phù hợp thì giữ gợi ý mặc định.
- Khám phá → Tất cả có sáu lựa chọn và Tự động. Chọn thủ công ưu tiên trong phiên. Cập nhật các thẻ tìm nhạc YouTube và thứ tự gợi ý trong thư viện. Cài đặt → Tâm trạng & Gợi ý cho phép tắt hoặc đặt lại. Xem `target/release/music-mood.png` và `music-mood-small.png`. Smoke cửa sổ hẹp đã bấm chọn Thư giãn và kiểm tra kết quả.

### Cinema và Cài đặt PC

- Bấm ảnh bìa, biểu tượng màn hình ở thanh phát hoặc F để mở Cinema. Esc hoặc F để thoát, L ẩn/hiện lời, V chuyển video YouTube và bìa, F11 toàn màn hình. Tua bằng thanh phát, bấm dòng lời hoặc phím trái/phải. Menu ba chấm có căn độ trễ, tải lại lời và kích thước khung hình. Ưu tiên LRC trên máy, sau đó dùng bộ nhớ đệm. Khi mở lời ở bảng bên hoặc Cinema cho bài trực tuyến, ứng dụng có thể gửi tiêu đề và nghệ sĩ đến LRCLIB để tìm lời đồng bộ. Nhạc cục bộ cần bấm tìm lời.
- `src/ui/cinema.rs`, `src/video.rs`, `src/video/index.rs` dùng H.264 và Windows Media Foundation. Khi bật video, tải tệp tạm tối đa 256 MB, lập chỉ mục MP4 phân mảnh và đọc hình theo đồng hồ âm thanh rodio. Bài cần có luồng tương thích. Video tối đa 720p, chế độ tiết kiệm ưu tiên 360p. Phụ thuộc mạng, codec hệ thống và nguồn. Đã thử nhảy tới 12 giây rồi về 1,55 giây. Chưa đo đồng bộ dài hạn. Bộ nhớ đệm âm thanh trực tuyến tối đa 12 bài và 256 MB trong phiên.
- `src/ui/settings.rs` và `src/preferences.rs` lưu tùy chọn trong SQLite. Ctrl+, vào Cài đặt, Ctrl+K tìm không dấu trong trang, ? xem phím tắt. Mặc định lấy màu từ ảnh bìa, có màu cố định, chọn chữ, mật độ, hình bìa, nền riêng, lời, EQ, tốc độ, quét thư mục, tiết kiệm tài nguyên. Tự động phát dùng gợi ý nội bộ. Không có PRE hoặc Lyric Space 3D.
- `src/island.rs` quản lý tiến trình Rustamic trong cùng EXE qua `--windows-island`. Cấu hình riêng ở `%LOCALAPPDATA%\Meowsic-Rust\Rustamic\config.json`. `src/overlay.rs` chỉ mở 127.0.0.1:18462 khi bật OBS, URL `http://127.0.0.1:18462/obs`, 620 × 160. Đã thử HTTP, trạng thái và ảnh, chưa thử trực tiếp OBS Studio.
- Khác PC cũ ở hồ sơ chỉ lưu trên máy, chưa có đăng nhập hay đồng bộ đám mây. Bộ giải mã Rust luôn bật. Chỉ đọc phiên bản từ manifest HTTPS khi có cấu hình, chưa áp dụng gói cập nhật. Không dùng gói của bản PC cũ cho Rust.

Ảnh Release ở `target/release/`. Cinema PID 15224 lưu `music-cinema.png`, Cài đặt PID 34912 lưu `music-settings.png`, 800 × 460 PID 47068 lưu `music-cin-small.png`. PID 12820 tìm và phát Me at the zoo ở mức âm lượng 0, video tiến qua 650 ms, chụp `music-cin-video.png`. PID 43988 chạy Liquid Glass cùng Island. Tất cả thoát mã 0.

### Hiệu năng Release 19:45:10 trước khi đổi icon

`tests/smtc.ps1 -Measure` dùng hai WAV im lặng 30 giây, đo 6 giây mỗi trạng thái, CPU chia theo số bộ xử lý logic. Số khung là lần egui cập nhật mỗi giây khi không thao tác. UI chủ động vẽ theo nhu cầu. Thời gian khởi động đo từ lúc gọi Start-Process đến khi thấy log khung thứ hai, có độ trễ đọc log. Chưa đo tải khi cuộn hay FPS tối đa.

| PID | Khung 2 | Working set rảnh / phát (MiB) | CPU rảnh / phát | Khung UI mỗi giây rảnh / phát | Thoát |
|---|---|---|---|---|---|
| 25248 | 629 ms | 194,5 / 198,3 | 0,01% / 0,02% | 0 / 5,50 | đạt |
| 34196 | 621 ms | 195,0 / 202,4 | 0,00% / 0,15% | 0 / 31,96 | quá hạn, đã dọn tiến trình thử |
| 10216 | 606 ms | 194,6 / 196,1 | 0,00% / 0,05% | 0 / 5,33 | đạt |
| 4812 | 600 ms | 194,5 / 198,8 | 0,00% / 0,05% | 0 / 5,49 | đạt |

## 3. Việc tiếp theo

1. Tìm nguyên nhân lần đóng quá hạn, đo riêng thời gian lưu SQLite, tháo SMTC và đóng thiết bị. Không gửi phím media toàn hệ thống. Test thêm Windows 10 và nhiều mức DPI.
2. Đo bộ nhớ theo từng giai đoạn khởi tạo renderer, font, âm thanh trước khi tối ưu. Mục tiêu RAM rảnh <80 MB và nghe <120 MB chưa đạt. Đích CPU <0,5% và <2%, mở UI <1 giây, bộ cài <60 MB cần kiểm tra dài hơn và trên máy khác.
3. Tiếp tục phát online theo quyền được cấp. Thử thêm liên kết rút gọn và nhiều thiết bị phát. Đo streaming trên mạng chậm và kiểm tra đồng bộ video dài. HTTPS tải tạm có thể hủy, giao diện bỏ kết quả cũ ngay, luồng đọc kiểm tra hủy ở lần đọc tiếp theo. Kết nối đang chờ có thể còn chạy đến timeout.

## 4. Chạy lại trên Windows PowerShell

Đặt working directory tại `D:\Meowsic-Rust`. Cần MinGW-w64 `gcc` và `windres` trong PATH để nhúng icon EXE. Rust GNU đã cài; không dùng mặc định MSVC. Giới hạn 1 job vì máy từng còn khoảng 3,8 GB RAM trống. Chạy từng lệnh và dừng nếu exit code khác 0.

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
rtk git status -sb
rtk rustc -Vv
rtk cargo fmt --check
rtk cargo test -j1 --locked
rtk cargo build -j1 --locked
rtk cargo build --release -j1 --locked
rtk proxy certutil -hashfile target\release\meowsic.exe SHA256
rtk proxy powershell -NoProfile -File tests\glass.ps1 -ExePath target\release\meowsic.exe
rtk proxy powershell -NoProfile -File tests\glass.ps1 -ExePath target\release\meowsic.exe -Smoke
```

Hai lệnh cuối chạy trên desktop riêng, không chuyển màn hình của người dùng. Các lệnh mở EXE trực tiếp và script SMTC riêng có thể hiện cửa sổ trên desktop đang dùng. Script SMTC dùng Windows PowerShell 5.1 và sqlite3.exe trong PATH, tự tạo thư mục tạm, hai WAV và DB riêng. Bỏ `--compact` để chạy 1180×760, bỏ `--sample` để kiểm tra thư viện rỗng. Thêm `--offline --queue`, `--playlists` hoặc `--profile` để kiểm tra các màn hình khác. Luôn giữ `--smoke` khi thử bố cục để dùng SQLite trong RAM.

Dùng riêng `--smoke --search` để tìm nhạc Sơn Tùng M-TP, thử phát ở âm lượng 0 và chờ ảnh hiện ra. Cần mạng và thiết bị âm thanh. Ảnh ghi đè cạnh EXE: `meowsic.png`, `meowsic-light.png`, `meowsic-glass.png`. Xem stdout/stderr. Test mở rộng cần mạng, tải nhạc mẫu và phát qua thiết bị âm thanh thật ở mức nhỏ:

```powershell
$env:MEOWSIC_TEST_WAV = (Resolve-Path .\target\probe.wav).Path
rtk proxy cargo test -j1 --locked -- --include-ignored --nocapture --test-threads=1
```

Fixture đã có: 64.044 bytes, PCM16 mono 8 kHz, 4 giây, 440 Hz. Nếu mất, tạo lại trong thư mục test bằng `ffmpeg -n -f lavfi -i sine=frequency=440:sample_rate=8000:duration=4 -ac 1 -c:a pcm_s16le -bitexact target/probe.wav` nếu có ffmpeg. Đừng chạy `cargo clean` trước khi giữ fixture. Phân biệt lỗi test mạng với lỗi offline.

## 5. Bản đồ mã và các giới hạn đã xác định

- `src/main.rs`, `theme.rs`, `smoke.rs`, `media.rs`: eframe/egui 0.32.3 trên wgpu 25, không phải renderer UI viết hoàn toàn từ đầu. `src/ui/` dựng bố cục duy nhất bằng egui. Thẻ Khám phá là lối tắt để tìm trên YouTube, không tự nạp bảng xếp hạng. Chưa có radio trực tuyến tự động.
- `src/audio.rs`, `eq.rs`, `loudness.rs`: rodio 0.22.2, theo mặc định Windows hoặc đầu ra đã chọn. Hai bộ lọc tái sử dụng từ PC cũ có **GPL-3.0-only**, giữ thông báo và rà nghĩa vụ phân phối mã nguồn trước phát hành. Chưa có WASAPI Exclusive, bit-perfect end-to-end, gapless, crossfade. Không gọi test bypass EQ là bit-perfect toàn hệ thống.
- `src/library.rs`, `metadata.rs`, `artwork.rs`: SQLite, nhập file/kéo thả, yêu thích, tạo/thêm/bỏ bài playlist, queue, lặp/trộn, lưu khi thoát bình thường; chưa phục hồi crash. Chỉ số bài phụ thuộc thứ tự rowid và import nối cuối. Không thêm xóa/reorder thư viện trước khi xử lý lại mapping. Đọc tag và ảnh nền, chưa cache metadata bền vững.
- `src/lyrics.rs`: ưu tiên LRC cạnh file, LRCLIB thủ công cho nhạc trên máy, tự tìm khi mở lời bài trực tuyến ở bảng bên hoặc Cinema, cache SQLite khi nhận kết quả, offset từng bài ±30 s, click tua. Chưa có đầy đủ các nguồn lời cũ.
- `src/recommendations.rs`: xếp hạng offline tối đa 30 từ tag/tên file, yêu thích, lịch sử, giãn nghệ sĩ. Lịch sử ghi ngay khi load thành công, **không** phải tín hiệu nghe thật. Gợi ý tâm trạng tính riêng thời gian nghe và bỏ qua sớm trong phiên. Còn thiếu học skip/repeat dài hạn, 3 khoảng thời gian, 35 thể loại, Daily Mix, radio online, phản hồi. Tham khảo `pc/lib/recommendation.js` của bản cũ; không bê lỗi ưu tiên lịch sử lấn át bài mới.
- `src/youtube.rs` hiển thị kết quả, `src/youtube/covers.rs` tải ảnh trên tối đa bốn luồng cho mỗi truy vấn. `src/youtube/playback.rs` dùng cấu hình VISIONOS của PC cũ để lấy M4A trực tiếp nếu có, xác nhận videoId, kích thước và Content-Range. `src/youtube/progressive.rs` xử lý luồng AAC theo vùng 192 KiB. `src/online.rs` quản lý đệm và dùng tệp tạm cho đường dự phòng. Không lưu bài online vào hàng đợi cục bộ. Kết quả SoundCloud và TikTok dùng luồng trực tiếp nếu có. Không ghi token vào repo hay log.
- TikTok: oEmbed mẫu không có tên/tác giả; kiểm tra ID và dùng handle từ link khi thiếu. Từ khóa tìm trên YouTube + SoundCloud như PC cũ, không phải tìm kho TikTok trực tiếp. SoundCloud từng trả 0 cho truy vấn có dấu, thử lại không dấu được 10.
- Xem giới hạn Cinema, Island, OBS và cập nhật ở mục 2. Chưa kiểm thử đầy đủ Win10/11. Không cài hoặc đóng bản cũ để kiểm thử.
