//! Trạng thái phiên OPENCODE trên Telegram phải theo kịp phiên Claude (Hà 15/12: *"Có quá nhiều chênh
//! lệch khi mở phiên cli opencode so với cli claude, trên tele không theo dõi được hết trạng thái của
//! phiên khi dùng opencode"*).
//!
//! Đo 15/12 trên kho thật: opencode ghi hết hạn mức / lỗi nhà cung cấp vào `data.error` của lượt
//! assistant — acc8 `provider.free-limit` 257 · `aborted` 7 · `provider.go-limit` 5 ·
//! `provider.invalid-output` 1; acc10 `provider.quota` 2 — và huba không đọc: phiên bị chặn hiện 💤
//! «đứng chờ» mãi, không 🚫, không gợi ý `/handover -a`. Hàng opencode cũng không có dòng tiến độ
//! (`activity`) hay mốc lượt (`status_at_ms`).
//! Fixture `opencode-loi-go-limit-acc8.json` = bản ghi thật acc8 (đã thay mã tổ chức).

use huba::keys::LimitWindow;
use huba::opencode::{doc_luot_assistant_cuoi, resets_in_min, OcLoi};
use huba::sessions::{opencode_activity, opencode_loi_vao_phien};

fn fixture(name: &str) -> String {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("đọc {}: {e}", p.display()))
}

#[test]
fn ban_ghi_that_go_limit_thanh_het_han_muc_co_dong_ho() {
    let (loi, tool) = doc_luot_assistant_cuoi(&fixture("opencode-loi-go-limit-acc8.json"));
    let loi = loi.expect("bản ghi thật mang `error`");
    assert_eq!(loi.kind, "provider.go-limit");
    assert_eq!(loi.resets_in_min, Some(9 * 60 + 32));
    assert_eq!(loi.window.as_deref(), Some("monthly"));
    assert_eq!(loi.at_ms, Some(1796523683773));
    assert_eq!(tool, None);
    // 30 phút sau lúc chặn ⟹ còn 9h02m.
    let now = loi.at_ms.unwrap() + 30 * 60_000;
    let p = opencode_loi_vao_phien(Some(&loi), now);
    assert_eq!(
        p.error, None,
        "hết hạn mức KHÔNG phải lỗi (state_of sẽ chọn `error`)"
    );
    assert!(p.limited.as_deref().is_some_and(|k| k.contains("monthly")));
    assert_eq!(p.window, LimitWindow::Longer);
    assert_eq!(p.left_min, Some(9 * 60 + 32 - 30));
}

fn loi(kind: &str, message: &str) -> OcLoi {
    OcLoi {
        kind: kind.into(),
        message: message.into(),
        ..Default::default()
    }
}

#[test]
fn het_luot_mien_phi_va_het_so_du_la_het_han_muc_khong_dong_ho() {
    for k in ["provider.free-limit", "provider.quota"] {
        let p = opencode_loi_vao_phien(Some(&loi(k, "x")), 0);
        assert!(p.limited.is_some(), "{k} phải là HẾT HẠN MỨC");
        assert_eq!(
            p.left_min, None,
            "{k}: không có đồng hồ ⟹ còn chặn tới khi nạp/đổi"
        );
        assert_eq!(p.error, None);
    }
}

#[test]
fn loi_nha_cung_cap_khac_la_loi() {
    let p = opencode_loi_vao_phien(
        Some(&loi(
            "provider.invalid-output",
            "OpenAI Chat stream ended without finish_reason",
        )),
        0,
    );
    assert!(p
        .error
        .as_deref()
        .is_some_and(|e| e.contains("finish_reason")));
    assert_eq!(p.limited, None);
}

/// Đối chứng ngược: Esc của chủ máy (`aborted`) và lượt không lỗi ⟹ không ❌, không 🚫.
#[test]
fn bam_esc_hoac_khong_loi_thi_khong_bao() {
    let p = opencode_loi_vao_phien(Some(&loi("aborted", "Step interrupted")), 0);
    assert_eq!((p.error, p.limited), (None, None));
    let p = opencode_loi_vao_phien(None, 0);
    assert_eq!((p.error, p.limited), (None, None));
    let (l, _) = doc_luot_assistant_cuoi(r#"{"time":{"created":1},"content":[],"finish":"stop"}"#);
    assert_eq!(l, None);
}

#[test]
fn cong_cu_dang_chay_va_dong_ho() {
    let data = r#"{"content":[
        {"type":"tool","name":"read","state":{"status":"completed"}},
        {"type":"tool","name":"shell","state":{"status":"running","input":{"command":"cargo test"}}}]}"#;
    let (_, tool) = doc_luot_assistant_cuoi(data);
    assert_eq!(tool.as_deref(), Some("shell"));
    assert_eq!(
        opencode_activity(Some(true), Some(1_000), tool.as_deref(), 1_000 + 192_000).as_deref(),
        Some("shell… 3m12s")
    );
    assert_eq!(
        opencode_activity(Some(true), Some(0), None, 5_000).as_deref(),
        Some("Đang làm… 0m05s")
    );
    // Rảnh / không biết / thiếu mốc ⟹ không có dòng tiến độ.
    assert_eq!(opencode_activity(Some(false), Some(0), None, 5_000), None);
    assert_eq!(opencode_activity(None, Some(0), None, 5_000), None);
    assert_eq!(opencode_activity(Some(true), None, None, 5_000), None);
}

#[test]
fn doc_resets_in() {
    assert_eq!(resets_in_min("(monthly, resets in 10h 2m). To"), Some(602));
    assert_eq!(resets_in_min("resets in 3d 4h"), Some(3 * 1440 + 240));
    assert_eq!(resets_in_min("resets in 45m."), Some(45));
    assert_eq!(resets_in_min("không có mốc"), None);
}

/// ĐO TRÊN KHO THẬT (không chạy trong gate): `HUBA_KHO_OPENCODE=<opencode.db> cargo test --offline
/// --test trang_thai_opencode do_kho_that -- --ignored --nocapture`.
#[test]
#[ignore]
fn do_kho_that() {
    let Ok(db) = std::env::var("HUBA_KHO_OPENCODE") else {
        panic!("KHÔNG ĐO ĐƯỢC: thiếu HUBA_KHO_OPENCODE");
    };
    let rows = huba::opencode::read_sessions_at(std::path::Path::new(&db)).expect("đọc kho");
    let now = chrono::Utc::now().timestamp_millis();
    let mut co_loi = 0;
    for s in rows.iter().take(30) {
        let p = opencode_loi_vao_phien(s.last_error.as_ref(), now);
        if p.error.is_some() || p.limited.is_some() {
            co_loi += 1;
            println!(
                "PHIEN {} | err={:?} | limited={:?} | left_min={:?}",
                &s.id[..12],
                p.error,
                p.limited,
                p.left_min
            );
        }
    }
    println!("MAU_SO=30 dau (tong {}) · CO_LOI={co_loi}", rows.len());
}

/// Kho thật acc8 15/12: lượt chặn `monthly` cũ ~8,5 ngày (`left_min` = -12298) — đã qua mốc mở lại thì
/// phiên KHÔNG còn bị chặn; giữ 🚫 là nói sai về một phiên gõ vào là chạy.
#[test]
fn qua_moc_mo_lai_thi_het_chan() {
    let (l, _) = doc_luot_assistant_cuoi(&fixture("opencode-loi-go-limit-acc8.json"));
    let l = l.unwrap();
    let qua = l.at_ms.unwrap() + (9 * 60 + 33) * 60_000;
    let p = opencode_loi_vao_phien(Some(&l), qua);
    assert_eq!((p.error, p.limited, p.left_min), (None, None, None));
    // Đúng phút mở lại cũng đã hết chặn; một phút trước thì còn.
    let p = opencode_loi_vao_phien(Some(&l), l.at_ms.unwrap() + (9 * 60 + 31) * 60_000);
    assert_eq!(p.left_min, Some(1));
}
