//! K7.7 — `GET /api/connections` (dữ liệu của màn «Kết nối»): CHỈ ĐỌC, không tự gọi mạng.
//!
//! Chỗ dễ nói dối nhất của màn này là chữ «đang chạy». Ba trạng thái phải TÁCH: đang chạy · không chạy · chưa đo được —
//! và «pid còn sống» chưa đủ: pid được dùng lại, nên phải là pid sống MANG TÊN hubd.

use std::collections::BTreeMap;

use huba::localserver::Req;
use huba::ui_connections::{bien_trong_environ, hubd_tu_khoa, khoi_mcp, khoi_telegram, Khoa, Song};
use huba::uiserver::{handle, UiState, COOKIE};
use serde_json::{json, Value};

mod common;

fn khoa(s: &str) -> Khoa {
    Khoa::NoiDung(s.to_string())
}

// ── hubd ───────────────────────────────────────────────────────────────────

#[test]
fn pid_song_mang_ten_hubd_la_dang_chay() {
    for ten in [
        "hubd",
        "hubad",
        "/home/u/huba/hubd",
        "huba-hubd",
        "hubd.exe",
    ] {
        let v = hubd_tu_khoa(khoa("1849\n"), &|_| Song::Song(ten.to_string()));
        assert_eq!(v["trang_thai"], "dang_chay", "tên «{ten}»: {v}");
        assert_eq!(v["pid"], 1849);
    }
}

#[test]
fn khoa_tro_pid_da_chet_la_khong_chay() {
    let v = hubd_tu_khoa(khoa("4321"), &|_| Song::Chet);
    assert_eq!(v["trang_thai"], "khong_chay", "{v}");
    assert!(
        v["ly_do"].as_str().unwrap_or("").contains("4321"),
        "lý do nêu pid: {v}"
    );
}

#[test]
fn pid_con_song_nhung_la_chuong_trinh_khac_thi_hubd_khong_chay() {
    // Máy khởi động lại: tệp khoá còn pid cũ, hệ điều hành đã cấp pid ấy cho một tiến trình khác.
    for ten in ["bash", "systemd", "hub", "hubdx", "nothubd"] {
        let v = hubd_tu_khoa(khoa("77"), &|_| Song::Song(ten.to_string()));
        assert_eq!(
            v["trang_thai"], "khong_chay",
            "tên «{ten}» không phải hubd: {v}"
        );
        assert!(
            v["ly_do"].as_str().unwrap_or("").contains("dùng lại"),
            "{v}"
        );
    }
}

#[test]
fn khong_co_khoa_la_khong_chay_con_khong_doc_duoc_la_chua_do() {
    let goi = std::cell::Cell::new(0);
    let dem = |_: u32| {
        goi.set(goi.get() + 1);
        Song::Chet
    };
    let v = hubd_tu_khoa(Khoa::KhongCo, &dem);
    assert_eq!(v["trang_thai"], "khong_chay", "{v}");
    let v = hubd_tu_khoa(Khoa::KhongDocDuoc("Permission denied".into()), &dem);
    assert_eq!(v["trang_thai"], "chua_do", "{v}");
    assert!(v["ly_do"]
        .as_str()
        .unwrap_or("")
        .contains("Permission denied"));
    let v = hubd_tu_khoa(khoa("không phải số"), &dem);
    assert_eq!(v["trang_thai"], "chua_do", "{v}");
    assert_eq!(
        goi.get(),
        0,
        "không có pid thì không hỏi hệ điều hành về pid nào"
    );
}

#[test]
fn do_pid_hong_la_chua_do_khong_doan_song_hay_chet() {
    let v = hubd_tu_khoa(khoa("55"), &|_| Song::KhongDo("lệnh dò hết giờ".into()));
    assert_eq!(v["trang_thai"], "chua_do", "{v}");
    assert_eq!(v["pid"], 55);
    assert!(v["ly_do"].as_str().unwrap_or("").contains("hết giờ"));
}

#[cfg(unix)]
#[test]
fn hoi_he_dieu_hanh_that_ve_pid_song_va_pid_chet() {
    // Nhập TẠI CHỖ: ca này chỉ có trên unix, nhập ở đầu tệp thì bản dựng Windows báo «unused import» (gate 30/11 WIN_EXIT=101).
    use huba::ui_connections::do_pid_that;
    match do_pid_that(std::process::id()) {
        Song::Song(ten) => assert!(!ten.is_empty(), "tiến trình test đang sống phải có tên"),
        khac => panic!("pid của chính tiến trình này phải SỐNG, được {khac:?}"),
    }
    // Một tiến trình đã chạy xong và đã được thu ⟹ pid ấy không còn.
    let mut con = std::process::Command::new("true")
        .spawn()
        .expect("chạy `true`");
    let pid = con.id();
    con.wait().expect("đợi con");
    assert_eq!(do_pid_that(pid), Song::Chet, "pid {pid} đã thoát");
}

// ── Telegram ───────────────────────────────────────────────────────────────

const BI_MAT: &str = "8123456789:AAH-BI-MAT-KET-NOI-KHONG-LO_q7";

#[test]
fn telegram_noi_ten_bien_va_co_thieu_khong_bao_gio_gia_tri() {
    let d = tempfile::tempdir().unwrap();
    let mut cfg = common::cfg_for_tests();
    cfg.db = d.path().join("huba.sqlite");
    cfg.confirm.enabled = true;
    cfg.confirm.bot_token_env = "HUBA_TEST_K77_TOKEN_CO".into();
    cfg.confirm.chat_id_env = "HUBA_TEST_K77_CHAT_THIEU".into();
    std::env::set_var("HUBA_TEST_K77_TOKEN_CO", BI_MAT);
    std::env::remove_var("HUBA_TEST_K77_CHAT_THIEU");

    let v = khoi_telegram(&cfg);
    let s = v.to_string();
    // CÓ thứ mong đợi TRƯỚC, rồi mới khẳng định VẮNG.
    assert_eq!(v["bat"], true);
    assert_eq!(
        v["token"],
        json!({ "bien": "HUBA_TEST_K77_TOKEN_CO", "co": true })
    );
    assert_eq!(
        v["chat"],
        json!({ "bien": "HUBA_TEST_K77_CHAT_THIEU", "co": false }),
        "thiếu ⟹ nói TÊN biến"
    );
    assert!(!s.contains(BI_MAT), "giá trị token lọt ra JSON: {s}");
    assert!(!s.contains("AAH-BI-MAT"), "{s}");
    // Chưa có CSDL ⟹ hai chiều «không đọc được», không phải «chưa từng nhận».
    assert_eq!(v["nhan"]["doc_duoc"], false, "{v}");
    assert_eq!(v["gui"]["doc_duoc"], false);
}

#[test]
fn telegram_doc_moc_nhan_gui_tu_co_so_du_lieu() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huba.sqlite");
    {
        let db = huba::db::Db::open(&p).expect("mở db");
        db.set_cursor(huba::telegram::SENT_KEY, "[]")
            .expect("ghi cursor");
        let c = huba::tin_den::mo(&p).expect("mở sổ");
        for (id, chu) in [(1, "/session"), (2, "/shot"), (3, "làm tiếp")] {
            let u = json!({ "update_id": id, "message": { "message_id": id * 10, "date": 1_796_000_000 + id, "chat": { "id": 1 }, "text": chu } });
            assert!(huba::tin_den::ghi_nhan(&c, &u).unwrap());
        }
        huba::tin_den::danh_dau(&c, &[1, 2], huba::tin_den::Buoc::Xong).unwrap();
    }
    let mut cfg = common::cfg_for_tests();
    cfg.db = p;
    let v = khoi_telegram(&cfg);
    assert_eq!(v["nhan"]["doc_duoc"], true, "{v}");
    assert_eq!(v["nhan"]["tong"], 3);
    assert_eq!(v["nhan"]["chua_khep"], 1, "tin 3 còn ở bước `nhan`");
    assert!(
        v["nhan"]["gan_nhat"]
            .as_str()
            .unwrap_or("")
            .starts_with("20"),
        "mốc nhận gần nhất: {v}"
    );
    assert_eq!(v["gui"]["doc_duoc"], true);
    assert!(
        v["gui"]["gan_nhat"]
            .as_str()
            .unwrap_or("")
            .starts_with("20"),
        "mốc ghi sổ gửi: {v}"
    );
}

#[test]
fn chua_tung_gui_la_moc_rong_khong_phai_loi() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huba.sqlite");
    {
        huba::db::Db::open(&p).expect("mở db");
        huba::tin_den::mo(&p).expect("mở sổ");
    }
    let mut cfg = common::cfg_for_tests();
    cfg.db = p;
    let v = khoi_telegram(&cfg);
    assert_eq!(v["gui"]["doc_duoc"], true, "{v}");
    assert!(
        v["gui"]["gan_nhat"].is_null(),
        "chưa gửi lần nào ⟹ mốc rỗng"
    );
    assert_eq!(v["nhan"]["tong"], 0);
    assert!(v["nhan"]["gan_nhat"].is_null());
}

#[test]
fn csdl_co_ma_chua_co_so_tin_den_noi_ro_hubd_chua_tung_chay() {
    // ĐO THẬT 30/11 trên thư mục nhà trắng: MỌI lệnh `huba …` (kể cả `huba ui`) gọi `Db::open` ở `main.rs` ⟹ tệp CSDL có ngay
    // với runs/cursors/spend, còn bảng `tin_den` chỉ hubd mới tạo. Nên trạng thái «hubd chưa từng chạy» trên máy thật là
    // «có CSDL, thiếu bảng» — và màn từng nói nó bằng câu của SQLite («no such table: tin_den»).
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huba.sqlite");
    {
        huba::db::Db::open(&p).expect("mở db");
    }
    let mut cfg = common::cfg_for_tests();
    cfg.db = p;
    let v = khoi_telegram(&cfg);
    assert_eq!(
        v["nhan"]["doc_duoc"], false,
        "không có sổ ⟹ KHÔNG phải «chưa nhận tin nào»: {v}"
    );
    let ly_do = v["nhan"]["ly_do"].as_str().unwrap_or("");
    assert!(
        ly_do.contains("hubd chưa từng chạy"),
        "nói điều người xem hiểu được: {ly_do}"
    );
    assert!(
        !ly_do.contains("no such table"),
        "không đưa câu lỗi của SQLite lên màn: {ly_do}"
    );
    assert!(
        v["nhan"].get("tong").is_none(),
        "không có con số nào khi chưa đo được"
    );
    // Chiều gửi đọc bảng `cursors` — bảng ấy CÓ ⟹ vẫn đo được, mốc rỗng.
    assert_eq!(v["gui"]["doc_duoc"], true, "{v}");
    assert!(v["gui"]["gan_nhat"].is_null());
}

// ── MCP ────────────────────────────────────────────────────────────────────

#[test]
fn bien_trong_environ_doc_dung_muc_ngan_bang_nul() {
    // Biến CÙNG TIỀN TỐ đứng TRƯỚC: khớp theo tiền tố sẽ lấy nhầm nó.
    let e = b"PATH=/usr/bin\0HUBA_MCP_PROJECT_AGENT_KHAC=sai\0HUBA_MCP_PROJECT_AGENT=/x/kem/bin/project-agent\0";
    assert_eq!(
        bien_trong_environ(e, "HUBA_MCP_PROJECT_AGENT").as_deref(),
        Some("/x/kem/bin/project-agent")
    );
    assert_eq!(bien_trong_environ(e, "KHONG_CO"), None);
    assert_eq!(bien_trong_environ(b"", "X"), None);
}

#[test]
fn mcp_theo_moi_truong_cua_hubd_dang_chay() {
    let d = tempfile::tempdir().unwrap();
    let proc_gia = d.path().join("proc");
    let bin = d.path().join("project-agent");
    std::fs::write(&bin, "x").unwrap();
    let ghi = |pid: u32, noi_dung: Vec<u8>| {
        std::fs::create_dir_all(proc_gia.join(pid.to_string())).unwrap();
        std::fs::write(proc_gia.join(pid.to_string()).join("environ"), noi_dung).unwrap();
    };
    ghi(
        10,
        format!("A=1\0HUBA_MCP_PROJECT_AGENT={}\0", bin.display()).into_bytes(),
    );
    ghi(11, b"A=1\0HUBA_MCP_PROJECT_AGENT=/khong/co/tep\0".to_vec());
    ghi(12, b"A=1\0".to_vec());

    let nha = d.path().join("nha-trong");
    std::fs::create_dir_all(&nha).unwrap();

    let v = khoi_mcp(Some(10), &proc_gia, &nha);
    assert_eq!(v["trang_thai"], "co", "{v}");
    assert_eq!(v["duong"], bin.display().to_string());
    assert_eq!(v["nguon"], "moi_truong");
    assert_eq!(
        khoi_mcp(Some(11), &proc_gia, &nha)["trang_thai"],
        "thieu_tep"
    );
    assert_eq!(
        khoi_mcp(Some(12), &proc_gia, &nha)["trang_thai"],
        "chua_khai"
    );
    // hubd không chạy, hoặc hệ không có /proc ⟹ CHƯA ĐO — không phải «chưa khai».
    assert_eq!(khoi_mcp(None, &proc_gia, &nha)["trang_thai"], "chua_do");
    let v = khoi_mcp(Some(99), &proc_gia, &nha);
    assert_eq!(v["trang_thai"], "chua_do", "{v}");
    assert!(v["ly_do"].as_str().unwrap_or("").contains("environ"));
}

#[test]
fn mcp_khai_trong_huba_env_khong_bi_doc_la_chua_khai() {
    // hubd nạp `huba.env` bằng set_var SAU khi khởi động ⟹ biến ấy KHÔNG có trong `/proc/<pid>/environ` (chỉ là khối môi
    // trường lúc exec). Chỉ đọc environ thì một máy khai biến trong huba.env sẽ bị nói «chưa khai» trong khi hubd đang dùng.
    let d = tempfile::tempdir().unwrap();
    let proc_gia = d.path().join("proc");
    let bin = d.path().join("project-agent");
    std::fs::write(&bin, "x").unwrap();
    let ghi = |pid: u32, noi_dung: Vec<u8>| {
        std::fs::create_dir_all(proc_gia.join(pid.to_string())).unwrap();
        std::fs::write(proc_gia.join(pid.to_string()).join("environ"), noi_dung).unwrap();
    };
    ghi(12, b"A=1\0".to_vec());
    ghi(13, b"A=1\0HUBA_MCP_PROJECT_AGENT=/khong/co/tep\0".to_vec());
    let nha = d.path().join("nha");
    std::fs::create_dir_all(&nha).unwrap();
    std::fs::write(
        nha.join("huba.env"),
        format!(
            "# chú thích\nKHAC=1\nHUBA_MCP_PROJECT_AGENT=\"{}\"\n",
            bin.display()
        ),
    )
    .unwrap();

    let v = khoi_mcp(Some(12), &proc_gia, &nha);
    assert_eq!(v["trang_thai"], "co", "{v}");
    assert_eq!(
        v["duong"],
        bin.display().to_string(),
        "bỏ dấu nháy như `load_env_file`"
    );
    assert_eq!(v["nguon"], "tep_env");
    // Môi trường thật THẮNG tệp — đúng thứ tự `config::load_env_file`.
    let v = khoi_mcp(Some(13), &proc_gia, &nha);
    assert_eq!(v["trang_thai"], "thieu_tep", "{v}");
    assert_eq!(v["nguon"], "moi_truong");
    // Dòng rỗng giá trị trong tệp không phải «đã khai».
    std::fs::write(nha.join("huba.env"), "HUBA_MCP_PROJECT_AGENT=\n").unwrap();
    assert_eq!(
        khoi_mcp(Some(12), &proc_gia, &nha)["trang_thai"],
        "chua_khai"
    );
}

// ── cửa HTTP ───────────────────────────────────────────────────────────────

const PORT: u16 = 45878;

fn get(s: &UiState, target: &str, co_cookie: bool) -> (u16, Value) {
    let mut h = BTreeMap::new();
    h.insert("host".to_string(), format!("127.0.0.1:{PORT}"));
    if co_cookie {
        h.insert("cookie".to_string(), format!("{COOKIE}={}", s.session()));
    }
    let r = handle(
        s,
        &Req {
            method: "GET".into(),
            target: target.into(),
            headers: h,
            body: Vec::new(),
        },
    );
    let txt = String::from_utf8_lossy(&r.body).to_string();
    (r.status, serde_json::from_str(&txt).unwrap_or(Value::Null))
}

#[test]
fn api_connections_can_cookie_va_loi_thi_giu_ban_cu() {
    let d = tempfile::tempdir().unwrap();
    let ui = d.path().join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(ui.join("index.html"), "x").unwrap();
    let s = UiState::new(PORT, ui);

    assert_eq!(get(&s, "/api/connections", false).0, 401);
    let (st, v) = get(&s, "/api/connections", true);
    assert_eq!(st, 200);
    assert_eq!(v["loading"], true);
    assert!(v["data"].is_null());

    s.put_connections(
        Ok(json!({ "hubd": { "trang_thai": "dang_chay", "pid": 1849 } })),
        10,
    );
    let (_, v) = get(&s, "/api/connections", true);
    assert_eq!(v["data"]["hubd"]["pid"], 1849);

    s.put_connections(Err("đọc hỏng thử".into()), 20);
    let (_, v) = get(&s, "/api/connections", true);
    assert_eq!(v["error"], "đọc hỏng thử");
    assert_eq!(
        v["data"]["hubd"]["trang_thai"], "dang_chay",
        "lỗi GIỮ bản cũ"
    );
    assert_eq!(v["ok_at_ms"], 10);
}

// ── K7.8 `POST /api/connections/telegram/check` — gọi `getMe` CHỈ khi chủ máy bấm ──

const ORIGIN: &str = "http://127.0.0.1:45878";

fn post(s: &UiState, target: &str, origin: Option<&str>, co_cookie: bool) -> (u16, Value) {
    let mut h = BTreeMap::new();
    h.insert("host".to_string(), format!("127.0.0.1:{PORT}"));
    if let Some(o) = origin {
        h.insert("origin".to_string(), o.to_string());
    }
    h.insert("content-type".to_string(), "application/json".to_string());
    if co_cookie {
        h.insert("cookie".to_string(), format!("{COOKIE}={}", s.session()));
    }
    let r = handle(
        s,
        &Req {
            method: "POST".into(),
            target: target.into(),
            headers: h,
            body: b"{}".to_vec(),
        },
    );
    let txt = String::from_utf8_lossy(&r.body).to_string();
    (r.status, serde_json::from_str(&txt).unwrap_or(Value::Null))
}

fn state_trong() -> (UiState, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let ui = d.path().join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(ui.join("index.html"), "x").unwrap();
    (UiState::new(PORT, ui), d)
}

#[test]
fn kiem_telegram_chi_goi_khi_qua_du_hang_rao_va_dung_mot_lan() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    const DUONG: &str = "/api/connections/telegram/check";
    let (s, _d) = state_trong();
    // Chưa gắn cửa ⟹ 503, không phải «nối được» cũng không phải «hỏng».
    let (st, v) = post(&s, DUONG, Some(ORIGIN), true);
    assert_eq!(st, 503, "{v}");
    assert!(v["data"].is_null());

    let dem = std::sync::Arc::new(AtomicUsize::new(0));
    let dem2 = std::sync::Arc::clone(&dem);
    s.set_telegram_check_provider(Box::new(move || {
        dem2.fetch_add(1, Ordering::SeqCst);
        huba::adapters::Health {
            ok: true,
            detail: "@bot_thu · buồng 1 · khoá từ A + B".into(),
        }
    }));
    assert_eq!(post(&s, DUONG, Some(ORIGIN), false).0, 401, "thiếu cookie");
    assert_eq!(post(&s, DUONG, None, true).0, 403, "thiếu Origin");
    assert_eq!(
        post(&s, DUONG, Some("http://evil.test"), true).0,
        403,
        "Origin lạ"
    );
    // GET không phải thao tác này — một thẻ <img src=…> ở trang khác không được gọi ra mạng thay chủ máy.
    assert_eq!(get(&s, DUONG, true).0, 404);
    assert_eq!(
        dem.load(Ordering::SeqCst),
        0,
        "bị chặn ở hàng rào ⟹ KHÔNG gọi Telegram lần nào"
    );

    let (st, v) = post(&s, DUONG, Some(ORIGIN), true);
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["data"]["ok"], true);
    assert_eq!(v["data"]["detail"], "@bot_thu · buồng 1 · khoá từ A + B");
    assert_eq!(
        dem.load(Ordering::SeqCst),
        1,
        "một lần bấm = đúng một lần gọi"
    );
}

#[test]
fn kiem_telegram_bi_tu_choi_van_la_cau_tra_loi_khong_phai_loi_may_chu() {
    let (s, _d) = state_trong();
    s.set_telegram_check_provider(Box::new(|| huba::adapters::Health {
        ok: false,
        detail: "token không dùng được: Unauthorized".into(),
    }));
    let (st, v) = post(&s, "/api/connections/telegram/check", Some(ORIGIN), true);
    assert_eq!(
        st, 200,
        "Telegram từ chối là một KẾT QUẢ đo, không phải máy chủ huba hỏng: {v}"
    );
    assert_eq!(v["data"]["ok"], false);
    assert_eq!(
        v["data"]["detail"], "token không dùng được: Unauthorized",
        "nguyên văn"
    );
}
