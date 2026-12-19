**18/12/2026 21:59 · Gợi ý theo Meowsic PC.** Release 33.220.096 byte lúc 21:59:34. Đối chiếu ba thứ tự với JS gốc trên phiên mẫu, 85 kiểm thử mặc định đạt. Hai kiểm thử mạng riêng qua với 20 nghệ sĩ/kênh trên trang chủ, radio V-Pop có 7 nghệ sĩ trong 8 bài đầu. Smoke Release PID 7176 phát, thêm 44 bài và thoát bình thường. Chưa đo chất lượng theo thời gian trên dữ liệu người dùng. Xem [bàn giao](../../HANDOFF.md). Đã trả khóa.

**17/12/2026 23:06 · Dùng chung lời Rustamic.** Release 32.983.552 byte lúc 23:06:23. Sửa đảo tên bài và nghệ sĩ cho kênh có bí danh. 78 kiểm thử đạt, kiểm tra riêng cache thật 32 dòng trên Cinema và SQLite trong RAM. Đã kiểm tra gói UTF-8 mẫu qua pipe trên Release, chưa thử phát trực tiếp cả bài. Giữ tiến trình bản trước 9220 và 16080. Đã trả khóa.

**17/12/2026 19:45 · Thao tác tìm kiếm và dọn dữ liệu thử.** Release 32.969.216 byte. Đạt 76 kiểm thử mặc định, hai màn hình Release và kiểm thử lưu âm thanh từ cả ba nguồn. TikTok có lúc mất kết nối, đã thêm đường đọc thông tin nhạc từ trang công khai và kiểm tra lại thành công. Đã xóa tệp thử cũ trong target, giữ probe.wav và hai tiến trình cũ. Xem [bàn giao](../../HANDOFF.md).

**17/12/2026 16:12 · Yêu thích và playlist.** Release 32.882.688 byte lúc 16:12:33. Đã thêm nút tim và dấu cộng trong Cinema, trên thanh phát và dấu cộng khi rê chuột ở kết quả. Đạt 72 kiểm thử mặc định và 3 ca trực tuyến bổ sung. Đã thử chuyển qua lại và tự chuyển YouTube sang WAV, tra lại TikTok và SoundCloud từ playlist, phát và tua. Một bài SoundCloud chỉ có 29,75 giây nghe thử. Hai ca Cinema bản Release đạt. Giữ nguyên tiến trình cũ 20280 và 21620. Xem [bàn giao](../../HANDOFF.md). Đã trả khóa.

**17/12/2026 15:35 · Radio và học theo phiên.** Release 32.851.456 byte lúc 15:35:23. Giao diện thử PID 36676 với 39 bài. Hai trang radio V-Pop thêm 42 và 16 bài sau lọc, 7 nghệ sĩ trong 8 bài đầu. SoundCloud Station có 50 bài, Related trả 40 mục trước lọc trùng. Kiểm thử 87/90 và 3/3 khi thử lại, có HTTP 503 MusicBrainz. Học từ metadata, chưa đo chất lượng gợi ý theo thời gian. Xem [bàn giao](../../HANDOFF.md). Đã trả khóa.

**17/12/2026 14:24 · Giữ mạch V-Pop.** Release 32.645.120 byte lúc 14:24:06. Đạt 78 kiểm thử và 2 kiểm thử chạy lại với MEOWSIC_TEST_WAV. Đã thử trộn ba lần và tự chuyển bài thật. Đổi tên EXE phiên cũ thành meowsic-0023.exe, giữ PID 22352 và 24828. Xem [bàn giao](../../HANDOFF.md). Đã trả khóa.

**17/12/2026 00:23 · Rustamic, kính và âm lượng.** Release 32.619.008 byte lúc 00:23:39. Đạt 76/76 kiểm thử mở rộng, -Smoke, -HomeView, -Island. RAM đỉnh trung bình khi tải trang chủ giảm từ 310 xuống 297 MiB qua ba lượt cho mỗi bản khi tắt Island. Bài thử resize trên desktop riêng còn lỗi đóng quá hạn. Xem [bàn giao](../../HANDOFF.md). Đã trả khóa.

**17/12/2026 00:03 · Trang chủ và Cinema.** Release 30.092.288 byte lúc 00:03:28. Đạt 72/72 kiểm thử mở rộng. Lịch sử một bài Chillies cho gợi ý từ nhiều nghệ sĩ, có kiểm tra phát và lọc đoạn ngắn. Đã kiểm tra Cinema ở cửa sổ cao với lời và ảnh bìa, video, trang chủ sáng nhỏ và tối. Có lỗi đóng quá hạn 5 giây trong bài thử resize Glass với cả bản này và bản 23:46, chưa rõ nguyên nhân. Giữ phiên cũ PID 10044. Xem [bàn giao](../../HANDOFF.md). Đã trả khóa.

**23:46 · Khám phá, ảnh bìa, thanh tua và tìm kiếm.** Release 30.069.248 byte lúc 23:46:43. Đạt 69/69 kiểm thử mở rộng. Ba trang tìm “Sơn Tùng M-TP” có 174 kết quả sau lọc trùng ở lần cuối. Đã thử trang chủ sáng và tối, Glass và dự phòng, phát trực tuyến và Cinema trên desktop riêng. Xem [bàn giao](../../HANDOFF.md) và `target/redesign-final.log`. Đã trả khóa.

**23:29 · Playable home and short queues.** Release 29,966,336 bytes at 23:29:30. All 67 extended tests passed. Home fetched 12 short songs, verified public stream availability, persisted the results and passed a headless startup-card click through actual muted playback. Online recent listening is stored after 20 seconds of active playback. No initial profile defaults to Vietnamese indie, V-Pop and pop. Online queues filter missing or >=360-second durations, long manually selected songs can play separately. See [root handoff](../../HANDOFF.md). Locks released.

**22:59 · Streaming and Windows output.** Release 29,903,872 bytes at 22:58:21. All 65 tests passed. Extended direct_probe verified queue, muted output, decoded samples and seeks for a TikTok link, a full HLS SoundCloud song and a preview. Confirmed Windows Speakers reconnect and continued progress. Physical unplug still unverified. See [root handoff](../../HANDOFF.md). Locks released.

**22:39 · Lyrics, artwork and queue.** Release 29,712,896 bytes at 22:39:05. 50 default and 64 extended tests passed. Verified lyrics panel and cache for Yellow, cover trimming on supplied screenshot and automatic YouTube transition. Private desktop Glass, fallback and Cinema passed. Previous running binary preserved as meowsic-2222.exe. See [root handoff](../../HANDOFF.md). Locks released.

**22:23 · Streaming and Windows Glass resize.** Release 29,678,080 bytes at 22:22:47. 47 default tests and all 60 extended tests passed. Indexed YouTube AAC plays from byte ranges, seeks by fragment and preloads the next search result when autoplay is enabled outside data saver. Release PID 45232 played Ricky Guitar with 192 KiB buffered. Cinema PID 12892 passed. Private desktop resize PID 40540 retained WS_EX_NOREDIRECTIONBITMAP through both cycles. Visual confirmation on an interactive desktop remains open. Use tests/glass.ps1 to keep test windows off the user's desktop. See [root HANDOFF.md](../../HANDOFF.md). Locks released.

**22:01 · Long YouTube playback and mood suggestions.** Release 29,603,840 bytes at 21:59:38. Reproduced HTTP 403 on Ricky Guitar, added limited retries and validated range resume, progress and readable errors. Removed trailing search play icons and normalized styled titles. Added session-only mood scoring and six manual choices in Discover. 45 default and all 56 extended tests passed. Release playback PIDs 33868 and 10352 passed, SMTC PID 8172 closed in 87 ms. Read [root HANDOFF.md](../../HANDOFF.md) for limitations. Locks released.

**21:44 · Cinema, PC settings, song colors.** Release 29,539,840 bytes at 21:44:01. No PRE or 3D Space. Both binaries Windows GUI. 40 default tests passed and all 50 extended tests passed including SoundHelix and Media Foundation video seeking. Release cinematic YouTube playback PID 12820, SMTC PID 23732 exited in 105 ms, standalone Island render PID 14692, loopback OBS PID 18196 returned HTTP 200 and 310,110 bytes of cover art. See [root HANDOFF.md](../../HANDOFF.md) for captures, shortcuts, limitations and open verification. Locks released.

**21:11 · Single native music UI.** Release 28,067,840 bytes at 21:10:35. MotlySCL-style layout with bottom player, Apple Music styling. Removed previous layouts. Persistent Dark, Light, Liquid Glass, with fallback. Keep vendor/egui-wgpu and its MIT license for DX12 composition. GUI subsystem verified on both builds. Measured real desktop color changes on PID 11552. 41 tests passed excluding two SoundHelix probes. SMTC PID 44876 closed in 103 ms. YouTube Release PID 25744 passed. Read [HANDOFF.md](../../HANDOFF.md). Locks released.

**20:49 · In-app YouTube playback and artwork.** Removed PRE. Release 28,206,592 bytes at 20:48:31. 34 default and 41 extended tests passed excluding two SoundHelix probes. Verified click without browser launch, cover, playback and seeking for Yellow. Release --smoke --search PID 25580 played Chúng ta của hiện tại muted and captured the player on DX12. SMTC PID 17152 closed in 96 ms. SoundCloud artwork verified. Audio still needs an authorized SoundCloud preview or a playable YouTube search result. See [root HANDOFF.md](../../HANDOFF.md). Locks released.

**20:33 · Native PC layout.** Release 28,097,536 bytes built at 20:29:53. Standard Meowsic PC is the default for new libraries, with Minimal and Apple Music available. Bundled Be Vietnam Pro under OFL and cat avatar. DX12 smoke passed for home, empty library, compact window, offline with queue, guest profile, playlists and Apple Music. SMTC PID 34832 passed, closed in 87 ms. Formatting and 33 default tests passed, 39 passed in the extended run excluding two SoundHelix downloads. See [root HANDOFF.md](../../HANDOFF.md) for details and remaining differences. Locks released.

**20:13 · Release 27,127,296 bytes at 20:09:12.** Integrated 19 supplied icons, embedded multi-size Windows icon via windres, verified EXE icon extraction, both layouts, SMTC PID 4416. 33 default tests passed. Extended run with SoundHelix stalled during the MP3 transfer and was stopped. All 39 remaining tests passed. Locks released.

**19:47 · Read [root HANDOFF.md](../../HANDOFF.md) first. Release 26,946,560 bytes, 40/40 Rust tests passed, DX12 smoke on both profiles.** Windows SMTC verified with isolated WAVs and unique session via tests/smtc.ps1. Fixed paused seeks within a second. One of four measured runs timed out closing, five subsequent checks passed. RAM above target. Fixed Vietnamese glyphs, compact navigation, added sample UI and interaction tests. Verified HTTPS playback, seek, local switch, stale response cancellation. No proof of native YouTube, SoundCloud or TikTok playback.

19:16 · Paused by user for transfer. SMTC source added, test/build interrupted. Last verified EXE and 35 passing tests predate SMTC. Locks released.

T-018 · 19:13:30 Native DSP. Reused GPL-3.0-only EQ and loudness modules from original PC native engine (preserve notices and account for licensing before distribution). Real-time gain controls, automatic headroom and normalized playback. 35/35 tests including DSP response, disabled bypass, database settings and audio probe. Dx12 smoke PID 11024 exited. Manual EQ UI verification pending.

T-018 · 19:11:27 TikTok music discovery. First probes 25/27: public oEmbed omitted title/author, Vietnamese SoundCloud search empty. Validate embed_product_id and use URL handle when absent; retry folded query. 27/27 incl. 20 YouTube + 10 SoundCloud matches and one public video ID verified. DX12 PID 30896 exited. No native TikTok audio. Next: audio DSP, UI and provider parity.

T-018 · 19:08:17 SoundCloud preview path integrated for official MP3 previews only. No configured SOUNDCLOUD_ACCESS_TOKEN; unauthenticated resolve HTTP 429; real provider playback unverified. 24/24 including URL validation and generic HTTPS playback, DX12 smoke 47604 exited. Next: TikTok support and remaining parity tasks.

T-018 · SoundCloud 19:02:53. Live Rust search returned 10 SoundCloud and 20 YouTube results. 23/23 tests passed, DX12 PID 38004 exited. Source switch discards pending channel. Search only, no SoundCloud stream. Next verify native SoundCloud playback or TikTok.

T-018 · HTTPS preview 18:58:24. 21/21 incl. real SoundHelix playback (485 ms) and temporary file removal. DX12 PID 20688 exited. Full-file buffering, not progressive. YouTube public sample aqz-KE-bpKQ: watch HTTP 200, no direct audio URLs, player UNPLAYABLE/LOGIN_REQUIRED. Do not claim YouTube playback. Continue other sources.

T-018 · YouTube search 18:55:45. Live Coldplay Yellow yielded 20 results. 20/20 tests including online checks, DX12 smoke 10700 exited. Result URL generation tested, not browser launch. No native stream yet. Next: native source playback.

T-018 · Direct HTTPS import 18:45:02. Tests 18/18: SoundHelix MP3 8,945,229 bytes / 44,100 decoded samples, invalid body and overwrite rejected. Debug 89,483,018 bytes; DX12 smoke PID 26916 exited. User chooses a new filename; downloads complete before library import. Not streaming; provider page URLs unsupported. Next: provider integration.

T-018 · Lyrics cache 18:42:51. 16/16 incl. SQLite reopen, sidecar priority, per-track timing, LRCLIB live and output probe. DX12 PID 39028 exited. Lookup result saved when panel receives it. Next priority online sources; full parity not achieved.

T-018 · Lyrics lookup 18:41:15. 15/15 including live LRCLIB Yellow / Coldplay (43 synced lines), DX12 smoke PID 20532. Manual online request when no LRC; no caching yet. No user data used in probe.

T-018 · Metadata 18:37:54. Single worker indexes song title/artist/album, search and offline picks use tags, filename fallback. 13/13 incl. tagged WAV from disk and artist precedence; DX12 PID 17996 exited. No persistent tag cache or manual UI check yet.

T-018 · Offline picks 18:35:29. 11/11 incl. recent database reopen, ranking, playback. Dx12 smoke 45012. History recorded at load, not a listen signal. Ranking currently uses Artist - Title names only. Next: index real metadata, refine feedback, populated UI test.

T-018 · Playback options 18:26:53. 10/10 tests incl. repeat modes, shuffle preserving current song, hardware 2x position 2.889s. DX12 PID 37012 exited. Rate changes pitch; no time-stretch. Next: populated UI, history and offline recommendations.

T-018 · Session checkpoint 18:22:34. Graceful exit saves queue, selected path, position, duration, volume. SQLite reopen and reordered library test; device resumed at 1s, paused 1.695s. 9/9 incl. LRC simulated click. DX12 PID 24448 exited; no crash recovery or populated UI test yet.

T-018 · UI checkpoint 18:18:37. Two initial native layouts + persisted preference, cover loading. GPU screenshots target/debug/{apple,meowsic}.png 1680x1080 sampled distinct backgrounds; no visual inspection. 7/7 tests including device. Next: populated UI checks, queue restoration, synced lyrics. Full feature parity pending.

T-018 · Playlist checkpoint 18:14:36: 6/6 tests incl. disk reopen, queue dedup, device probe; Dx12 smoke PID 15436 exited. Playlist create/add/remove and queue view integrated, not yet clicked manually. Next artwork and player profiles.

T-018 · Local playback checkpoint
Windows 11 x64 GNU, cargo build -j1, debug/meowsic.exe --smoke rendered via RTX 4060 Dx12. 4 tests passed including ignored playback_probe with MEOWSIC_TEST_WAV pointing at target/probe.wav (4s mono PCM). Pause held 700ms; seek 2s -> 2305ms. Not proof of physical sound or manual UI actions. SQLite likes/import tested in memory. Uses Windows file picker or drag-drop. No old profile access. Next: test actual UI + persistent playback state, queue, playlists, artwork, layout profiles, then remaining plan. Original checkout untouched. Parent model not verified as Astra; no delegation.
