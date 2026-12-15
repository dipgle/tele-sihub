//! Nút lệnh (▶️/🖥) cho phiên OPENCODE — nguồn là kho `session_message`, không phải `.jsonl`.
//!
//! 🔴 Nợ `cmd_source_no_transcript` (đo 15/12, `~/huba/logs/huba.log`): 1669/1980 dòng là phiên `ses_…`
//! ⟹ phiên opencode không bao giờ có nút lệnh, kể cả lệnh cổng bảo mật vừa chặn. Hình dạng bản ghi
//! dưới đây chép từ kho thật acc9 (15/12): lệnh `git push` bị chặn mang
//! `state.status:"error"` + `state.error.type:"permission.rejected"`.

use huba::opencode::{dich_ban_ghi, last_turns_claude_shape};
use huba::sessions::commands_in_last_turn;

const PUSH: &str = "cd /mnt/data/projects && git push origin main 2>&1 | tail -3";

fn luot_user(t: &str) -> String {
    serde_json::json!({ "time": { "created": 1 }, "text": t }).to_string()
}

fn luot_assistant_bi_chan() -> String {
    serde_json::json!({
        "content": [
            { "type": "reasoning", "text": "đẩy lên" },
            { "type": "text", "text": "Đẩy nhánh main." },
            { "type": "tool", "id": "call_1", "name": "shell", "executed": false,
              "state": { "status": "error",
                         "input": { "command": PUSH, "timeout": 180000 },
                         "error": { "type": "permission.rejected", "message": "Permission denied: shell" } } }
        ]
    })
    .to_string()
}

fn luot_assistant_chay_hong() -> String {
    serde_json::json!({
        "content": [
            { "type": "tool", "id": "call_2", "name": "shell",
              "state": { "status": "error", "input": { "command": "false" },
                         "error": { "type": "unknown", "message": "exit 1" } } }
        ]
    })
    .to_string()
}

fn dich(rows: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (k, d) in rows {
        dich_ban_ghi(&mut out, k, d, Some("/mnt/data/projects/huba"));
    }
    out
}

#[test]
fn lenh_bi_cong_chan_thanh_nut() {
    let tail = dich(&[
        ("user", luot_user("đẩy đi")),
        ("assistant", luot_assistant_bi_chan()),
    ]);
    let cmds = commands_in_last_turn(&tail, 5);
    assert!(
        cmds.iter().any(|c| c.line == PUSH),
        "lệnh bị chặn phải thành nút — được: {cmds:?}"
    );
}

/// Đối chứng ngược: lệnh chạy HỎNG (không phải cổng chặn) không được dịch thành «bị từ chối».
#[test]
fn lenh_chay_hong_khong_phai_bi_chan() {
    let tail = dich(&[
        ("user", luot_user("chạy thử")),
        ("assistant", luot_assistant_chay_hong()),
    ]);
    assert!(
        !tail.contains("has been denied"),
        "lỗi thường bị dịch nhầm thành cổng chặn: {tail}"
    );
    assert!(commands_in_last_turn(&tail, 5)
        .iter()
        .all(|c| c.line != "false"));
}

/// Chỉ LƯỢT CUỐI: lệnh bị chặn ở lượt trước, rồi chủ máy gõ câu mới ⟹ không còn là việc kế.
#[test]
fn lenh_luot_truoc_khong_con_la_nut() {
    let tail = dich(&[
        ("user", luot_user("đẩy đi")),
        ("assistant", luot_assistant_bi_chan()),
        ("user", luot_user("thôi, làm việc khác")),
    ]);
    assert!(commands_in_last_turn(&tail, 5)
        .iter()
        .all(|c| c.line != PUSH));
}

#[test]
fn doc_tu_kho_va_phan_biet_khong_doc_duoc() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("opencode.db");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL,
            seq INTEGER NOT NULL, time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE TABLE session_v2 (id TEXT PRIMARY KEY, directory TEXT);
         INSERT INTO session_v2 VALUES ('ses_a', '/mnt/data/projects/huba');",
    )
    .unwrap();
    for (i, (k, d)) in [
        ("user", luot_user("đẩy đi")),
        ("idle", "{}".to_string()),
        ("assistant", luot_assistant_bi_chan()),
    ]
    .iter()
    .enumerate()
    {
        c.execute(
            "INSERT INTO session_message VALUES (?1, 'ses_a', ?2, ?3, 0, 0, ?4)",
            rusqlite::params![format!("m{i}"), k, i as i64, d],
        )
        .unwrap();
    }
    let tail = last_turns_claude_shape(&db, "ses_a", 80).unwrap();
    assert!(
        tail.contains("/mnt/data/projects/huba"),
        "cwd phải theo thư mục phiên"
    );
    assert!(commands_in_last_turn(&tail, 5)
        .iter()
        .any(|x| x.line == PUSH));
    // Phiên không có bản ghi ⟹ rỗng HỢP LỆ; kho mất ⟹ Err — hai chuyện khác nhau.
    assert_eq!(
        last_turns_claude_shape(&db, "ses_khong", 80),
        Ok(String::new())
    );
    assert!(last_turns_claude_shape(std::path::Path::new("/khong/co.db"), "ses_a", 80).is_err());
}

/// ĐO TRÊN KHO THẬT (không chạy trong gate): `HUBA_KHO_OPENCODE=<opencode.db> HUBA_PHIEN=<ses_…>
/// cargo test --offline --test lenh_opencode do_tren_kho_that -- --ignored --nocapture`.
#[test]
#[ignore]
fn do_tren_kho_that() {
    let (Ok(db), Ok(sid)) = (
        std::env::var("HUBA_KHO_OPENCODE"),
        std::env::var("HUBA_PHIEN"),
    ) else {
        panic!("KHÔNG ĐO ĐƯỢC: thiếu HUBA_KHO_OPENCODE / HUBA_PHIEN");
    };
    let tail = last_turns_claude_shape(std::path::Path::new(&db), &sid, huba::opencode::TURN_ROWS)
        .expect("đọc kho");
    let cmds = commands_in_last_turn(&tail, 5);
    println!("BAN_GHI={} NUT={}", tail.lines().count(), cmds.len());
    let loi = huba::sessions::last_prose_at(&tail, 300);
    println!("LOI_CUOI={loi:?}");
    for c in &cmds {
        println!(
            "NUT cwd={} | {}",
            c.cwd,
            c.line.chars().take(160).collect::<String>()
        );
    }
}

/// `stream()` / `handover_from_journal` cho phiên opencode đi CHUNG `parse_stream` qua bộ dịch: phải ra
/// lượt «say» của CẢ chủ máy lẫn phiên — không có thì `/handover -a` cho phiên opencode hết hạn mức
/// trả «nhật ký không có lượt nói nào» (15/12).
#[test]
fn luot_noi_opencode_vao_stream() {
    let tail = dich(&[
        ("user", luot_user("đẩy đi")),
        ("assistant", luot_assistant_bi_chan()),
    ]);
    let st = huba::sessions::parse_stream(&tail, 20);
    let noi: Vec<(String, String)> = st
        .events
        .iter()
        .filter(|e| e.kind == "say")
        .map(|e| (e.role.clone(), e.text.clone()))
        .collect();
    assert!(
        noi.iter().any(|(r, t)| r == "user" && t.contains("đẩy đi")),
        "thiếu lượt chủ máy: {noi:?}"
    );
    assert!(
        noi.iter()
            .any(|(r, t)| r == "assistant" && t.contains("Đẩy nhánh main")),
        "thiếu lượt phiên: {noi:?}"
    );
}

/// «vừa xong» của phiên opencode lấy tóm ý từ `last_prose_at` qua bộ dịch — phải ra ĐÚNG lời cuối của
/// lượt cuối, kèm mốc ISO (`timestamp` dịch từ `time.created`). Trước 15/12 `last_say` chỉ biết `.jsonl`.
#[test]
fn loi_cuoi_opencode_co_moc() {
    let a1 = serde_json::json!({"time":{"created":1_797_000_000_000_i64},
        "content":[{"type":"text","text":"Lời lượt trước."}]})
    .to_string();
    let a2 = serde_json::json!({"time":{"created":1_797_000_060_000_i64},
        "content":[{"type":"reasoning","text":"nghĩ"},{"type":"text","text":"Đã đẩy xong, 278/278 xanh."}]})
    .to_string();
    let tail = dich(&[
        ("user", luot_user("làm A")),
        ("assistant", a1),
        ("user", luot_user("làm B")),
        ("assistant", a2),
    ]);
    let (said, at) = huba::sessions::last_prose_at(&tail, 400).expect("có lời cuối");
    assert!(said.contains("278/278"), "lời cuối sai: {said}");
    assert!(!said.contains("lượt trước"), "lẫn lượt trước: {said}");
    assert!(
        at.as_deref() == Some("2026-12-11T14:41:00+00:00"),
        "mốc: {at:?}"
    );
}
