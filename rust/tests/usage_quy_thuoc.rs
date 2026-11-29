//! K5.7 — quy thuộc tài khoản cho lượt Claude.
//!
//! Nhật ký `.jsonl` của MỌI tài khoản nằm chung một thư mục (`~/.claude-accN/projects` là symlink — đo 30/11), nên thư mục
//! nhật ký không nói được tài khoản. Nhưng `session-env/<id>` và `file-history/<id>` là thư mục RIÊNG của từng tài khoản:
//! đo 30/11 trên 247 nhật ký: 174 thuộc đúng MỘT acc, 0 thuộc nhiều acc, 73 không có dấu vết.
//! Luật khoá ở đây: đúng một acc ⟹ gán · nhiều acc ⟹ KHÔNG đoán (giữ «chưa quy thuộc», đếm riêng) · thư mục là symlink ⟹ bỏ
//! (symlink chung là đúng cái bẫy đã làm thư mục nhật ký vô dụng) · lượt opencode đã có tài khoản ⟹ không đụng.

use huba::usage::{quet_claude, quy_thuoc_claude, Scan};
use std::io::Cursor;

fn dong(id: &str, sid: &str) -> String {
    format!(
        r#"{{"type":"assistant","sessionId":"{sid}","timestamp":"2026-11-30T01:00:00Z","message":{{"id":"{id}","model":"m","usage":{{"input_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"output_tokens":1}}}}}}"#
    )
}

#[test]
fn mot_acc_thi_gan_nhieu_acc_thi_khong_doan_symlink_thi_bo() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let a = tmp.path().join(".claude-accA");
    let b = tmp.path().join(".claude-accB");
    let c = tmp.path().join(".claude-accC");
    for p in [
        a.join("session-env/S1"),
        b.join("file-history/S2"),
        a.join("session-env/S3"),
        b.join("session-env/S3"),
    ] {
        std::fs::create_dir_all(p).expect("mkdir");
    }
    // accC: `session-env` là SYMLINK sang của accA ⟹ không được tính là bằng chứng của accC.
    std::fs::create_dir_all(&c).expect("mkdir");
    // Windows: tạo symlink cần quyền riêng ⟹ phần symlink chỉ đo trên Unix (Linux + Mac — hai máy đang chạy huba).
    #[cfg(unix)]
    std::os::unix::fs::symlink(a.join("session-env"), c.join("session-env")).expect("symlink");

    let mut s = String::new();
    for (id, sid) in [
        ("m1", "S1"),
        ("m1b", "S1"),
        ("m2", "S2"),
        ("m3", "S3"),
        ("m4", "S4"),
    ] {
        s += &dong(id, sid);
        s += "\n";
    }
    let mut scan = Scan::default();
    quet_claude(Cursor::new(s), "t", &mut scan);
    let accs = vec![
        ("accA".to_string(), a.clone()),
        ("accB".to_string(), b.clone()),
        ("accC".to_string(), c.clone()),
    ];
    let q = quy_thuoc_claude(&mut scan, &accs);
    let tk = |sid: &str| -> Vec<String> {
        scan.recs
            .iter()
            .filter(|r| r.session_id == sid)
            .map(|r| r.tai_khoan.clone())
            .collect()
    };
    assert_eq!(
        tk("S1"),
        vec!["accA", "accA"],
        "đúng một acc ⟹ gán cho mọi lượt của phiên"
    );
    assert_eq!(tk("S2"), vec!["accB"], "file-history cũng là bằng chứng");
    assert_eq!(tk("S3"), vec![""], "hai acc cùng có ⟹ KHÔNG đoán");
    assert_eq!(tk("S4"), vec![""], "không có dấu vết ⟹ chưa quy thuộc");
    assert_eq!((q.so_phien, q.da_gan, q.nhieu_acc), (4, 2, 1), "{q:?}");
    assert_eq!(
        q.bo_symlink,
        u64::from(cfg!(unix)),
        "symlink phải được ĐẾM là đã bỏ, không im lặng"
    );
}

#[test]
fn luot_opencode_da_co_tai_khoan_khong_bi_dung() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let a = tmp.path().join(".claude-accA");
    std::fs::create_dir_all(a.join("session-env/S1")).expect("mkdir");
    let mut scan = Scan::default();
    quet_claude(
        Cursor::new(format!("{}\n", dong("m1", "S1"))),
        "t",
        &mut scan,
    );
    scan.recs[0].cli = "opencode".into();
    scan.recs[0].tai_khoan = "acc9".into();
    quy_thuoc_claude(&mut scan, &[("accA".to_string(), a)]);
    assert_eq!(scan.recs[0].tai_khoan, "acc9");
}
