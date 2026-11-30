# Kế hoạch UI desktop — việc nhỏ, mỗi việc một phép đo

Nguồn: `docs/thiet-ke-desktop.md` §3 (màn), §6 (khoảng thiếu), §8 (thứ tự). Chủ máy 23/11: *«bóc tách kế hoạch và công việc chi tiết hơn
nữa, mỗi việc phải càng nhỏ nhanh ngắn càng tốt»* · chọn bắt đầu bằng **khung Tauri**.

Quy ước: mỗi việc ≤ ~15 phút (ước lượng của tôi, **chưa đo** — việc nào quá thì tách tiếp), có **«xong khi»** đo được. 🅲 = bạn làm
(cần mắt/tay/mật khẩu) · 🅷 = tôi làm · ⛔ = chờ bạn quyết. Việc đổi mã lõi (`rust/`) luôn có test đỏ → xanh. Thứ tự: xong cả khối mới sang khối sau.

> **Trạng thái 23/11 09:05 (phiên kế nhiệm sau a91869f2):** W1 `293dc42` (gate xanh) · W2 trên nhánh `ui/w2`:
> `/api/sessions` có bản đệm 10 s (snapshot tốn ~4,7 s) + thread làm mới chịu được panic · giao diện THẬT ở `ui/`
> (index.html · app.js · live.css · style.css chép từ bản mẫu; không bước build; CSP `default-src 'self'`) ·
> bộ kiểm `ui-test/e2e.mjs` bằng TRÌNH DUYỆT THẬT (Chromium + WebKit), máy chủ + dữ liệu phiên THẬT: **38/38 đạt**
> (STT liên tục · tìm/lọc so với API · thu gọn menu · XSS nội dung phiên · lỗi/mất kết nối/401/rỗng giữ «dữ liệu CŨ»
> thay vì «0 phiên» · vé dùng lại ⟹ 401). Ca giả lỗi dùng `page.route` — khai báo ở đầu tệp, không phải nghiệm thu dữ liệu.
> `ui-test/` là gốc pnpm riêng, cài bằng `cong-node cai` (cùng inode với kho chung: 0 byte nhân bản). Ảnh: `.tmp/ui-shots/`.
>
> **23/11 — phần còn lại của W2 nay XONG:** `./gate.sh` ĐẦY ĐỦ trên `ui/w2` **GATE_EXIT=0** (FMT/CLIPPY/WIN/LINUX/BUILD/DOC 0 ·
> MAU_SO 251 · DA_CHAY 251/251 · FAILED 0 · đối chứng ngược của bộ chạy 101/0; log `.tmp/gate-uiw2-20261123.log`) ·
> `ui/` vào **cả 3 gói** (`dong-goi-{linux,mac,windows}.sh` dừng mã 2 nếu thiếu `ui/index.html`) + **cả 3 trình cài** chép
> `ui/` cạnh binary CLI, `--verify`/`-Verify` **ĐỎ được** khi thiếu · README mục «`huba ui`».
> Đo trên **BẢN CÀI** (gói `huba-linux-02de23e`, sha256 `549e91ef…`; hubd pid 544212, `--verify` KHỚP `ccdfb563…`):
> `.tmp/kiem-ui-ban-cai.py` **15/15** (vé một lần → 303 + cookie HttpOnly/SameSite=Strict · vé dùng lại 401 ·
> 3 tệp tĩnh từ `~/huba/ui` · `/api/sessions` 11 phiên = `huba sessions` 11 · chặn `../../etc/passwd`).
> **Đối chứng ngược**: rút `~/huba/ui` ⇒ `--verify` = 1 (❌ thiếu index.html) và `huba ui` báo «không thấy thư mục giao diện»;
> trả lại ⇒ verify = 0. ⚠ `install_update.ps1` **CHƯA đo** (máy không có `pwsh`).
> **Chưa làm:** K3 (chat đọc một phiên) · K4 (gửi từ app) · ⛔ mức «gốc» chủ máy cần (K3.5) · Linux chỉ có Firefox
> ⟹ `huba ui` mở tab, chưa phải cửa sổ riêng (W3.1).

## PHƯƠNG ÁN W — giao diện là trang web do huba phục vụ (thay K0–K2 nếu bỏ Tauri)

**Cách hoạt động (đều dựa trên mã đã có, đã đọc 23/11):**
- `huba ui` = lệnh mới, cùng khuôn `huba accounts`: mở cổng **127.0.0.1** (đã có `localserver::bind_loopback`), phục vụ tệp tĩnh + API JSON.
  Giai đoạn đầu chạy như tiến trình riêng (đọc snapshot bằng thư viện huba); khi cần gửi lệnh mới nhúng vào `hubad` để dùng chung hàng lệnh với Telegram.
- Cửa sổ: dùng `localserver::open_window` đã có — macOS mở Chrome/Edge/Brave bằng `--app` (cửa sổ riêng, không thanh địa chỉ), Windows `start` (Edge có sẵn),
  Linux `xdg-open`. ⚠ Máy Ubuntu này chỉ có **Firefox** (không Chrome/Chromium): sẽ là tab trình duyệt thường, không phải cửa sổ riêng.
- Giao diện: **tái dùng bản mẫu đã có** `docs/ui/{index.html,app.js,style.css,reports.js,vendor}` (ECharts offline; ảnh `previews/`, đã qua Playwright Chromium+WebKit 3/3 ngày 15/11),
  thay dữ liệu mẫu bằng gọi `/api/*`. Không dựng lại bằng React ở bước đầu.
- An toàn (vé hiện tại = giờ hệ thống + địa chỉ con trỏ, không đủ cho app sống lâu — thiết kế §6): token ngẫu nhiên từ hệ điều hành, đổi vé URL → cookie
  `HttpOnly; SameSite=Strict`; kiểm `Host` (chống DNS-rebinding) và `Origin` khi POST; giới hạn body; chặn `..`.
- Chọn thư mục native: trình duyệt không trả đường dẫn thật ⟹ `hubad` gọi hộp thoại hệ điều hành (Windows đã có mẫu FolderBrowserDialog ở `cai.ps1`).
- Đường lui sang Tauri: vỏ Tauri chỉ trỏ vào `http://127.0.0.1:<cổng>`, **frontend không đổi dòng nào**.

**Mất so với Tauri:** khay hệ thống, thông báo native (dùng Telegram + Web Notifications), cửa sổ riêng trên Linux không có Chrome, tự cập nhật theo kiểu app.
**Được:** không `sudo`, không thư viện WebView, không thêm tệp `.exe` chưa ký (Windows Smart App Control đã chặn `huba.exe`), Playwright kiểm thật trên Chromium/WebKit.

| # | Việc | Xong khi | Ai |
|---|---|---|---|
| W0.1 | Đóng tab cài `sudo` đang mở (không cần nữa) | tab đóng | 🅲 |
| W0.2 | Đọc `docs/ui/app.js`: liệt kê chỗ nào đang dùng dữ liệu mẫu | danh sách `file:line` ghi vào sổ này | 🅷 |
| ✅ W1.1 | Test ĐỎ: `GET /api/health` không cookie ⟹ 401 | test đỏ đúng lý do | 🅷 |
| ✅ W1.2 | Token 128-bit từ hệ điều hành (`getrandom` đã có trong `Cargo.lock`, chưa là phụ thuộc trực tiếp — kiểm bản và thêm) | hai token liền nhau khác nhau, dài 32 hex | 🅷 |
| ✅ W1.3 | Vé URL một lần → cookie `HttpOnly; SameSite=Strict` | dùng lại vé lần hai ⟹ 401 (đối chứng ngược) | 🅷 |
| ✅ W1.4 | Kiểm `Host` = `127.0.0.1:<cổng>` | `Host: evil.com` ⟹ 403; đúng ⟹ 200 | 🅷 |
| ✅ W1.5 | POST kiểm `Origin` | Origin lạ ⟹ 403 | 🅷 |
| ✅ W1.6 | Giới hạn body 1 MiB | body 2 MiB ⟹ 413; 1 KiB ⟹ 200 | 🅷 |
| ✅ W1.7 | Phục vụ tệp tĩnh từ thư mục `ui/` cạnh binary | `GET /` ra index.html; `GET /../x` ⟹ 400/404 | 🅷 |
| ✅ W1.8 | Lệnh `huba ui`: mở cổng, in URL, gọi `open_window` | chạy tay thấy trang mở | 🅷 + 🅲 liếc |
| ✅ W2.1 | `/api/sessions` trả JSON snapshot thật | số phiên = số phiên của `huba sessions` | 🅷 |
| ✅ W2.2 | Nối danh sách phiên của bản mẫu vào API | ảnh chụp có phiên thật | 🅷 |
| ✅ W2.3 | Ba trạng thái rỗng / lỗi-dữ liệu cũ / bình thường | giả lỗi đọc ⟹ «Dữ liệu cũ», không hiện rỗng | 🅷 |
| ✅ W2.4 | Playwright Chromium + WebKit: mở bằng cookie, N hàng = API, 0 lỗi console | exit 0 cả hai engine | 🅷 |
| ✅ W2.5 | `./gate.sh` đầy đủ trên nhánh `ui/w2` | `GATE_EXIT=0` · 251/251 · FAILED=0 · WIN/LINUX đo được (log `.tmp/gate-uiw2-20261123.log`) | 🅷 |
| ✅ W2.6 | `ui/` vào 3 gói cài + 3 trình cài | gói Linux có `ui/` 4 tệp; cài ⟹ `~/huba/ui`; **rút `ui/` ⟹ `--verify`=1** rồi trả lại ⟹ 0 | 🅷 |
| ✅ W2.7 | README mục «`huba ui`» | nói đúng việc đang làm được, nói rõ K3/K4 CHƯA có | 🅷 |
| ✅ W3.1 | Linux: ưu tiên `chromium`/`google-chrome` `--app` nếu có | máy có Chrome ⟹ cửa sổ riêng; máy chỉ Firefox ⟹ rơi về `xdg-open` (đo cả hai nhánh) | 🅷 |

**W3.1 đã đo (23/11, nhánh `ui/w3`):** `rust/tests/open_window_linux.rs` — 7 ca bằng trình duyệt GIẢ trong `PATH` riêng (có chromium · chỉ xdg-open · thứ tự `google-chrome` trước `chromium` · tệp không chạy được bị bỏ qua · tệp hỏng đứng đầu không chặn ứng viên sau · `open_window` trả về ngay dù trình duyệt còn sống · mục rỗng trong `PATH` không chạy chương trình cạnh cwd). Đối chứng ngược: 5 lỗi cấy (đợi trình duyệt · bỏ kiểm quyền · đảo thứ tự · quên `--app` · chạy chương trình cạnh cwd) ⟹ cả 5 ĐỎ, mã gốc XANH (`bash scripts/dot-bien-w31.sh`, thoát 0 = bắt đủ 5). ⚠ **Chưa đo trên Chrome THẬT**: máy này chỉ có Firefox nên nhánh `--app` mới chỉ chạy với bản giả; nhánh `xdg-open` là nhánh máy này đi thật.

K3 trở đi giữ nguyên (đọc nhật ký, gửi…), chỉ khác là gọi qua `/api/*`.

## K0 — Điều kiện máy (Linux, máy này) — CHỈ khi chọn Tauri
| # | Việc | Xong khi | Ai |
|---|---|---|---|
| K0.1 | Cài 7 gói apt (WebKitGTK, GTK3, libsoup, librsvg, appindicator, patchelf) | log `.tmp/cai-tauri-deps.log` có `DEPS_EXIT=0` | 🅲 gõ mật khẩu (tab đã mở) |
| K0.2 | Kiểm thư viện thấy được | `pkg-config --modversion webkit2gtk-4.1` ra số | 🅷 |
| K0.3 | Thử mạng tải crate (cargo có vướng IPv6 như npm không) | `cargo fetch` một crate Tauri xong, không treo | 🅷 |
| K0.4 | Cài `tauri-cli` 2.x (chạy nền) | `cargo tauri --version` ra 2.x | 🅷 |
| K0.5 | Chốt chỗ đặt: `huba/desktop/`, workspace Cargo riêng, KHÔNG đụng crate `rust/` | thư mục + `Cargo.toml` rỗng, `cargo metadata` đọc được | 🅷 |

## K1 — Khung chạy được (spike Linux) — §8 bước 1
| # | Việc | Xong khi | Ai |
|---|---|---|---|
| K1.1 | `cargo tauri init` + Vite + React-TS vào `desktop/` | `cargo tauri info` không báo thiếu | 🅷 |
| K1.2 | Chuyển `desktop/` sang pnpm: `package.json` + `pnpm-lock.yaml`, cài bằng `cong-node cai` (luật gom một chỗ) | `node_modules` nhập hardlink từ `.pnpm-store`, `quet-muon-node-modules.py` vẫn sạch | 🅷 |
| K1.3 | Dựng debug lần đầu (chạy nền, có thể lâu) | tệp `target/debug/<app>` có; ghi thời gian dựng | 🅷 |
| K1.4 | Mở cửa sổ trống | tiến trình sống ≥ 10 s + ảnh chụp màn hình có cửa sổ | 🅷 + 🅲 liếc ảnh |
| K1.5 | Header toàn chiều ngang: logo + «huba» (tĩnh) | ảnh khớp mẫu `docs/ui/index.html` | 🅷 |
| K1.6 | Menu trái 8 mục (Chat · Phiên · Báo cáo token · Tài khoản & model · Kết nối · Dự án · Hoạt động · Cài đặt), hàng đầu = nút thu gọn | thu/mở không làm header nhảy (đo chiều rộng header trước/sau) | 🅷 |
| K1.7 | Token giao diện: nền sáng trung tính, MỘT màu nhấn xanh, chữ + icon cho trạng thái | tệp token CSS duy nhất; không còn màu viết cứng ngoài tệp đó (grep) | 🅷 |

## K2 — Nối lõi, chỉ ĐỌC (danh sách phiên thật) — §6 dòng `sessions.rs`
| # | Việc | Xong khi | Ai |
|---|---|---|---|
| K2.1 | Đọc mã: hàm công khai nào trả snapshot phiên (`sessions.rs:5834` quanh đó) | ghi `file:line` + chữ ký hàm vào sổ này | 🅷 |
| K2.2 | `desktop/src-tauri` phụ thuộc crate `huba` bằng đường tương đối | `cargo build` xanh, 0 cảnh báo mới | 🅷 |
| K2.3 | Lệnh Tauri `ping` → trả phiên bản huba | frontend hiện đúng chuỗi phiên bản | 🅷 |
| K2.4 | Lệnh `list_sessions` gọi hàm ở K2.1, trả JSON | gọi từ frontend ra đúng **số phiên** như `huba sessions` (so hai số) | 🅷 |
| K2.5 | Hiện JSON thô trong `<pre>` | thấy cùng số phiên trên cửa sổ | 🅷 |
| K2.6 | Bảng phiên: cột STT liên tục, nền chẵn/lẻ, tìm + phân trang trên TOÀN tập | đổi trang STT vẫn nối tiếp; gõ tìm lọc đúng | 🅷 |
| K2.7 | Ba trạng thái bắt buộc: rỗng («Chưa có phiên» + nút Mở phiên) · lỗi/dữ liệu cũ (giữ ảnh trước, KHÔNG báo 0 phiên) · bình thường | **đối chứng ngược**: giả lỗi đọc ⟹ hiện «Dữ liệu cũ», không hiện rỗng | 🅷 |
| K2.8 | Tự làm mới 5 s + mốc «đọc lúc hh:mm:ss» | mốc đổi đúng nhịp; mở 2 phiên thật ⟹ số hàng đổi | 🅷 |

## K3 — Chat đọc một phiên — §3 «Chat», §6 `sessions.rs:6961`
| # | Việc | Xong khi | Ai |
|---|---|---|---|
| K3.1 | Lệnh `read_transcript(id, giới hạn)` dùng bộ đọc hiện có; ghi rõ nó **cắt/bỏ record lạ** | số lượt = số lượt trong nhật ký thật (đếm bằng `jq`) | 🅷 |
| K3.2 | Timeline: user/assistant text, Unicode, đa dòng | một phiên thật hiện đủ, không vỡ tiếng Việt | 🅷 |
| K3.3 | Markdown an toàn + nút copy code; KHÔNG chạy HTML/JS của model | chuỗi `<script>` trong nội dung hiện thành chữ (ca âm) | 🅷 |
| K3.4 | Ngăn phải 3 tab: Phiên / Nội dung gốc / Hoạt động (khung, chưa có dữ liệu) | 3 tab chuyển được, không lỗi console | 🅷 |
| K3.5 | ⛔ Tab «Nội dung gốc»: mức raw cần lấy | chờ bạn chốt «mức gốc» (§2) — **không tự suy** | 🅲 |

## K4 — Gửi một câu từ desktop — §6 `pipeline.rs:8242/11285` (hàm private)
| # | Việc | Xong khi | Ai |
|---|---|---|---|
| K4.1 | Đọc 2 hàm gửi hiện có, liệt kê rào cần giữ (kiểm đích, kiểm nhật ký) | danh sách rào có `file:line` | 🅷 |
| K4.2 | Test ĐỎ: hàm gửi dùng chung chưa tồn tại ngoài pipeline | test biên dịch/chạy đỏ đúng lý do | 🅷 |
| K4.3 | Tách `send_to_session` công khai, pipeline Telegram gọi lại | test xanh + toàn bộ test Telegram cũ vẫn xanh | 🅷 |
| K4.4 | Lệnh Tauri `send` + ô nhập; hiện «đã gửi tới bước nào» | gõ từ desktop ⟹ nhật ký phiên có đúng câu | 🅷 |
| K4.5 | Kết quả mơ hồ KHÔNG tự gửi lại; giữ nguyên bản nháp | giả «mất ACK» ⟹ bản nháp còn, không gửi đôi | 🅷 |
| K4.6 | Kiểm chéo desktop ↔ Telegram: gõ ở app, thấy 💤 ở Telegram | log hubd có tin `session_change` của lượt đó | 🅷 + 🅲 liếc |

## K5 — Báo cáo token (thiết kế §9; nhánh `ui/k5-token`, 30/11)
Đo trước khi làm (30/11, nhật ký thật): CLI ghi MỘT dòng cho mỗi khối nội dung của cùng một lượt và chép nguyên `usage` ⟹
`6c397cb0…` có 1.901 dòng usage / 927 `message.id`; toàn máy 289 tệp, 718 MB, 63.908 dòng ⟹ 27.443 lượt. Mọi `~/.claude-accN/projects`
là symlink về CÙNG một thư mục ⟹ tài khoản KHÔNG suy được từ nhật ký (nhóm «chưa quy thuộc», thiết kế §9).

| # | Việc | Xong khi | Ai |
|---|---|---|---|
| ✅ K5.1 | `usage.rs`: đọc nhật ký Claude, khử trùng theo `message.id`→`requestId` (cả xuyên tệp), thiếu trường = `None` không phải 0, đếm dòng hỏng/synthetic/xung đột | `tests/usage_claude.rs` đỏ (chưa có module) → xanh 6/6; cấy «bỏ khử trùng» ⟹ 3 đỏ | 🅷 |
| ✅ K5.2 | Subagent (`<phiên>/subagents/*.jsonl`) tính vào phiên cha, không nhân đôi | ca `quet_thu_muc_gom_ca_subagent…` | 🅷 |
| ✅ K5.3 | Bộ đệm theo tệp (cỡ + mtime) — chỉ đọc lại tệp đổi | ca `bo_nho_chi_doc_lai…`: không đổi ⟹ 0 tệp đọc lại; tệp mất ⟹ lượt biến mất | 🅷 |
| ✅ K5.4 | `GET /api/usage` (làm mới 60 s, lỗi GIỮ bản cũ) — khối ngày×model×phiên + nguồn/độ phủ | đối chiếu bộ đếm Python ĐỘC LẬP trên nhật ký thật: 6/6 chỉ số KHỚP (`ui-test/doi-chieu-usage.py`) | 🅷 |
| ✅ K5.5 | Màn «Báo cáo token»: thẻ tổng · 4 biểu đồ ECharts (offline, `ui/vendor`) · bảng theo phiên STT/tìm/phân trang · CSV · tab Nguồn | `ui-test/e2e-bao-cao.mjs` Chromium+WebKit 36/36 trên máy chủ + nhật ký THẬT; cấy 2 lỗi giao diện ⟹ 4 đỏ | 🅷 |
| ✅ K5.6 | Phiên opencode: đếm token theo LƯỢT từ kho `opencode.db` của từng acc (quy thuộc tài khoản được) · reasoning hiện riêng, không cộng · chênh với bộ đếm phiên nói ra ở tab Nguồn · ô lọc CLI + Tài khoản | `tests/usage_opencode` 2/2 (cấy «cộng reasoning» ⟹ đỏ) · tổng opencode trên màn 1.685.923.269 = cộng thẳng bằng `sqlite3` trên 3 kho · e2e 44/44 (lộ + sửa: acc10 chỉ có lượt lỗi từng hiện «≥ 0», nay «chưa đo») | 🅷 |

**Đo trước cho K5.6 (30/11, chỉ đọc kho acc8/acc9):** mỗi lượt có `session_message.type='assistant'` với `data.tokens = {input, output, reasoning, cache:{read,write}}`
(acc8 4.820 lượt `opencode-go` · acc9 2.824 lượt `openai`). ① `input` KHÔNG gồm cache: `cache.read > input` ở 4.743/4.820 và 2.768/2.824 lượt
⟹ input tổng = input + cache.read + cache.write (cùng ngữ nghĩa Claude). ② Bộ đếm của PHIÊN (`session_v2.tokens_*`) là TÍCH LUỸ và
KHÔNG bằng tổng các lượt còn trong kho (acc9 `ses_e20c76…`: phiên 1.264.389 vs tổng lượt 835.841 input) ⟹ lấy theo LƯỢT, công bố phần
chênh với bộ đếm phiên là «không quy về lượt». ③ `reasoning` có ở 3.402 + 2.035 lượt, CHƯA biết có nằm trong `output` không ⟹ hiện
riêng, KHÔNG cộng vào tổng cho tới khi đo được.
| ✅ K5.7 | Quy thuộc tài khoản cho lượt Claude theo `session-env/<id>` · `file-history/<id>` RIÊNG của từng acc (nhật ký chung qua symlink không nói được): đúng một acc ⟹ gán · nhiều acc ⟹ không đoán · thư mục symlink ⟹ bỏ + đếm | `tests/usage_quy_thuoc` 2/2 (RED trước; cấy «nhận symlink» ⟹ đỏ) · thật 30/11: 101/104 phiên gán được, 0 nhiều acc, còn 57 lượt (3,8 triệu token) chưa quy thuộc · e2e 46/46 | 🅷 |
| ✅ K5.9 | 🔴 SỬA (lộ khi làm K7.5, 30/11): dự án của token từng quy theo cwd của phiên ⟹ trên dữ liệu thật gần hết token về «(ngoài)» (quy theo cwd ĐẦU phiên: 98,9 % của 2,33 tỷ token/7 ngày). Nay `du_an` nằm trong KHOÁ của từng khối, quy theo cwd của TỪNG LƯỢT, cùng dạng với `folder` (`huba`, `AI/codetrail`); lượt có nhiều cwd (CLI ghi mỗi khối nội dung một dòng, giữa chừng shell `cd`/bị đặt lại — 1.871/28.084 lượt) thuộc dự án ĐẦU TIÊN nó đứng trong; gộp xuyên tệp không làm rơi cwd | `tests/usage_claude` 9/9 (3 ca mới, mỗi ca RED trước: `{"": 310}` · `{"": 90,…}` · `{"": 10,…}`) · THẬT `ui-test/doi-chieu-usage.py` (nay so riêng khối Claude + cắt theo mốc máy chủ đã đọc): 6/6 chỉ số + 12/12 dự án + số lượt nhiều cwd KHỚP bộ đếm Python độc lập — dwork 71,0 % · huba 11,6 % · remote 6,8 % · «ngoài» 3,7 % · `e2e-bao-cao` 52/52 (thêm R4e–R4g: bộ lọc Dự án trước đó CHƯA có ca đo nào). Kèm: bộ đối chiếu đã lệch 5/6 chỉ số từ K5.6 (cộng cả khối opencode) mà không ai chạy lại — đã sửa. CÒN: opencode chỉ có MỘT thư mục cho cả phiên ⟹ phần lớn token opencode vẫn «(ngoài)» (tính cả opencode: 15,4 %) | 🅷 |
| K5.8 | Chủ máy nhìn màn thật | 🅲 liếc | 🅲 |

## K6 — Tài khoản & model (dựng trên `huba accounts` đã có: thêm · sửa · khoá · đăng nhập · đồng bộ settings — `accounts_page.rs`)
Thứ tự: ĐỌC trước, GHI sau; ghi dùng lại đúng hàm của `accounts_page` (không chép luật). Bí mật không bao giờ ra JSON (luật 4).

| # | Việc | Xong khi | Ai |
|---|---|---|---|
| ✅ K6.1 | `GET /api/accounts` (làm mới 15 s, lỗi giữ bản cũ): tên · CLI · thư mục · lệnh mở · khoá · model · effort · chẩn đoán (đạt/tổng + mục hỏng) · hạn mức · TÊN biến env; `extra_args` chỉ đếm, `opencode_config` chỉ có/không | `tests/ui_accounts` 2/2 (RED trước; cấy rò `extra_env` ⟹ đỏ) · cấu hình THẬT: 10 tài khoản, 7 giá trị bí mật thật, 0 rò (`ui-test/kiem-accounts-that.py`) | 🅷 |
| ✅ K6.2 | Màn «Tài khoản & model» (`ui/accounts.js`): bảng STT/tìm, chẩn đoán đạt/tổng + mục hỏng, hạn mức tuần/5 giờ đọc kèm TUỔI («cũ» khi tuổi > thời gian còn tới lúc đặt lại; không có mốc ⟹ xét theo độ dài cửa sổ), phiên đang chạy, token 7 ngày | `ui-test/e2e-tai-khoan.mjs` Chromium+WebKit 32/32: số tài khoản/khoá/tên = đọc độc lập `huba.config.json` (10/8), phiên/acc = `/api/sessions` (7 phiên thật); lộ + sửa 3 lỗi: so «0=0» khi chưa đọc phiên (phép đo mù), 5 giờ không mốc không gắn «cũ», bảng tràn khung; cấy lỗi ⟹ đỏ cả hai chiều | 🅷 |
| ✅ K6.3 | Khoá / mở khoá từ giao diện: `POST /api/accounts/<tên>/lock` (Origin + cookie + JSON + tên hợp lệ, chặn TRƯỚC cửa ghi) gọi đúng `accounts::set_locked` (`via="ui"`), hỏi xác nhận, nói nguyên văn lời cửa ghi, thay bản đệm ngay. Kèm sửa: `huba ui` đọc lại cấu hình MỖI lượt (trước chụp lúc khởi động) | `tests/ui_server_lock` 4/4 (cấy bỏ kiểm tên ⟹ đỏ) · `tests/ui_accounts` đọc-lại (cấy bản chụp ⟹ đỏ) · `ui-test/e2e-khoa.mjs` 13/13 trên BẢN SAO cấu hình: huỷ ⟹ không đổi; khoá ⟹ đúng một trường; mở ⟹ như cũ; SHA-256 cấu hình thật trước = sau | 🅷 |
| ✅ K6.4 | Sửa model / effort trong hàng: `POST /api/accounts/<tên>/model` ⟹ `accounts::doi_model_effort` (ô trống = mặc định CLI; effort theo bộ mức của CLI; model không khoảng trắng) ⟹ `accounts::luu_hang` (tách từ trang `huba accounts`, trang ấy gọi lại): cấu hình trước, `settings.json` sau. Biểu mẫu giữ chữ qua nhịp làm mới và khi bị từ chối | `tests/accounts_model` 4/4 · `ui_server_lock` 6/6 (cấy ⟹ đỏ) · `accounts_page` 16/16 · `ui-test/e2e-model.mjs` 15/15 trên BẢN SAO cấu hình + `config_dir` tạm; SHA-256 cấu hình + 9 settings.json THẬT trước = sau; lộ + sửa: nháp bị mất khi máy chủ từ chối | 🅷 |
| ✅ K6.5 | Nút «Thêm tài khoản · đăng nhập…»: `POST /api/accounts-page/open` bật `huba accounts --no-open` làm con (`HUBA_CHA_PID`, mỗi lúc một trang), trả liên kết có vé; `accounts_page` canh cha (`parent_id`) ⟹ `huba ui` tắt thì tự thoát | `ui_server_lock` 8/8 · `accounts_page` 16/16 · `ui-test/e2e-trang.mjs` 4/4 (T4 giết huba ui ⟹ trang con đóng ≤ 3 s) · đối chứng ngược 30/11: cấy `cha_con_song` ⟹ luôn `true` ⟹ đúng T4 ĐỎ («cổng VẪN MỞ», 3 ca kia đạt), khôi phục ⟹ 4/4 (`.tmp/doi-chung-k65-t4-{cay,lanh}.log`) · gate trọn @7a53e07 GATE_EXIT=0 273/273 (`.tmp/gate-k65.log`). CÒN 🅲: đăng nhập thật một tài khoản qua trang ấy (cần mắt/tay) | 🅷 + 🅲 |

## K7 — Hoạt động · Dự án · Kết nối · Cài đặt (thiết kế §3; bóc 30/11 trên `ui/k5-token@7a53e07`)
Thứ tự như K6: ĐỌC trước, GHI sau; ghi dùng lại đúng hàm đã có (không chép luật); bí mật không ra JSON (luật 4); màn nào cũng có
rỗng / lỗi-giữ-bản-cũ / mốc «đọc lúc». Hoạt động đi trước vì chỉ đọc và dữ liệu đã có sẵn.

**Đo trước (30/11, đọc mã — chưa chạy gì):**
- Hoạt động: nguồn đã có = bảng `runs` (`db.rs:35`, đọc bằng `Db::last_runs` `db.rs:490`) · `tin_den` (`tin_den.rs:110`: loại · chữ · bước · mốc nhận) ·
  `cmd_log` (`db.rs:72`, chỉ TÊN route) · `logs/huba.log` dạng JSON từng dòng — bản cài đang **105 MB** ⟹ chỉ đọc ĐUÔI, không quét cả tệp.
  CHƯA có: actor/nguồn/đích thống nhất như thiết kế — chỉ vài sự kiện mang `via` (`pipeline::set_config_field` `pipeline.rs:20444` ghi cứng `"chat"`).
  Thăm dò bản cài 30/11 (chỉ đọc): 1 MiB cuối = 4.097 dòng ≈ 4,3 giờ, 0 dòng hỏng, 1.062 warn + 1 error — nhưng 868 dòng là HAI câu lặp
  (`claude_books_missing` 512 · `so_viec_redis_hong` 356) ⟹ API phải GOM theo tên sự kiện (số lần · lần đầu · lần cuối · dòng gần nhất), không
  trả nghìn hàng giống nhau. `runs` 18.675 dòng toàn `cycle`, 124 lượt hỏng ⟹ chỉ đưa lượt hỏng + tổng. `tin_den` 1.322 dòng / 7 ngày.
- Dự án: `pipeline::known_projects` (`pipeline.rs:188`) trên `config::project_bases` (`config.rs:1007`). `ProjectCfg` chỉ có `note`
  (`config.rs:251`) ⟹ «mặc định tài khoản/model theo dự án» CHƯA có chỗ lưu.
- Kết nối: hubd sống hay không = `data/hubd.lock` (`bin/hubad.rs:303`; hàm đọc khoá đang private) · Telegram: `telegram::health`
  (`telegram.rs:2036`, gọi `getMe`, không đẻ tin) · mốc NHẬN gần nhất = `tin_den.nhan_luc` · MCP: `HUBA_MCP_PROJECT_AGENT` (`accounts.rs:616`).
- Cài đặt: sửa một trường = `pipeline::set_config_field` (kiểu của giá trị HIỆN CÓ quyết định cách đọc chữ) · liệt kê trường + mặc định =
  `commands::huong_dan_set` (`commands.rs:642`). Cấu hình thật có 18 khoá cấp một. CHƯA có: số revision; bảng «trường nào áp dụng ngay / cần khởi động lại».

| # | Việc | Xong khi | Ai |
|---|---|---|---|
| ✅ K7.1 | `GET /api/activity` (`rust/src/ui_activity.rs`; chỉ đọc, làm mới 15 s, lỗi giữ bản cũ): đuôi `huba.log` ≤ 1 MiB (khung cắt giữa dòng hay không được ĐO bằng byte đứng trước; warn/error GOM theo tên sự kiện; dòng mang `via` giữ từng dòng; mỗi dòng qua `logging::redact`) + `tin_den` 200 tin gần nhất + `runs` hỏng (lượt chưa khép đếm riêng) + `cmd_log`. CSDL mở CHỈ ĐỌC, không tạo tệp. Mỗi nguồn tự khai `doc_duoc`/`ly_do` | `tests/ui_activity` 13/13 — RED trước (`.tmp/k71-red.log`: thiếu module) · đột biến `scripts/dot-bien-k71.sh`: 9 lỗi cấy ⟹ cả 9 ĐỎ đúng ca, mã gốc XANH (`DOT_BIEN_EXIT=0`) · THẬT: dòng/hỏng/warn/error của API = bộ đếm độc lập trên CÙNG khoảng byte của tệp 105 MB (4.078/0/1.113/1), 11 nhóm = 11 tên sự kiện, `tin_den` 1.323 · `runs` hỏng 124 = `sqlite3` | 🅷 |
| ✅ K7.2 | Màn «Hoạt động» (`ui/activity.js`): 4 thẻ tổng · bảng STT · thời gian · nguồn · mức (chữ + icon) · sự kiện · chi tiết · «bản ghi gốc» mở tại chỗ; lọc nguồn/mức, tìm trên TOÀN tập, phân trang 20; nguồn không đọc được ⟹ «chưa đo» + lý do, không hiện 0 | `ui-test/e2e-hoat-dong.mjs` Chromium+WebKit **46/46** trên `huba ui` + nhật ký + CSDL THẬT (màn so với đúng bản API mà màn đã nhận). Lần đầu 42/42 mà ẢNH lộ 3 lỗi: cột Chi tiết bị cắt ở mép phải (bảng rộng 1.665 px trong khung 1.118), nút «Xuất chẩn đoán» bẻ 4 dòng và «‹ Trước» 2 dòng ở 390 px ⟹ thêm ca H11 · H10b (ĐỎ 4) rồi sửa CSS ⟹ xanh. Đối chứng: cấy 3 lỗi giao diện (bỏ lọc mức · «chưa đo»→0 · bỏ escape) ⟹ 8 ca đỏ. Ảnh `.tmp/ui-shots/*-k7-hoat-dong*.png` đã xem | 🅷 |
| ✅ K7.3 | Nút «Xuất chẩn đoán (JSON)»: tệp từ tập ĐANG lọc + bộ lọc + tóm tắt từng nguồn (khung đọc tới đâu, nguồn nào chưa đo), tạo ở trình duyệt | ca H8: tệp tải về có đúng số hàng đang lọc (10/10, mọi hàng đúng mức đã lọc) · H8b: không chứa giá trị `HUB_TELEGRAM_BOT_TOKEN` thật của `huba.env` (dò theo giá trị, chỉ in TÊN). ⚠ Khung thật 30/11 không có dòng `via` nào (0/0) ⟹ nhánh «Thay đổi» mới chỉ được đo bằng test Rust, chưa bằng dữ liệu thật | 🅷 |
| ✅ K7.4 | `GET /api/projects` (`rust/src/ui_projects.rs`; chỉ đọc, làm mới 30 s): tên từ ĐÚNG `pipeline::known_projects` (tập `/new -s` nhận), đường từ `config::project_dir`, đường THẬT đã giải symlink, ngăn, có `CLAUDE.md`/`.git`; từng ngăn (`project_roots`) khai đọc được hay không | `tests/ui_projects` 5/5 — RED trước (thiếu module) · `scripts/dot-bien-k74.sh` 5 lỗi cấy ⟹ 5 ĐỎ đúng ca, gốc XANH · THẬT: 39 dự án trên màn = bộ quét độc lập bằng Node trên cây thư mục thật (22 có CLAUDE.md) | 🅷 |
| ✅ K7.5 | Màn «Dự án» (`ui/projects.js`): bảng STT/tìm/phân trang · ngăn · luật · phiên đang chạy · token 7 ngày; «n phiên ›» ⟹ màn Phiên lọc đúng dự án (`#sessions/<đường dự án>`, CÙNG một hàm ghép `khopFolder`). 🔴 Lần chạy thật đầu lộ giả định SAI của tôi: ghép phiên ↔ dự án theo `cwd` ⟹ «0 phiên» ở MỌI dự án, vì cả 7 phiên thật đều có cwd = gốc workspace (huba mở phiên từ thư mục cha) — và bộ đếm «độc lập» của bài kiểm mang CÙNG giả định nên hai bên khớp nhau ở số 0. Sửa: ghép theo `folder` của phiên (`sessions::folder_from_tail`); thêm ca D4b chống «cả hai cùng 0» | `ui-test/e2e-du-an.mjs` Chromium+WebKit **36/36**: dwork 4 · huba 1 · remote 1 · zkey 1 phiên = ghép độc lập theo bậc đầu của `folder`; bấm «4 phiên ›» ⟹ đúng 4 phiên ấy; ca giả G1 dựng đúng hình dạng thật (mọi cwd = gốc). Đối chứng: cấy 4 lỗi giao diện (ghép theo cwd · tiền tố không ranh giới · «chưa đọc»→0 · bỏ «chưa đọc được») ⟹ 10 ca đỏ. Ảnh đã xem. CÒN: dự án lồng (`AI/tcc/amm`) không nằm trong danh sách một bậc ⟹ phiên của nó vào nhóm «chưa gắn»; `hub` là symlink của `huba` nên hiện thành hai hàng | 🅷 |
| K7.6 | ⛔ Mặc định tài khoản/model theo dự án + chọn thư mục native: phải thêm trường vào `ProjectCfg` và đổi cách `/new` chọn tài khoản | chờ chủ máy chốt: có cần không; `/new -s <dự án>` không kèm `-a` thì theo mặc định dự án hay theo bảng xếp hạng hạn mức như hiện nay | 🅲 |
| ✅ K7.7 | `GET /api/connections` (`rust/src/ui_connections.rs`; chỉ đọc, làm mới 15 s, KHÔNG tự gọi mạng): **hubd** = khoá pid `data/hubd.lock` + `ps -p <pid> -o comm=` — ba trạng thái TÁCH: đang chạy · không chạy · chưa đo; pid sống mà tên không phải hubd ⟹ «không chạy — pid đã được dùng lại» · **Telegram**: bật/tắt, TÊN biến env + có/thiếu (không bao giờ giá trị), chiều nhận (`tin_den`: mốc gần nhất · tổng · chưa chạy xong), chiều gửi (mốc `cursors` khoá `telegram:sent`) · **MCP project-agent**: `HUBA_MCP_PROJECT_AGENT` theo thứ hubd ĐANG CHẠY thấy — `/proc/<pid>/environ` thắng, rồi `huba.env`/`.env` (kèm `nguon`) | `tests/ui_connections` **16/16** — RED trước (thiếu module) · `scripts/dot-bien-k77.sh`: **14 lỗi cấy ⟹ 14 ĐỎ đúng ca**, gốc XANH (`.tmp/dot-bien-k77.log`). 🔴 Hai lỗ lộ khi làm: ① hubd nạp `huba.env` bằng `set_var` SAU exec ⟹ biến khai ở đó KHÔNG có trong `environ`; chỉ đọc `environ` thì nói «chưa khai» trong khi hubd đang dùng ⟹ đọc cả tệp (ca RED riêng). ② thư mục nhà trắng: `main.rs:251` `Db::open` chạy cho MỌI lệnh ⟹ `huba ui` tự tạo CSDL có runs/cursors/spend, còn `tin_den` chỉ hubd tạo ⟹ trạng thái thật của «hubd chưa từng chạy» là «có CSDL, thiếu bảng» và màn từng in câu của SQLite (`no such table: tin_den`) ⟹ nay nói bằng lời, không ghi cảnh báo mỗi 15 s (ca RED riêng). Nhánh «chưa có tệp CSDL» của `mo_chi_doc` vì thế KHÔNG tới được từ binary thật, chỉ từ test | 🅷 |
| ◐ K7.8 | Nút «Kiểm kết nối Telegram»: `POST /api/connections/telegram/check` ⟹ `telegram::health` (`getMe`, không đẻ tin) — chỉ khi chủ máy bấm; cấu hình đọc lại lúc bấm; Telegram từ chối = KẾT QUẢ (200, `ok:false`), thiếu cửa = 503 | test máy chủ (trong 16/16): thiếu cookie 401 · thiếu/lạ Origin 403 · GET 404 ⟹ bộ đếm cuộc gọi = 0; bấm đúng ⟹ đúng MỘT lần; đột biến «gọi hai lần» · «GET cũng gọi» · «từ chối thành 502» đều đỏ. Giao diện: ca giả G4 (từ chối ⟹ ✕ + nguyên văn) · G5 (503). **CHƯA nghiệm thu thật**: ca N6 (bấm thật, `getMe` ra mạng, so tên bot với `huba doctor`) bỏ qua CÓ KHAI BÁO — phiên tự động không tự gọi mạng bằng khoá của chủ máy ⟹ chờ bạn bấm nút (hoặc cho chạy `E2E_CO_MANG=1`) | 🅷 + 🅲 bấm |
| ✅ K7.9 | Màn «Kết nối» (`ui/connections.js`): ba thẻ Dịch vụ nền (hubd) · Telegram (kênh · token · chat · chiều nhận · chiều gửi · nút kiểm) · MCP project-agent; mỗi trạng thái có CHỮ + icon; «chưa đo được» luôn kèm lý do, không gộp vào «không chạy» hay «chưa nhận tin nào»; chân trang nói huba chỉ có MỘT kênh điều khiển từ xa (kênh khác chưa hỗ trợ) | `ui-test/e2e-ket-noi.mjs` Chromium+WebKit + bản sao **38/38** (N6 bỏ qua có khai báo): N1–N5 chữ trên màn = đo độc lập (khoá + `/proc/<pid>/comm` · `huba.env` · `sqlite3` 1.326 tin/0 chờ · `environ`); **S1–S8 tắt-bật THẬT** — `huba ui` thật trên BẢN SAO thư mục nhà, bài kiểm đổi `data/hubd.lock` (pid node → pid hubd thật → pid đã chết → rác → xoá) và màn tự đổi chữ theo trong ≤ 45 s, không `page.route`. Đối chứng `scripts/dot-bien-ui-k79.sh`: cấy 5 lỗi giao diện ⟹ **12/12 ca đỏ**. 🔴 Lần đối chứng đầu lộ ca G1b MÙ (dò cỡ chữ theo tên class nên cấy lại 9 px vẫn xanh) ⟹ đổi sang dò theo THẺ. ẢNH lộ + sửa: câu cảnh báo «hubd không chạy…» in cỡ chú thích biểu đồ 9 px xám ⟹ 12 px; dòng phụ mở đầu bằng dấu «·». Ảnh `.tmp/ui-shots/*-k7-ket-noi*.png` đã xem (thật 1440 + 390 · không chạy · thiếu token · Telegram từ chối · bản sao). CÒN: có/thiếu token là theo môi trường của `huba ui` (cùng `huba.env`), không phải của hubd — hubd nạp tệp lúc khởi động nên sửa `huba.env` sau đó thì hai bên lệch tới khi khởi động lại; chỉ nút kiểm mới nói «nối được» | 🅷 |
| K7.10 | ⛔ Wizard Telegram trong `huba ui` (nhập token · xác minh chat · áp dụng không khởi động lại, không poll đôi): ghi `huba.env` và đổi kênh ĐANG chạy | chờ chủ máy chốt: dựng wizard mới, hay chỉ dẫn sang trang đã có (`huba accounts` / `huba setup`) bằng một nút như K6.5 | 🅲 |
| ✅ K7.11 | `GET /api/settings` (`rust/src/ui_settings.rs`; chỉ đọc, làm mới 15 s, lỗi giữ bản cũ): từng trường LÁ của tệp cấu hình (trừ `claude_accounts` — K6) + trường mã có mà tệp chưa có (`trong_tep:false`), kiểu, mặc định trong mã (`Config::default()`), «khác mặc định», sửa được hay không + lý do, phiên bản huba, `revision` = SHA-256 của BYTE tệp. Tệp chỉ giữ TÊN biến env | `tests/ui_settings` **16/16** — RED trước (thiếu module) · `scripts/dot-bien-k711.sh`: **15 lỗi cấy ⟹ 15 ĐỎ đúng ca**, gốc XANH (`.tmp/dot-bien-k711.log`). Giá trị so với bộ đi bộ độc lập trên tệp `config::save` ghi; revision so với vector `sha256sum`; tệp hỏng/mất ⟹ lỗi nói được, không phải danh sách rỗng | 🅷 |
| ✅ K7.12 | Sửa MỘT trường: `POST /api/settings {key, value, revision}` ⟹ `ui_settings::sua` ⟹ `pipeline::set_config_field(…, via)` (hết ghi cứng `"chat"`); revision lệch ⟹ 409 `lech_revision` KHÔNG ghi; khoá cấm / sai kiểu ⟹ 409 `tu_choi` kèm lời nguyên văn; thành công ⟹ thay bản đệm NGAY; so + ghi trong MỘT khoá | trong 15/15: mọi ca từ chối so BYTE tệp trước = sau · revision cũ ⟹ từ chối + trả revision hiện tại · hàng rào HTTP (cookie · Origin · JSON · đủ ba trường) ⟹ cửa ghi 0 lần gọi · `command_help_flag` (bài `/set` cũ) 8/8. 🔴 Lỗi im lặng CÓ SẴN của `/set` lộ khi đọc mã: `config::save_edited` (`config.rs:725`) chép đè `db` · `log_file` · `notify.file` bằng giá trị đang chạy ⟹ `/set db …` trả «⚙ đã đặt» mà tệp không đổi ⟹ nay `set_config_field` TỪ CHỐI ba khoá ấy cho cả Telegram lẫn giao diện (ca RED riêng) | 🅷 |
| ✅ K7.13 | Bảng «áp dụng khi nào» trong mã (`ui_settings::ap_dung`): ngay · phiên mới · cần khởi động lại hubd · chưa đo — mỗi dòng kèm chỗ đọc `file:line`; giao diện đọc bảng ấy | Căn cứ: hubd nạp lại tệp khi mtime đổi ở đầu mỗi vòng (`bin/hubad.rs:410–422`); token/chat Telegram gán MỘT lần lúc `Inbox::start` (`telegram.rs:1634`, `set_cfg` không đổi chúng) ⟹ «khởi động lại»; `new_in_terminal`/`claude_cli`/`opencode_cli` đọc lúc mở phiên ⟹ «phiên mới». Test: khoá lẻ khớp NGUYÊN (không theo tiền tố), dòng đã phân loại phải có `.rs:`. ⚠ Suy từ CHỖ ĐỌC trong mã (tác tử tra cứu gom, tôi đối chiếu lại các dòng then chốt) — CHƯA đo bằng chạy thật từng trường; `sudo_password_env.*` · `projects.*` · `claude_transcript_root` = «chưa đo». Căn cứ `file:line` là nhãn viết tay ⟹ ca `bang_ap_dung_tro_dung_dong_ma_dang_doc_truong_ay` mở đúng tệp:dòng cho cả 21 dòng, dòng ấy phải nhắc tên trường (đột biến «trỏ lệch dòng» đỏ) — mã dịch chuyển thì bảng ĐỎ chứ không lặng lẽ sai | 🅷 |
| ✅ K7.14 | Màn «Cài đặt» (`ui/settings.js`): bảng STT · trường + kiểu · giá trị · mặc định · áp dụng · nút Sửa; tìm trên TOÀN tập, phân trang 20; sửa tại chỗ HAI bước («Lưu…» hỏi «từ A thành B» → «Xác nhận lưu»); gửi vân tay tệp LÚC BẮT ĐẦU sửa; xung đột ⟹ nạp lại + giữ chữ đang gõ; bị từ chối ⟹ lời máy chủ nguyên văn + giữ chữ; đang sửa thì màn không tự vẽ lại; màn hẹp: mỗi trường một khối dọc | `ui-test/e2e-cai-dat.mjs` Chromium+WebKit **35/35** trên `huba ui` thật + BẢN SAO cấu hình (ngoại lệ có khai báo; Z1: SHA-256 cấu hình THẬT trước = sau): cả 26 trường của tệp = chữ trên màn · sửa số/bật-tắt ⟹ tệp đổi ĐÚNG một trường · huỷ/sai kiểu ⟹ tệp không đổi một byte · C8 xung đột THẬT (bài kiểm ghi tệp từ ngoài giữa lúc đang sửa, chờ qua một lượt tự làm mới ngầm) ⟹ từ chối, giữ chữ; lưu lại ⟹ tệp mang cả hai thay đổi. Đối chứng `scripts/dot-bien-ui-k714.sh`: cấy 5 lỗi ⟹ **10/10 ca đỏ**, Z1 vẫn xanh. ẢNH lộ + sửa (ca đo thêm, ĐỎ trước): ở 390 px ô sửa nằm ngoài mép (bảng cuộn ngang trong khung — Chromium tự cuộn theo con trỏ nên hộp ô nhập vẫn «trong màn») ⟹ bố cục khối dọc; ở 1440 px câu lý do của `db`/`log_file` đẩy bảng rộng hơn khung 41–79 px ⟹ cho xuống dòng. Ảnh `.tmp/ui-shots/*-k7-cai-dat*.png` đã xem. CÒN: danh sách có mục chứa dấu phẩy không ghi được (cửa `/set` ngăn bằng dấu phẩy) — từ chối bằng lời; chưa có nhật ký «ai đổi gì» ngoài dòng log `config_field_set` (có `via`) | 🅷 |

## K8+ — chưa bóc nhỏ (bóc khi tới)
Đóng gói `.deb` + Windows + Mac (cần SDK, xem `huba/.tmp` ghi chú zigbuild) · E2E bằng UI thật trên WebView thật (Playwright không lái
được WebKitGTK ⟹ phải dùng WebDriver hoặc người nhìn — chưa đo).

## Điều chưa biết (không đoán)
- Mức «gốc» chủ máy cần (§2) — chặn K3.5 và mọi thứ sau.
- Thời gian dựng Tauri lần đầu, và cargo có tải được crate qua IPv6 hỏng không (K0.3 sẽ đo).
- Cách nghiệm thu giao diện Tauri tự động trên Linux (WebKitGTK không có Playwright) — tạm dùng ảnh chụp màn hình + người xem.
