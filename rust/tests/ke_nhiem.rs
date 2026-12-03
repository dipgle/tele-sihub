//! Chuyển phiên ⟹ huba tự đóng phiên CŨ — `pipeline::ke_nhiem_buoc` (Quang 03/12 «huba tự đóng phiên cũ»).
//!
//! Đo 03/12: chuyển phiên qua `acc-mo-vai.sh` không có bước nào đóng phiên cũ; sdvi và ido-pm mỗi dự án
//! còn hai phiên sống, phiên cũ bị bỏ lại 9–15 ngày. Luật an toàn khoá ở đây: **phiên kế nhiệm chưa lên
//! thì KHÔNG BAO GIỜ đóng phiên cũ** — chuyển phiên hỏng mà đóng phiên cũ là mất cả hai.

use huba::pipeline::{
    hubd_doc_so, ke_nhiem_buoc, KeNhiemBuoc, KE_NHIEM_CHO_MOI_SEC, KE_NHIEM_CHO_RANH_SEC,
};

#[test]
fn ke_nhiem_da_len_va_cu_ranh_thi_dong() {
    assert_eq!(ke_nhiem_buoc(600, true, true, true), KeNhiemBuoc::Dong);
}

#[test]
fn ke_nhiem_chua_len_thi_khong_bao_gio_dong_cu() {
    // Kể cả phiên cũ đang rảnh, kể cả đã chờ rất lâu: không có kế nhiệm ⟹ không đóng.
    for tuoi in [
        0,
        60,
        KE_NHIEM_CHO_MOI_SEC - 1,
        KE_NHIEM_CHO_MOI_SEC,
        10 * KE_NHIEM_CHO_MOI_SEC,
    ] {
        assert_ne!(
            ke_nhiem_buoc(tuoi, true, false, true),
            KeNhiemBuoc::Dong,
            "tuổi {tuoi}s: đóng phiên cũ khi kế nhiệm CHƯA lên"
        );
    }
    assert_eq!(ke_nhiem_buoc(60, true, false, true), KeNhiemBuoc::Cho);
    assert!(matches!(
        ke_nhiem_buoc(KE_NHIEM_CHO_MOI_SEC, true, false, true),
        KeNhiemBuoc::BoCuoc(_)
    ));
}

#[test]
fn cu_dang_ban_thi_cho_roi_thoi_khong_cat_ngang() {
    assert_eq!(ke_nhiem_buoc(600, true, true, false), KeNhiemBuoc::Cho);
    assert!(matches!(
        ke_nhiem_buoc(KE_NHIEM_CHO_RANH_SEC, true, true, false),
        KeNhiemBuoc::BoCuoc(_)
    ));
}

#[test]
fn cu_da_tat_thi_roi_so() {
    for (moi, ranh) in [(true, true), (false, false)] {
        assert_eq!(ke_nhiem_buoc(5, false, moi, ranh), KeNhiemBuoc::CuDaTat);
    }
}

/// Khai chỉ được nói ✓ khi một hubd SỐNG đọc đúng sổ ấy (Ubuntu: `~/huba` ≠ `~/projects/huba`).
#[test]
fn khai_chi_khi_co_hubd_song_doc_so() {
    assert_eq!(hubd_doc_so(Some("4242\n"), |p| p == 4242), Ok(4242));
    // Ba hình dạng «không ai đọc» — mỗi cái phải là Err có lý do, không phải Ok.
    assert!(hubd_doc_so(None, |_| true).is_err());
    assert!(hubd_doc_so(Some("rác"), |_| true).is_err());
    let chet = hubd_doc_so(Some("4242"), |_| false).unwrap_err();
    assert!(chet.contains("4242"), "lý do phải nêu pid: {chet}");
}
