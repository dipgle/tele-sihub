//! GIỜ YÊN — cấu hình "không gửi từ 22h tới 7h" (Hà 12/12).
//!
//! Hai thứ phải cùng đúng, và chúng sai theo hai kiểu khác hẳn:
//! ① phép tính khung giờ (qua đêm là trường hợp THẬT, không phải ngoại lệ);
//! ② DÂY NỐI — tin TỰ ĐỘNG đi qua cửa, tin TRẢ LỜI lệnh chủ máy thì KHÔNG.
//! Một bài kiểm chỉ đo ① sẽ xanh trong khi điện thoại vẫn rung lúc 23 giờ vì
//! ai đó quên nối cửa vào chỗ gửi.

use huba::config::Config;
use huba::quiet::{duoc_gui_tu_dong, phut_tu_hhmm, trong_khung};

/// Config đọc từ chuỗi JSON — đúng đường `huba.config.json` đi.
#[test]
fn config_doc_duoc_khung_gio() {
    let c: Config = serde_json::from_str(r#"{"quiet_hours":{"tu":"22:00","den":"07:00"}}"#)
        .expect("config tối thiểu phải đọc được");
    assert_eq!(c.quiet_hours.tu, "22:00");
    assert_eq!(c.quiet_hours.den, "07:00");
    // Config CŨ không có khoá này ⟹ TẮT, không câm.
    let cu: Config = serde_json::from_str(r#"{}"#).expect("config cũ vẫn đọc được");
    assert_eq!(cu.quiet_hours.tu, "");
    assert_eq!(cu.quiet_hours.den, "");
}

#[test]
fn khung_22_07_dung_o_hai_dau_moc() {
    let (tu, den) = (phut_tu_hhmm("22:00"), phut_tu_hhmm("07:00"));
    assert!(trong_khung(22 * 60, tu, den), "22:00 là bắt đầu yên");
    assert!(trong_khung(0, tu, den));
    assert!(trong_khung(7 * 60 - 1, tu, den), "06:59 còn yên");
    assert!(!trong_khung(7 * 60, tu, den), "07:00 phải gửi lại");
    assert!(!trong_khung(12 * 60, tu, den));
}

/// Cấu hình SAI không được làm huba câm: mọi hình dạng hỏng trả `true`
/// (được gửi) chứ không phải `false` (giữ im).
#[test]
fn cau_hinh_hong_thi_khong_duoc_lam_cam() {
    let mut c = Config::default();
    c.quiet_hours.tu = "22:00".into();
    c.quiet_hours.den = "sáng".into();
    assert!(
        duoc_gui_tu_dong(&c, "thu", "xin chào", 23 * 60),
        "den hỏng ⟹ không có khung ⟹ phải gửi"
    );
    c.quiet_hours.tu = String::new();
    c.quiet_hours.den = "07:00".into();
    assert!(duoc_gui_tu_dong(&c, "thu", "xin chào", 23 * 60));
    // Và một khung ĐÚNG phải giữ được — nếu không, bài trên là phép đo mù.
    c.quiet_hours.tu = "22:00".into();
    c.quiet_hours.den = "07:00".into();
    assert!(!duoc_gui_tu_dong(&c, "thu", "xin chào", 23 * 60));
    assert!(duoc_gui_tu_dong(&c, "thu", "xin chào", 9 * 60));
}

/// DÂY NỐI ①: mọi tiếng nói TỰ ĐỘNG có mặt trong `pipeline.rs` đều đi qua cửa,
/// mỗi chỗ mang đúng tên việc (để log truy được cái gì bị giữ).
#[test]
fn moi_tin_tu_dong_di_qua_cua_gio_yen() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/pipeline.rs"))
        .expect("đọc được src/pipeline.rs");
    for viec in [
        "session_change",
        "auto_handover",
        "auto_limit",
        "ke_nhiem",
        "orphan_windows",
        "orphan_auto_close",
    ] {
        let kim = format!("\"{viec}\"");
        assert!(
            src.contains(&kim),
            "không thấy tiếng nói tự động `{viec}` đi qua quiet::duoc_gui_tu_dong"
        );
    }
    assert!(
        src.contains("crate::quiet::duoc_gui_tu_dong("),
        "pipeline.rs không gọi cửa giờ yên lần nào ⟹ điện thoại vẫn rung lúc 23 giờ"
    );
    // SỐ CHỖ GỌI là một phần của khoá: gỡ một cửa mà chuỗi `viec` vẫn còn ở dòng
    // log thì bài trên vẫn xanh — đúng phép đo mù §A16①. Thêm chỗ gọi mới (có
    // chủ ý) thì nâng số này trong cùng commit.
    let so_cua = src.matches("quiet::duoc_gui_tu_dong(").count();
    assert_eq!(
        so_cua, 8,
        "số cửa giờ yên đổi ({so_cua} ≠ 8) — hoặc ai đó gỡ mất một cửa, hoặc thêm cửa mới mà quên cập nhật"
    );
}

/// DÂY NỐI ② — chiều ngược lại, và đây là chiều dễ hỏng hơn: tin TRẢ LỜI lệnh
/// của chủ máy KHÔNG được đi qua cửa. Giữ câu trả lời của một lệnh gõ lúc 23 giờ
/// là biến điện thoại thành nút hỏng.
#[test]
fn tin_tra_loi_lenh_khong_bi_gio_yen_giu() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/pipeline.rs"))
        .expect("đọc được src/pipeline.rs");
    for ham in [
        "fn reply_in_channel(",
        "fn execute_telegram_commands(",
        "fn on_bare_start(",
    ] {
        let start = src.find(ham).unwrap_or_else(|| panic!("không còn {ham}"));
        let rest = &src[start..];
        let end = rest[1..]
            .find("\nfn ")
            .or_else(|| rest[1..].find("\npub fn "))
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        assert!(
            !rest[..end].contains("duoc_gui_tu_dong("),
            "{ham} đang bị giờ yên chặn — đó là đường trả lời lệnh của chủ máy"
        );
    }
}
