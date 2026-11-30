//! K7.1 — `GET /api/activity` (dữ liệu của màn «Hoạt động»): CHỈ ĐỌC ba nguồn đã có — đuôi `logs/huba.log`, bảng `tin_den`,
//! bảng `runs` (+ `cmd_log`).
//!
//! Bốn chỗ dễ thành «xanh mà mù», mỗi chỗ một ca:
//! ① nhật ký thật 105 MB (đo 30/11) ⟹ chỉ đọc ĐUÔI; dòng đầu bị cắt dở thì bỏ và ĐẾM, không chấm là dòng hỏng;
//! ② dòng hỏng ⟹ bộ đếm tăng — không lẳng lặng thành «0 hoạt động»;
//! ③ «không đọc được» (thiếu tệp / thiếu bảng) là trạng thái RIÊNG, khác «đọc được và rỗng»;
//! ④ một nguồn hỏng không làm trắng nguồn khác; đường đọc KHÔNG tạo/ghi cơ sở dữ liệu (hubd là người ghi duy nhất).

use std::collections::BTreeMap;
use std::path::Path;

use huba::db::{Db, RunFinish};
use huba::localserver::Req;
use huba::ui_activity::{doc_duoi, khoi_db, khoi_log, tom_tat_log};
use huba::uiserver::{handle, UiState, COOKIE};
use serde_json::{json, Value};

fn dong(i: usize, level: &str, msg: &str, them: Value) -> String {
    let mut o = json!({ "ts": format!("2026-11-30T03:{:02}:{:02}.000Z", i / 60 % 60, i % 60), "level": level, "msg": msg });
    if let (Some(a), Value::Object(b)) = (o.as_object_mut(), them) {
        for (k, v) in b {
            a.insert(k, v);
        }
    }
    o.to_string()
}

fn ghi(dir: &Path, noi_dung: &str) -> std::path::PathBuf {
    let p = dir.join("huba.log");
    std::fs::write(&p, noi_dung).expect("ghi log mẫu");
    p
}

// ── ① khung đọc ────────────────────────────────────────────────────────────

#[test]
fn tep_lon_hon_khung_chi_doc_duoi_va_bo_dong_dau_do() {
    let d = tempfile::tempdir().unwrap();
    let mut s = String::new();
    for i in 0..400 {
        s.push_str(&dong(i, "info", "cycle_done", json!({ "i": i })));
        s.push('\n');
    }
    let p = ghi(d.path(), &s);
    const KHUNG: u64 = 4096;
    let duoi = doc_duoi(&p, KHUNG).expect("đọc đuôi");
    assert_eq!(duoi.co_tep, s.len() as u64);
    assert!(duoi.bytes.len() as u64 <= KHUNG, "không đọc quá khung");
    assert!(
        duoi.cat_dau,
        "tệp lớn hơn khung và khung rơi giữa dòng ⟹ dòng đầu bị cắt"
    );

    // Đếm ĐỘC LẬP: lấy đúng 4096 byte cuối, bỏ mảnh đầu, đếm dòng còn lại.
    let cuoi = &s.as_bytes()[s.len() - KHUNG as usize..];
    let manh: Vec<&[u8]> = cuoi.split(|b| *b == b'\n').collect();
    let mong = manh[1..].iter().filter(|m| !m.is_empty()).count() as u64;
    assert!(
        mong > 10,
        "mẫu phải đủ dòng để phép đếm có nghĩa (được {mong})"
    );

    let v = tom_tat_log(&duoi);
    assert_eq!(v["dong"], mong);
    assert_eq!(v["bo_dau"], 1, "dòng đầu dở được ĐẾM riêng");
    assert_eq!(v["hong"], 0, "dòng cắt dở không phải dòng hỏng");
    assert_eq!(
        v["den"], "2026-11-30T03:06:39.000Z",
        "dòng cuối cùng của tệp (i = 399)"
    );
}

#[test]
fn tep_nho_hon_khung_khong_bo_dong_nao() {
    let d = tempfile::tempdir().unwrap();
    let s = format!(
        "{}\n{}\n",
        dong(0, "info", "a", json!({})),
        dong(1, "info", "b", json!({}))
    );
    let p = ghi(d.path(), &s);
    let duoi = doc_duoi(&p, 1 << 20).unwrap();
    assert!(!duoi.cat_dau);
    let v = tom_tat_log(&duoi);
    assert_eq!(v["dong"], 2, "cấy «luôn bỏ dòng đầu» ⟹ còn 1 ⟹ đỏ");
    assert_eq!(v["bo_dau"], 0);
    assert_eq!(v["tu"], "2026-11-30T03:00:00.000Z");
}

#[test]
fn khung_roi_dung_dau_dong_thi_dong_ay_duoc_giu() {
    let d = tempfile::tempdir().unwrap();
    let a = dong(0, "info", "truoc", json!({}));
    let b = dong(1, "warn", "sau", json!({}));
    let s = format!("{a}\n{b}\n");
    let p = ghi(d.path(), &s);
    // Khung = đúng độ dài dòng sau + dấu xuống dòng ⟹ byte ngay trước khung là '\n' ⟹ không có gì bị cắt.
    let duoi = doc_duoi(&p, b.len() as u64 + 1).unwrap();
    assert!(
        !duoi.cat_dau,
        "byte trước khung là xuống dòng ⟹ dòng đầu khung là dòng TRỌN"
    );
    let v = tom_tat_log(&duoi);
    assert_eq!(v["dong"], 1);
    assert_eq!(v["bo_dau"], 0);
    assert_eq!(v["nhom"][0]["msg"], "sau");
}

// ── ② dòng hỏng ────────────────────────────────────────────────────────────

#[test]
fn dong_hong_duoc_dem_khong_nuot_thanh_rong() {
    let d = tempfile::tempdir().unwrap();
    let s = [
        dong(0, "info", "cycle_done", json!({})),
        "thread 'main' panicked at src/x.rs:1:1".to_string(),
        r#"{"ts":"2026-11-30T03:00:01.000Z","msg":"thieu_level"}"#.to_string(),
        "[1,2,3]".to_string(),
        dong(
            2,
            "error",
            "telegram_poll_rejected",
            json!({ "why": "401" }),
        ),
    ]
    .join("\n")
        + "\n";
    let p = ghi(d.path(), &s);
    let v = khoi_log(&p, 1 << 20);
    assert_eq!(v["doc_duoc"], true);
    assert_eq!(v["dong"], 2, "hai dòng đúng dạng");
    assert_eq!(
        v["hong"], 3,
        "chữ panic · thiếu level · JSON không phải đối tượng"
    );
    assert_eq!(v["muc"]["error"], 1);
}

#[test]
fn dong_cuoi_dang_ghi_do_khong_tinh_la_hong() {
    let d = tempfile::tempdir().unwrap();
    let s = format!(
        "{}\n{{\"ts\":\"2026-11-30T03:0",
        dong(0, "info", "a", json!({}))
    );
    let p = ghi(d.path(), &s);
    let v = khoi_log(&p, 1 << 20);
    assert_eq!(v["dong"], 1);
    assert_eq!(v["hong"], 0);
    assert_eq!(v["bo_cuoi"], 1, "hubd đang ghi dở dòng cuối ⟹ đếm riêng");
}

// ── ③ không đọc được ≠ rỗng ────────────────────────────────────────────────

#[test]
fn thieu_tep_log_la_chua_do_con_tep_rong_la_rong() {
    let d = tempfile::tempdir().unwrap();
    let thieu = khoi_log(&d.path().join("khong-co.log"), 1 << 20);
    assert_eq!(thieu["doc_duoc"], false);
    assert!(
        thieu["ly_do"]
            .as_str()
            .unwrap_or("")
            .contains("khong-co.log"),
        "lý do phải nêu tệp: {thieu}"
    );
    assert!(
        thieu.get("dong").is_none(),
        "không đọc được thì KHÔNG có con số nào"
    );

    let p = ghi(d.path(), "");
    let rong = khoi_log(&p, 1 << 20);
    assert_eq!(rong["doc_duoc"], true);
    assert_eq!(rong["dong"], 0);
    assert_eq!(rong["nhom"], json!([]));
}

// ── gom câu lặp · sự kiện có `via` · bí mật ────────────────────────────────

#[test]
fn canh_bao_lap_duoc_gom_theo_ten_su_kien() {
    let d = tempfile::tempdir().unwrap();
    let mut s = String::new();
    for i in 0..500 {
        s.push_str(&dong(
            i,
            "warn",
            "claude_books_missing",
            json!({ "account": format!("acc{i}") }),
        ));
        s.push('\n');
    }
    s.push_str(&dong(
        500,
        "error",
        "telegram_poll_rejected",
        json!({ "why": "401" }),
    ));
    s.push('\n');
    for i in 501..504 {
        s.push_str(&dong(i, "info", "cycle_done", json!({})));
        s.push('\n');
    }
    let p = ghi(d.path(), &s);
    let v = khoi_log(&p, 1 << 20);
    assert_eq!(v["muc"], json!({ "error": 1, "info": 3, "warn": 500 }));
    let nhom = v["nhom"].as_array().expect("nhom");
    assert_eq!(
        nhom.len(),
        2,
        "504 dòng ⟹ HAI nhóm, không phải 501 hàng: {nhom:?}"
    );
    // Mới nhất trước: lỗi (i = 500) rồi tới cảnh báo (lần cuối i = 499).
    assert_eq!(nhom[0]["msg"], "telegram_poll_rejected");
    assert_eq!(nhom[0]["so_lan"], 1);
    assert_eq!(nhom[0]["mau"]["why"], "401");
    let w = &nhom[1];
    assert_eq!(w["msg"], "claude_books_missing");
    assert_eq!(w["level"], "warn");
    assert_eq!(w["so_lan"], 500);
    assert_eq!(w["dau"], "2026-11-30T03:00:00.000Z");
    assert_eq!(w["cuoi"], "2026-11-30T03:08:19.000Z");
    assert_eq!(
        w["mau"]["account"], "acc499",
        "mẫu là dòng GẦN NHẤT của nhóm"
    );
}

#[test]
fn su_kien_co_via_giu_tung_dong_moi_truoc() {
    let d = tempfile::tempdir().unwrap();
    let s = [
        dong(
            0,
            "info",
            "config_field_set",
            json!({ "key": "pin_following", "value": true, "via": "chat" }),
        ),
        dong(1, "info", "cycle_done", json!({})),
        dong(
            2,
            "info",
            "config_field_set",
            json!({ "key": "poll_interval_sec", "value": 5, "via": "ui" }),
        ),
    ]
    .join("\n")
        + "\n";
    let p = ghi(d.path(), &s);
    let v = khoi_log(&p, 1 << 20);
    let sk = v["su_kien"].as_array().expect("su_kien");
    assert_eq!(
        sk.len(),
        2,
        "chỉ dòng mang `via` (ai/đường nào đổi), không lấy nhịp vòng"
    );
    assert_eq!(sk[0]["key"], "poll_interval_sec", "mới trước");
    assert_eq!(sk[0]["via"], "ui");
    assert_eq!(sk[1]["key"], "pin_following");
    assert_eq!(v["nhom"], json!([]), "info không vào nhóm cảnh báo");
}

#[test]
fn token_bot_trong_nhat_ky_khong_ra_json() {
    const BI_MAT: &str = "8123456789:AAH-BI-MAT-KHONG-DUOC-LO_xyz";
    let d = tempfile::tempdir().unwrap();
    let s = dong(
        0,
        "warn",
        "telegram_poll_failed",
        json!({ "err": format!("error sending request for url (https://api.telegram.org/bot{BI_MAT}/getUpdates)") }),
    ) + "\n";
    let p = ghi(d.path(), &s);
    assert!(
        std::fs::read_to_string(&p).unwrap().contains(BI_MAT),
        "mẫu phải thật sự mang bí mật"
    );
    let out = khoi_log(&p, 1 << 20).to_string();
    // CÓ thứ mong đợi TRƯỚC, rồi mới khẳng định VẮNG (JSON rỗng không được đọc là «sạch»).
    assert!(out.contains("telegram_poll_failed"), "{out}");
    assert!(out.contains("/bot<token>/getUpdates"), "{out}");
    assert!(
        !out.contains(BI_MAT),
        "token bot lọt ra JSON của màn: {out}"
    );
}

// ── ④ cơ sở dữ liệu: chỉ đọc, từng nguồn một ───────────────────────────────

fn tin_chu(id: i64, chu: &str) -> Value {
    json!({ "update_id": id,
            "message": { "message_id": id * 10, "date": 1_796_000_000 + id, "chat": { "id": 1 }, "text": chu } })
}

#[test]
fn thieu_co_so_du_lieu_la_chua_do_va_khong_bi_tao_ra() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huba.sqlite");
    let v = khoi_db(&p);
    for k in ["tin_den", "runs", "lenh"] {
        assert_eq!(v[k]["doc_duoc"], false, "{k}: {v}");
        assert!(
            !v[k]["ly_do"].as_str().unwrap_or("").is_empty(),
            "{k} phải có lý do"
        );
    }
    assert!(!p.exists(), "đường ĐỌC không được tạo cơ sở dữ liệu");
}

#[test]
fn doc_tin_den_runs_lenh_tu_co_so_du_lieu_that() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huba.sqlite");
    {
        let db = Db::open(&p).expect("mở db");
        let a = db.start_run("cycle", "cycle").unwrap();
        db.finish_run(
            a,
            RunFinish {
                ok: true,
                n_new: 0,
                err: None,
                skipped: None,
            },
        )
        .unwrap();
        let b = db.start_run("cycle", "cycle").unwrap();
        db.finish_run(
            b,
            RunFinish {
                ok: false,
                n_new: 0,
                err: Some("hỏng thử 7f3a".into()),
                skipped: None,
            },
        )
        .unwrap();
        db.start_run("cycle", "cycle").unwrap(); // dở: chưa có finished_at
        db.log_command("session").unwrap();
        db.log_command("shot").unwrap();
        let c = huba::tin_den::mo(&p).expect("mở sổ tin đến");
        assert!(huba::tin_den::ghi_nhan(&c, &tin_chu(7, "/session")).unwrap());
        assert!(huba::tin_den::ghi_nhan(&c, &tin_chu(8, "làm tiếp việc K7")).unwrap());
        huba::tin_den::danh_dau(&c, &[7], huba::tin_den::Buoc::Xong).unwrap();
    }
    let v = khoi_db(&p);
    assert_eq!(v["runs"]["doc_duoc"], true, "{v}");
    assert_eq!(v["runs"]["tong"], 3);
    assert_eq!(v["runs"]["hong"], 1);
    assert_eq!(
        v["runs"]["do"], 1,
        "lượt chưa khép đếm riêng, không gộp vào hỏng hay đạt"
    );
    assert_eq!(
        v["runs"]["hang"].as_array().unwrap().len(),
        1,
        "chỉ đưa lượt HỎNG"
    );
    assert_eq!(v["runs"]["hang"][0]["err"], "hỏng thử 7f3a");

    assert_eq!(v["tin_den"]["doc_duoc"], true);
    assert_eq!(v["tin_den"]["tong"], 2);
    let hang = v["tin_den"]["hang"].as_array().unwrap();
    assert_eq!(hang[0]["update_id"], 8, "mới trước");
    assert_eq!(hang[0]["chu"], "làm tiếp việc K7");
    assert_eq!(hang[0]["buoc"], "nhan");
    assert_eq!(hang[1]["buoc"], "xong");
    assert_eq!(v["tin_den"]["theo_buoc"], json!({ "nhan": 1, "xong": 1 }));

    assert_eq!(v["lenh"]["doc_duoc"], true);
    assert_eq!(v["lenh"]["hang"][0]["name"], "shot", "mới trước");
    assert_eq!(v["lenh"]["hang"][1]["name"], "session");
}

#[test]
fn thieu_bang_tin_den_khong_lam_trang_runs() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("huba.sqlite");
    {
        // Chỉ `Db::open`: có `runs`/`cmd_log`, CHƯA có `tin_den` (kênh Telegram chưa từng khởi động).
        let db = Db::open(&p).unwrap();
        let a = db.start_run("cycle", "cycle").unwrap();
        db.finish_run(
            a,
            RunFinish {
                ok: true,
                n_new: 0,
                err: None,
                skipped: None,
            },
        )
        .unwrap();
    }
    let v = khoi_db(&p);
    assert_eq!(v["tin_den"]["doc_duoc"], false, "{v}");
    assert!(v["tin_den"]["ly_do"]
        .as_str()
        .unwrap_or("")
        .contains("tin_den"));
    assert_eq!(
        v["runs"]["doc_duoc"], true,
        "một nguồn hỏng không kéo nguồn khác"
    );
    assert_eq!(v["runs"]["tong"], 1);
    assert_eq!(v["runs"]["hong"], 0);
}

// ── cửa HTTP ───────────────────────────────────────────────────────────────

const PORT: u16 = 45876;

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
fn api_activity_can_cookie_va_loi_thi_giu_ban_cu() {
    let d = tempfile::tempdir().unwrap();
    let ui = d.path().join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(ui.join("index.html"), "x").unwrap();
    let s = UiState::new(PORT, ui);

    assert_eq!(
        get(&s, "/api/activity", false).0,
        401,
        "không cookie ⟹ không có dữ liệu"
    );

    let (st, v) = get(&s, "/api/activity", true);
    assert_eq!(st, 200);
    assert_eq!(
        v["loading"], true,
        "chưa đọc lần nào ⟹ «đang đọc», không phải rỗng"
    );
    assert!(v["data"].is_null());

    s.put_activity(Ok(json!({ "log": { "doc_duoc": true, "dong": 3 } })), 10);
    let (_, v) = get(&s, "/api/activity", true);
    assert_eq!(v["loading"], false);
    assert_eq!(v["data"]["log"]["dong"], 3);
    assert_eq!(v["ok_at_ms"], 10);

    s.put_activity(Err("đọc hỏng thử".into()), 20);
    let (_, v) = get(&s, "/api/activity", true);
    assert_eq!(v["error"], "đọc hỏng thử");
    assert_eq!(v["data"]["log"]["dong"], 3, "lỗi GIỮ bản cũ, không xoá");
    assert_eq!(v["ok_at_ms"], 10, "mốc đọc ĐƯỢC không nhích khi lỗi");
}
