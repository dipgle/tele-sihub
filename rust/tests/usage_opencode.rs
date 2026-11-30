//! K5.6 — usage của phiên opencode, đọc từ kho `opencode.db` của từng tài khoản.
//!
//! Đo 30/11 trên kho thật (acc8/acc9): `input` KHÔNG gồm cache · bộ đếm của PHIÊN là tích luỹ và lệch với tổng LƯỢT ·
//! `reasoning` khai riêng, chưa biết có nằm trong `output` ⟹ không cộng. Bài này khoá đúng ba điều ấy + quy thuộc tài khoản.

use huba::usage::{quet_opencode, tong_hop, Scan};
use rusqlite::Connection;

fn kho(dir: &std::path::Path) -> std::path::PathBuf {
    let p = dir.join("opencode.db");
    let c = Connection::open(&p).expect("mở kho");
    c.execute_batch(
        "CREATE TABLE session_v2 (id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT NOT NULL,
            tokens_input INTEGER, tokens_output INTEGER, time_created INTEGER NOT NULL);
         CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL,
            seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
         -- bộ đếm phiên CỐ Ý lớn hơn tổng lượt (đo thật: lượt cũ không còn trong kho)
         INSERT INTO session_v2 VALUES ('ses_cha', NULL, '/goc/du-an/mod', 9999, 888, 1);
         INSERT INTO session_v2 VALUES ('ses_con', 'ses_cha', '/goc/du-an/mod', 0, 0, 2);",
    )
    .expect("dựng kho");
    let tin = |id: &str, sid: &str, seq: i64, t: i64, data: &str, typ: &str| {
        c.execute(
            "INSERT INTO session_message VALUES (?1,?2,?3,?4,?5,?5,?6)",
            rusqlite::params![id, sid, typ, seq, t, data],
        )
        .expect("chèn");
    };
    let tk = r#"{"model":{"id":"gpt-x"},"tokens":{"input":100,"output":20,"reasoning":7,"cache":{"read":1000,"write":5}}}"#;
    tin("m1", "ses_cha", 1, 1_794_744_076_770, tk, "assistant");
    tin(
        "u1",
        "ses_cha",
        2,
        1_794_744_076_771,
        r#"{"tokens":{"input":555}}"#,
        "user",
    );
    tin("m2", "ses_con", 1, 1_794_744_076_772, tk, "assistant");
    // Lượt đang chạy: chưa có tokens ⟹ thiếu, không phải 0.
    tin(
        "m3",
        "ses_cha",
        3,
        1_794_744_076_773,
        r#"{"model":{"id":"gpt-x"}}"#,
        "assistant",
    );
    p
}

#[test]
fn opencode_tinh_theo_luot_input_khong_gom_cache_reasoning_khong_cong() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db = kho(tmp.path());
    let mut scan = Scan::default();
    let ng = quet_opencode(&db, "acc9", &mut scan);
    assert_eq!(ng.loi, None);
    assert_eq!(
        scan.recs.len(),
        3,
        "chỉ lượt assistant (2 đủ + 1 thiếu), không tính tin user"
    );
    assert_eq!((ng.so_luot, ng.luot_thieu), (3, 1));
    let m1 = scan
        .recs
        .iter()
        .find(|r| r.msg_id.ends_with(":m1"))
        .expect("m1");
    assert_eq!(
        m1.input_tong(),
        Some(1105),
        "input KHÔNG gồm cache ⟹ cộng 100 + 1000 + 5"
    );
    assert_eq!(
        m1.tong(),
        Some(1125),
        "reasoning (7) không được cộng vào tổng"
    );
    assert_eq!(m1.reasoning, Some(7));
    assert_eq!(
        (m1.cli.as_str(), m1.tai_khoan.as_str()),
        ("opencode", "acc9")
    );
    assert!(!m1.subagent);
    let m2 = scan
        .recs
        .iter()
        .find(|r| r.msg_id.ends_with(":m2"))
        .expect("m2");
    assert!(m2.subagent, "phiên có parent_id ⟹ lượt của subagent");
    let m3 = scan
        .recs
        .iter()
        .find(|r| r.msg_id.ends_with(":m3"))
        .expect("m3");
    assert!(
        !m3.du() && m3.tong().is_none(),
        "thiếu tokens ⟹ chưa đo, không phải 0"
    );
    // Đối chiếu phiên vs lượt: chênh được NÓI ra, không giấu.
    assert_eq!((ng.input_luot, ng.input_phien), (200, 9999));
    assert_eq!((ng.output_luot, ng.output_phien), (40, 888));

    let v = tong_hop(&scan, std::path::Path::new("/goc"), &[], &[ng], None);
    let khoi = v["khoi"].as_array().expect("khoi");
    assert!(khoi
        .iter()
        .all(|k| k["cli"] == "opencode" && k["tai_khoan"] == "acc9"));
    let reasoning: u64 = khoi
        .iter()
        .map(|k| k["reasoning"].as_u64().unwrap_or(0))
        .sum();
    assert_eq!(reasoning, 14);
    assert_eq!(v["nguon"]["opencode"][0]["input_phien"], 9999);
    assert_eq!(v["phien"]["ses_cha"]["du_an"], "du-an");
}

#[test]
fn kho_hong_thi_noi_loi_khong_im_lang() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db = tmp.path().join("opencode.db");
    std::fs::write(&db, b"day khong phai sqlite").expect("ghi");
    let mut scan = Scan::default();
    let ng = quet_opencode(&db, "acc8", &mut scan);
    assert!(ng.loi.is_some(), "kho hỏng mà không báo lỗi = im lặng");
    assert!(scan.recs.is_empty());
}
