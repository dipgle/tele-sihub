//! K5.1 — bộ thu usage của Claude: mỗi lượt gọi model tính MỘT lần.
//!
//! 🔴 Đo 30/11 trên nhật ký thật `6c397cb0…jsonl`: **1.901** dòng assistant có `usage` nhưng
//! chỉ **927** `message.id` khác nhau — CLI ghi một dòng cho MỖI khối nội dung của cùng một lượt
//! (văn bản, tool_use…) và chép nguyên `usage` vào từng dòng (974 dòng trùng, 0 dòng khác số).
//! Cộng thẳng mọi dòng ⟹ gần gấp đôi. Bài này khoá: khử trùng theo `message.id`, công bố số dòng
//! trùng / xung đột / hỏng / `<synthetic>`, và «thiếu trường» là trạng thái riêng, không phải 0.

use huba::usage::{quet_claude, quet_thu_muc, Scan};
use std::io::Cursor;

fn dong(id: &str, model: &str, inp: u64, cr: u64, cw: u64, out: u64, ts: &str) -> String {
    format!(
        r#"{{"type":"assistant","sessionId":"S1","cwd":"/p/du-an","timestamp":"{ts}","requestId":"req_{id}","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":{inp},"cache_read_input_tokens":{cr},"cache_creation_input_tokens":{cw},"output_tokens":{out}}}}}}}"#
    )
}

#[test]
fn mot_luot_nhieu_dong_chi_tinh_mot_lan() {
    let mut s = String::new();
    // Lượt A: 3 dòng (3 khối nội dung) cùng usage.
    for _ in 0..3 {
        s += &dong(
            "msg_A",
            "claude-opus-5-5",
            10,
            1000,
            200,
            50,
            "2026-11-30T01:00:00Z",
        );
        s += "\n";
    }
    // Lượt B: 1 dòng.
    s += &dong(
        "msg_B",
        "claude-sonnet-5-5",
        5,
        0,
        0,
        7,
        "2026-11-30T02:00:00Z",
    );
    s += "\n";
    // Dòng người dùng, dòng hỏng, dòng synthetic: không phải lượt gọi model.
    s += r#"{"type":"user","message":{"content":"x"}}"#;
    s += "\n{\"type\":\"assistant\",\"message\":{\"usage\": hỏng\n";
    s += r#"{"type":"assistant","message":{"id":"msg_syn","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0}}}"#;
    s += "\n";

    let mut scan = Scan::default();
    quet_claude(Cursor::new(s), "t.jsonl", &mut scan);
    assert_eq!(
        scan.dong_co_usage, 4,
        "đếm dòng có usage (không gồm synthetic)"
    );
    assert_eq!(
        scan.recs.len(),
        2,
        "khử trùng theo message.id: 2 lượt, không phải 4"
    );
    assert_eq!(scan.dong_trung, 2);
    assert_eq!(
        scan.dong_hong, 1,
        "dòng JSON hỏng phải được ĐẾM, không nuốt"
    );
    assert_eq!(scan.dong_synthetic, 1);
    let a = scan
        .recs
        .iter()
        .find(|r| r.msg_id == "msg_A")
        .expect("có lượt A");
    // Claude: input_tokens KHÔNG gồm cache ⟹ input tổng = 10 + 1000 + 200.
    assert_eq!(a.input_tong(), Some(1210));
    assert_eq!(a.tong(), Some(1260));
    assert_eq!(a.session_id, "S1");
    assert_eq!(a.ngay_utc(), "2026-11-30");
    let tong: u64 = scan.recs.iter().filter_map(|r| r.tong()).sum();
    assert_eq!(tong, 1260 + 12, "tổng token của tệp = mỗi lượt một lần");
}

#[test]
fn cung_id_khac_so_giu_ban_sau_va_dem_xung_dot() {
    let s = format!(
        "{}\n{}\n",
        dong("msg_C", "m", 1, 0, 0, 3, "2026-11-30T01:00:00Z"),
        dong("msg_C", "m", 1, 0, 0, 9, "2026-11-30T01:00:01Z")
    );
    let mut scan = Scan::default();
    quet_claude(Cursor::new(s), "t.jsonl", &mut scan);
    assert_eq!(scan.recs.len(), 1);
    assert_eq!(
        scan.xung_dot, 1,
        "cùng id khác số phải được báo, không im lặng chọn"
    );
    assert_eq!(
        scan.recs[0].output,
        Some(9),
        "giữ bản ghi SAU (bản chốt của lượt)"
    );
}

#[test]
fn thieu_truong_la_chua_do_khong_phai_0() {
    let s = r#"{"type":"assistant","sessionId":"S","timestamp":"2026-11-30T01:00:00Z","message":{"id":"msg_D","model":"m","usage":{"output_tokens":4}}}"#;
    let mut scan = Scan::default();
    quet_claude(Cursor::new(format!("{s}\n")), "t.jsonl", &mut scan);
    assert_eq!(scan.recs.len(), 1);
    let r = &scan.recs[0];
    assert_eq!(r.input, None);
    assert!(!r.du(), "thiếu input ⟹ bản ghi KHÔNG đủ");
    assert_eq!(r.input_tong(), None, "không đoán input = 0");
    assert_eq!(r.tong(), None);
}

#[test]
fn quet_thu_muc_gom_ca_subagent_va_khu_trung_xuyen_tep() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let p = tmp.path().join("projects/-p-du-an");
    std::fs::create_dir_all(p.join("S1/subagents")).expect("mkdir");
    std::fs::write(
        p.join("S1.jsonl"),
        format!(
            "{}\n",
            dong("msg_A", "m", 1, 0, 0, 1, "2026-11-30T01:00:00Z")
        ),
    )
    .expect("ghi");
    // Subagent: lượt gọi RIÊNG (id khác) ⟹ được tính; usage của cha KHÔNG gồm con.
    std::fs::write(
        p.join("S1/subagents/agent-x.jsonl"),
        format!(
            "{}\n",
            dong("msg_X", "h", 2, 0, 0, 2, "2026-11-30T01:00:05Z")
        ),
    )
    .expect("ghi");
    // Cùng lượt xuất hiện lại ở tệp khác (resume/fork chép lịch sử) ⟹ không nhân đôi.
    std::fs::write(
        p.join("S2.jsonl"),
        format!(
            "{}\n",
            dong("msg_A", "m", 1, 0, 0, 1, "2026-11-30T01:00:00Z")
        ),
    )
    .expect("ghi");
    let scan = quet_thu_muc(&tmp.path().join("projects")).expect("quét");
    assert_eq!(scan.so_tep, 3);
    let mut ids: Vec<_> = scan.recs.iter().map(|r| r.msg_id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, vec!["msg_A", "msg_X"]);
    let x = scan.recs.iter().find(|r| r.msg_id == "msg_X").expect("X");
    assert!(x.subagent, "bản ghi từ subagents/ phải được đánh dấu");
}

#[test]
fn bo_nho_chi_doc_lai_tep_doi_va_bo_tep_mat() {
    use huba::usage::BoNho;
    let tmp = tempfile::tempdir().expect("tempdir");
    let p = tmp.path().join("projects/-p");
    std::fs::create_dir_all(&p).expect("mkdir");
    let a = p.join("A.jsonl");
    let b = p.join("B.jsonl");
    std::fs::write(
        &a,
        format!("{}\n", dong("m1", "x", 1, 0, 0, 1, "2026-11-30T01:00:00Z")),
    )
    .expect("ghi");
    std::fs::write(
        &b,
        format!("{}\n", dong("m2", "x", 1, 0, 0, 1, "2026-11-30T01:00:00Z")),
    )
    .expect("ghi");
    let mut bn = BoNho::default();
    let root = tmp.path().join("projects");
    assert_eq!(bn.quet(&root).expect("q1").recs.len(), 2);
    assert_eq!(bn.doc_lai, 2);
    // Không đổi gì ⟹ không đọc lại tệp nào, kết quả y nguyên.
    assert_eq!(bn.quet(&root).expect("q2").recs.len(), 2);
    assert_eq!(
        bn.doc_lai, 0,
        "tệp không đổi mà vẫn đọc lại ⟹ bộ đệm vô tác dụng"
    );
    // Thêm một lượt vào A (đổi cỡ) ⟹ chỉ đọc lại A.
    let mut s = std::fs::read_to_string(&a).expect("đọc");
    s += &format!("{}\n", dong("m3", "x", 1, 0, 0, 1, "2026-11-30T02:00:00Z"));
    std::fs::write(&a, s).expect("ghi");
    assert_eq!(bn.quet(&root).expect("q3").recs.len(), 3);
    assert_eq!(bn.doc_lai, 1);
    // Xoá B ⟹ lượt của B biến mất, không bị bộ đệm giữ lại.
    std::fs::remove_file(&b).expect("xoá");
    let q4 = bn.quet(&root).expect("q4");
    let mut ids: Vec<_> = q4.recs.iter().map(|r| r.msg_id.clone()).collect();
    ids.sort();
    assert_eq!(ids, vec!["m1", "m3"]);
}

#[test]
fn tong_hop_cong_chi_ban_ghi_du_va_noi_phan_thieu() {
    use huba::usage::tong_hop;
    let mut s = String::new();
    s += &dong("m1", "opus", 10, 100, 0, 5, "2026-11-30T01:00:00Z");
    s += "\n";
    s += &dong("m2", "opus", 20, 0, 50, 5, "2026-11-30T01:30:00Z");
    s += "\n";
    // Thiếu input ⟹ đếm vào n, KHÔNG vào tổng.
    s += r#"{"type":"assistant","sessionId":"S1","cwd":"/goc/huba/rust","timestamp":"2026-11-30T01:40:00Z","message":{"id":"m3","model":"opus","usage":{"output_tokens":999}}}"#;
    s += "\n";
    let mut scan = Scan::default();
    quet_claude(Cursor::new(s), "t", &mut scan);
    let v = tong_hop(&scan, std::path::Path::new("/p"), &[], None);
    let khoi = v["khoi"].as_array().expect("khoi");
    let n: u64 = khoi.iter().map(|k| k["n"].as_u64().unwrap_or(0)).sum();
    let n_du: u64 = khoi.iter().map(|k| k["n_du"].as_u64().unwrap_or(0)).sum();
    let out: u64 = khoi.iter().map(|k| k["output"].as_u64().unwrap_or(0)).sum();
    let inp: u64 = khoi.iter().map(|k| k["input"].as_u64().unwrap_or(0)).sum();
    assert_eq!((n, n_du), (3, 2));
    assert_eq!(
        out, 10,
        "output của bản ghi thiếu (999) không được lọt vào tổng đầy đủ"
    );
    assert_eq!(inp, 30);
    assert_eq!(v["nguon"]["so_luot"], 3);
    assert_eq!(v["nguon"]["so_luot_du"], 2);
    assert_eq!(
        v["phien"]["S1"]["du_an"], "du-an",
        "dự án = thành phần đầu dưới gốc"
    );
}
