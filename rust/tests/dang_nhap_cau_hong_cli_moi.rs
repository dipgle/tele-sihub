//! Ca 16/12/2026 (acc3, CLI 2.1.332): ba lượt `/accounts acc3 -l <mã>` đều HỎNG, nhưng
//! nhật ký ghi `"ket":"Xong"` cả ba — CLI mới không còn nói `Login failed …` mà nói
//! `Couldn't log in: …`, trong khi `ket_cuc` chỉ nhận ra hỏng qua ba chữ
//! fail / invalid / error. Nhánh `Xong` còn đo lại danh tính từ sổ CŨ và báo «khớp».
//!
//! Chữ dưới đây là NGUYÊN VĂN cột `cli` của `account_login_code_sent` trong
//! `logs/huba.log` (04:20:18Z, 04:47:58Z, 04:52:09Z) — chỉ phần mã OAuth thay bằng chuỗi
//! giả. Luật mới: CLI đã thoát mà KHÔNG nói thành công ⟹ Hỏng (fail-closed); câu thành
//! công mà lẫn dấu hỏng cũng ⟹ Hỏng.

use huba::account_login::{ket_cuc, Ket};

const KHONG_NHAN: &str = "MAGIA#MAGIA · Signing in… · Couldn't log in: That code wasn't accepted. \
It may be incomplete, expired, already used, or…";
const MANG_HONG: &str =
    "MAGIA#MAGIA · Signing in… · Couldn't log in: connect ECONNREFUSED 2607:6bc0::10:443";

#[test]
fn cau_couldnt_log_in_cua_cli_moi_la_hong() {
    assert_eq!(ket_cuc(KHONG_NHAN, false), Ket::Hong(KHONG_NHAN.into()));
    assert_eq!(ket_cuc(MANG_HONG, false), Ket::Hong(MANG_HONG.into()));
}

#[test]
fn cli_thoat_ma_khong_noi_thanh_cong_la_hong_khong_phai_xong() {
    // Câu lạ (CLI đổi chữ lần nữa) hoặc thoát im lặng: KHÔNG được chấm là Xong.
    assert!(matches!(ket_cuc("", false), Ket::Hong(_)));
    assert!(matches!(
        ket_cuc("Signing in… · Something odd", false),
        Ket::Hong(_)
    ));
}

#[test]
fn goi_y_hong_noi_mang_va_tuoi_cua_so_chi_khi_co() {
    use huba::account_login::{goi_y_hong, LOGIN_STALE_MS};
    // Lượt 3 (3 phút, lỗi mạng): nói mạng, KHÔNG nói hết hạn.
    let g = goi_y_hong(MANG_HONG, 3 * 60_000);
    assert!(g.contains("MẠNG") && !g.contains("phút trước"), "{g}");
    // Lượt 1 (30 phút, mã bị từ chối): nói tuổi, KHÔNG nói mạng.
    let g = goi_y_hong(KHONG_NHAN, 30 * 60_000);
    assert!(g.contains("30 phút trước") && !g.contains("MẠNG"), "{g}");
    // Đối chứng: lỗi lạ, cửa sổ mới ⟹ không thêm gì.
    assert_eq!(goi_y_hong(KHONG_NHAN, LOGIN_STALE_MS - 1), "");
}

#[test]
fn luot_hong_qua_han_tu_mo_luot_moi_theo_so_do_nhat_ky() {
    use huba::account_login::mo_luot_moi_khi_hong;
    // Thành công thật: 1,3 phút (08/12) ⟹ không mở lại.
    assert!(!mo_luot_moi_khi_hong(78_000));
    // Bị từ chối thật: 27 · 30 phút (16/12), 116 phút (19/12) ⟹ mở lượt mới.
    for phut in [27, 30, 116] {
        assert!(mo_luot_moi_khi_hong(phut * 60_000), "{phut} phút");
    }
}

/// `finish` phải GỌI mở lượt mới trong nhánh Hỏng — đọc mã nguồn vì nhánh ấy cần cửa sổ
/// Terminal thật (cùng cách `account_identity.rs` khoá nhánh Xong).
#[test]
fn nhanh_hong_cua_finish_goi_start_khi_qua_han() -> Result<(), String> {
    let src = include_str!("../src/account_login.rs");
    let fin = &src[src.find("pub fn finish(").ok_or("mất finish")?..];
    let hong = &fin[fin.find("Ket::Hong(t) =>").ok_or("mất nhánh Hong")?..];
    let hong = &hong[..hong.find("Ket::Xong(t) =>").ok_or("mất nhánh Xong")?];
    assert!(hong.contains("mo_luot_moi_khi_hong(tuoi)"), "{hong}");
    assert!(hong.contains("start(cfg, db, name)"), "{hong}");
    Ok(())
}

#[test]
fn thanh_cong_van_la_xong_ca_hai_dang_cau() {
    // Đối chứng ngược: hai câu thành công THẬT trong nhật ký (13/11 và 08/12).
    let a = "Login successful.";
    let b = "MAGIA#MAGIA · Signing in… · Login successful.";
    assert_eq!(ket_cuc(a, false), Ket::Xong(a.into()));
    assert_eq!(ket_cuc(b, false), Ket::Xong(b.into()));
}
