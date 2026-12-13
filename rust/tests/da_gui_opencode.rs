//! Một cú dán vào phiên OPENCODE phải được đối chiếu bằng KHO CỦA CHÍNH NÓ, không
//! phải nhật ký `.jsonl` của `claude`.
//!
//! 🔴 Nợ đo được tới 2026-12-13: `runin_paste_khong_do_duoc_nhat_ky` **340 lượt**,
//! riêng 11/12 = 28 · 12/12 = 29 · 13/12 = 10 — trong khi khối dán nằm sẵn trong
//! `session_message` của kho opencode. Ca gần nhất (`ses_d9662bdde…`): log ghi
//! "không tìm/đọc được nhật ký phiên" lúc **01:46:35.938Z**, còn hàng `user` mang
//! khối `$ git -C … push origin HEAD:main` có `time.created` = **01:46:36.296Z** —
//! dữ liệu ở đó, chỉ là huba không có đường nào đọc nó.
//!
//! Bài này khoá ĐÚNG VÒNG `/runin` đi qua: mốc trước khi dán → dán (một hàng
//! `user` mới) → mốc cũ không thấy, mốc mới thấy khối của ĐÚNG lệnh ấy.

use rusqlite::Connection;
use std::path::{Path, PathBuf};

use huba::opencode::{last_user_seq, user_turns_after};
use huba::pipeline::khoi_vao_luot_user_opencode;

const SID: &str = "ses_d9662bdde";
/// Lệnh thật của ca 13/12 01:46Z.
const LENH: &str = "git -C /home/user1/projects/huba push origin HEAD:main";
/// Khối thật của ca ấy (rút gọn phần sau dòng lệnh).
const KHOI: &str = "[huba chạy hộ]\n$ git -C /home/user1/projects/huba push origin HEAD:main\n\
                    ✅ xong (4.4s)\n[stderr] To https://github.com/dipgle/tele-sihub.git\n\
                    20c451a..043f4ea  HEAD -> main";

/// Một kho tối thiểu đúng cột mà truy vấn dùng; hàng `user` mang hình dạng THẬT
/// của bản opencode đang chạy: `{"time":{"created":…},"text":"…"}`.
fn kho(rows: &[(i64, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("opencode.db");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE TABLE session_message (
            id TEXT PRIMARY KEY, session_id TEXT NOT NULL, type TEXT NOT NULL,
            seq INTEGER NOT NULL, time_created INTEGER NOT NULL,
            time_updated INTEGER NOT NULL, data TEXT NOT NULL
        );",
    )
    .unwrap();
    chen(&c, rows);
    (dir, db)
}

fn chen(c: &Connection, rows: &[(i64, &str)]) {
    for (seq, text) in rows {
        let data =
            serde_json::json!({ "time": { "created": seq * 1000 }, "text": text }).to_string();
        c.execute(
            "INSERT INTO session_message (id,session_id,type,seq,time_created,time_updated,data)
             VALUES (?1,?2,'user',?3,?4,?4,?5)",
            rusqlite::params![format!("m{seq}"), SID, seq, seq * 1000, data],
        )
        .unwrap();
    }
}

fn da_nhan(db: &Path, moc: i64) -> bool {
    user_turns_after(db, SID, moc)
        .expect("đọc được kho")
        .iter()
        .any(|t| khoi_vao_luot_user_opencode(t, LENH))
}

/// Vế GREEN của ca 01:46Z: mốc đặt TRƯỚC khi dán, hàng `user` mới mang khối của
/// đúng lệnh ấy ⟹ ĐÃ NHẬN. Không có hàng ấy ⟹ chưa nhận (phép đo không mù).
#[test]
fn cu_dan_vao_phien_opencode_duoc_nhat_ky_cua_chinh_no_xac_nhan() {
    let (dir, db) = kho(&[(1, "câu trước đó của Hà")]);
    let moc = last_user_seq(&db, SID).unwrap();
    assert_eq!(moc, Some(1));
    assert!(!da_nhan(&db, moc.unwrap()), "chưa dán thì chưa nhận");

    // Dán: opencode ghi MỘT hàng user mới.
    chen(&Connection::open(&db).unwrap(), &[(3, KHOI)]);
    assert!(
        da_nhan(&db, moc.unwrap()),
        "hàng user mang khối [huba chạy hộ] phải được nhận là ĐÃ NHẬN"
    );
    let _ = dir;
}

/// ĐỐI CHỨNG NGƯỢC: một hàng `user` MỚI nhưng của lệnh KHÁC không được tính —
/// nếu không, cú dán nào cũng "đã nhận" và lớp bảo vệ thành đồ trang trí.
#[test]
fn hang_user_moi_cua_lenh_khac_khong_duoc_tinh() {
    let (_dir, db) = kho(&[
        (1, "câu trước"),
        (
            3,
            "[huba chạy hộ]\n$ git -C /x push origin lan/khac\n✅ xong",
        ),
    ]);
    assert!(!da_nhan(&db, 1), "lệnh khác ⟹ chưa nhận");
    // Cùng kho, thêm đúng khối của lệnh này ⟹ nhận (để bài trên không xanh oan).
    chen(
        &Connection::open(&db).unwrap(),
        &[(5, &format!("{KHOI}\n"))],
    );
    assert!(da_nhan(&db, 1));
}

/// Kho KHÔNG ĐỌC ĐƯỢC phải là `None`/`Err` — không được rỗng-hoá thành "chưa
/// nhận" (nuốt lỗi thành rỗng hợp lệ), cũng không thành "đã nhận".
#[test]
fn kho_khong_doc_duoc_khong_bi_hoa_thanh_ket_luan() {
    let dir = tempfile::tempdir().unwrap();
    let thieu = dir.path().join("khong-co.db");
    assert!(last_user_seq(&thieu, SID).is_err());
    assert_eq!(user_turns_after(&thieu, SID, 0), None);
}
