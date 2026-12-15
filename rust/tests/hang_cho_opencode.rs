//! Phiên opencode ĐANG BẬN nhận khối `/runin` vào HÀNG CHỜ của nó — không phải «còn nằm trong ô».
//!
//! 🔴 Đo 14/12 hai ca thật (log `runin_paste_chua_vao_nhat_ky` → `runin_block_left_in_box`):
//! - `ses_d92d89c3` (acc9): dán ~22:37:52Z, màn `esc interrupt` + ô nhập trống; hàng `user` mang khối
//!   vào `session_message` lúc **22:38:42Z** (~50 s, quá cửa sổ 8 s).
//! - `ses_d8fda4f4` (acc9): dán ~10:08:50Z, cùng hình dạng màn; vào kho lúc **10:09:06Z**.
//!
//! Cả hai bị báo «⚠ kết quả còn NẰM TRONG Ô NHẬP — chưa gửi» — đúng lúc nhìn, sai ngay sau đó; người
//! đọc bấm `/send_` thì gửi một lượt rỗng. Màn thật: `fixtures/man-opencode-ban-hang-cho-20261214.txt`
//! (trích nguyên văn `ve.day_man` của log ca 22:38Z).

use std::path::PathBuf;

use huba::opencode::session_busy;
use huba::pipeline::opencode_khoi_xep_hang;

fn fixture(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("đọc {}: {e}", p.display()))
}

const KHOI: &str =
    "[huba chạy hộ]\n$ git -C /mnt/data/projects/huba push origin HEAD:main\n✅ xong (6.0s)";

#[test]
fn ban_va_o_trong_la_hang_cho() {
    let man = fixture("man-opencode-ban-hang-cho-20261214.txt");
    // Neo: màn thật phải có ô nhập opencode đọc được và TRỐNG — không thì bài dưới xanh vì lý do khác.
    assert_eq!(
        huba::keys::opencode_input_text(&man).as_deref(),
        Some(""),
        "fixture phải là ô nhập opencode trống"
    );
    assert!(opencode_khoi_xep_hang(Some(true), &man, KHOI));
}

#[test]
fn khong_ban_hoac_khong_biet_thi_khong_doi_cau() {
    let man = fixture("man-opencode-ban-hang-cho-20261214.txt");
    assert!(!opencode_khoi_xep_hang(Some(false), &man, KHOI));
    assert!(!opencode_khoi_xep_hang(None, &man, KHOI));
}

/// Đối chứng ngược: khối CÒN trong ô (opencode vẽ nhãn `[Pasted ~5 lines]`, màn 23/11) ⟹ KHÔNG phải hàng chờ.
#[test]
fn khoi_con_trong_o_khong_phai_hang_cho() {
    let man = fixture("man-o-nhap-opencode-khoi-dan-chua-gui-20261123.txt");
    assert!(huba::keys::opencode_input_text(&man).is_some_and(|o| o.contains("[Pasted")));
    assert!(!opencode_khoi_xep_hang(Some(true), &man, KHOI));
}

/// Khối chưa thu thành nhãn mà chữ của nó còn trong ô ⟹ không phải hàng chờ.
#[test]
fn chu_khoi_con_trong_o_khong_phai_hang_cho() {
    let man = "  ┃\n  ┃  [huba chạy hộ] $ git -C /mnt/data/projects/huba push\n  ┃\n  \
               ┃  Build · DeepSeek V4.1 Flash 1214 OpenCode Go · high\n  ╹▀▀▀▀▀▀▀▀\n";
    assert!(huba::keys::opencode_input_text(man).is_some_and(|o| !o.is_empty()));
    assert!(!opencode_khoi_xep_hang(Some(true), man, KHOI));
}

/// Không đọc được ô (màn không phải opencode) ⟹ không đo được ⟹ không đổi câu.
#[test]
fn khong_doc_duoc_o_thi_khong_doi_cau() {
    assert!(!opencode_khoi_xep_hang(
        Some(true),
        "❯ \n? for shortcuts\n",
        KHOI
    ));
}

fn kho(sql: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("opencode.db");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(sql)
        .unwrap();
    (dir, db)
}

#[test]
fn ban_ranh_doc_thang_tu_session_v2() {
    let (_d, db) = kho(
        "CREATE TABLE session_v2 (id TEXT PRIMARY KEY, time_busy INTEGER, time_idle INTEGER);
         INSERT INTO session_v2 VALUES ('ban', 200, 100), ('ranh', 100, 200), ('moi', 50, NULL);",
    );
    assert_eq!(session_busy(&db, "ban"), Ok(Some(true)));
    assert_eq!(session_busy(&db, "ranh"), Ok(Some(false)));
    assert_eq!(session_busy(&db, "moi"), Ok(Some(true)));
    assert_eq!(session_busy(&db, "khong-co"), Ok(None));
}

/// Kho đời cũ (không cột) = «không khai»; không có kho = KHÔNG ĐỌC ĐƯỢC — hai chuyện khác nhau.
#[test]
fn kho_cu_la_khong_khai_kho_mat_la_loi() {
    let (_d, db) = kho("CREATE TABLE session_v2 (id TEXT PRIMARY KEY);
                        INSERT INTO session_v2 VALUES ('x');");
    assert_eq!(session_busy(&db, "x"), Ok(None));
    assert!(session_busy(&PathBuf::from("/khong/co/kho.db"), "x").is_err());
}
