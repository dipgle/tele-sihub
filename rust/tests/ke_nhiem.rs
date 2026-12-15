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

// ── Chỉ CÙNG CÂY/LÀN mới là kế nhiệm (dwork/review 15/12 05:17Z) ──────────────────────────────────────────────────────
//
// `phien.sh vai dev-ddrive … --ep` mở làn KHÁC; `acc-mo-vai.sh` khai `huba ke-nhiem --tty pts/8`
// cho MỌI lần mở pane ⇒ sổ ghi `review → pts/8`. Phiên review phải SỐNG.

use huba::pipeline::{cung_cay_lan, ke_nhiem_bo_cuoc_vi_cay_lan, CungCayLan, KE_NHIEM_CHO_RO_SEC};

#[test]
fn khac_lan_la_dong_nghiep_khong_phai_ke_nhiem() {
    // Ca thật: dwork/review (cũ) vs dwork/ddrive (mới — cùng cây `dwork`, KHÁC làn).
    let p = cung_cay_lan("review", "dwork", "ddrive", "dwork");
    assert!(
        matches!(&p, CungCayLan::Khac(w) if w.contains("làn")),
        "phải là Khác làn, nhận: {p:?}"
    );
    let why = ke_nhiem_bo_cuoc_vi_cay_lan(&p, 0).expect("Khác làn ⇒ bỏ cuộc NGAY, không chờ");
    assert!(why.contains("ddrive") && why.contains("review"), "{why}");

    // Cùng làn ⇒ Cung (kế nhiệm thật).
    assert_eq!(
        cung_cay_lan("review", "dwork", "review", "dwork"),
        CungCayLan::Cung
    );
    // Khác cây ⇒ Khác (khi hai làn rỗng/không khai).
    assert!(matches!(
        cung_cay_lan("", "dwork", "", "sbtc"),
        CungCayLan::Khac(w) if w.contains("cây")
    ));
}

#[test]
fn khong_khai_lan_la_chua_ro_khong_phai_khac() {
    // Luật 11b: thiếu dữ liệu ≠ «khác». Chờ tới trần rồi mới thôi (và KHÔNG đóng phiên cũ).
    let p = cung_cay_lan("review", "dwork", "", "");
    assert!(matches!(&p, CungCayLan::ChuaRo(_)), "{p:?}");
    assert_eq!(ke_nhiem_bo_cuoc_vi_cay_lan(&p, 0), None);
    assert!(ke_nhiem_bo_cuoc_vi_cay_lan(&p, KE_NHIEM_CHO_RO_SEC - 1).is_none());
    assert!(ke_nhiem_bo_cuoc_vi_cay_lan(&p, KE_NHIEM_CHO_RO_SEC).is_some());
    // Cả hai bên đều chưa khai gì ⇒ không có bằng chứng khác ⇒ giữ cách cũ (Cung).
    assert_eq!(cung_cay_lan("", "", "", ""), CungCayLan::Cung);
    // Viết khác dạng (hoa/thừa khoảng) vẫn là cùng một làn.
    assert_eq!(
        cung_cay_lan(" review ", "dwork", "REVIEW", "Dwork"),
        CungCayLan::Cung
    );
}

use huba::pipeline::{ke_nhiem_cu_ranh, KE_NHIEM_CU_RANH_SEC};

/// Ca 15/12 (phiên huba opencode `ses_d92d89c3` → pts/13): phiên opencode KHÔNG có nhật ký `.jsonl` của
/// Claude ⟹ `transcript_idle_seconds` = `None` ⟹ luật cũ đọc «không bao giờ rảnh», sổ kế nhiệm chờ 24 giờ
/// rồi bỏ cuộc. Thiếu nhật ký thì đo bằng mốc hoạt động cuối của chính hàng (`last_activity` — opencode:
/// `session_v2.time_updated`, ghi theo từng token nên đứng im nghĩa là thật sự thôi làm).
#[test]
fn phien_khong_co_nhat_ky_claude_ranh_theo_moc_hoat_dong_cuoi() {
    assert!(ke_nhiem_cu_ranh(
        false,
        false,
        None,
        Some(KE_NHIEM_CU_RANH_SEC + 60)
    ));
    // Vừa hoạt động / đang làm / đang hỏi ⟹ CHƯA rảnh.
    assert!(!ke_nhiem_cu_ranh(
        false,
        false,
        None,
        Some(KE_NHIEM_CU_RANH_SEC - 1)
    ));
    assert!(!ke_nhiem_cu_ranh(true, false, None, Some(3600)));
    assert!(!ke_nhiem_cu_ranh(false, true, None, Some(3600)));
    // Không đo được gì ⟹ không phải rảnh.
    assert!(!ke_nhiem_cu_ranh(false, false, None, None));
}

/// Có nhật ký thì nhật ký THẮNG: Claude ghi nhật ký giữa lượt, `last_activity` có thể là mốc sổ cũ hơn.
#[test]
fn co_nhat_ky_claude_thi_nhat_ky_thang() {
    assert!(!ke_nhiem_cu_ranh(false, false, Some(10), Some(3600)));
    assert!(ke_nhiem_cu_ranh(
        false,
        false,
        Some(KE_NHIEM_CU_RANH_SEC),
        Some(5)
    ));
}
