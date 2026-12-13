//! Đuôi "việc đang làm" không được NỐI thêm mỗi vòng khi số phút đổi.
//!
//! 🔴 Đo trên bản cài 13/12: nhãn ghim `[dwork]·canh-viec-1212.sh · 249 phút`
//! gặp vòng sau `doing = "canh-viec-1212.sh · 306 phút"` ⇒ chuỗi khác ⇒ nối,
//! thành `…·canh-viec-1212.sh · 249 phút·canh-viec-1212.sh · 306 phút`, và dài
//! thêm một khúc mỗi lần số phút đổi. Đây là bài kiểm khoá chiều đó.

use huba::sessions::nhan_co_duoi_viec;

const SID: &str = "ses_d9663e732ffejexYTM3I1trYIy";

#[test]
fn cung_mot_lenh_khac_so_phut_thi_thay_chu_khong_noi() {
    let cu = nhan_co_duoi_viec("[dwork]", "canh-viec-1212.sh · 249 phút", SID);
    assert_eq!(cu, "[dwork]·canh-viec-1212.sh · 249 phút");
    let moi = nhan_co_duoi_viec(&cu, "canh-viec-1212.sh · 306 phút", SID);
    assert_eq!(
        moi, "[dwork]·canh-viec-1212.sh · 306 phút",
        "đuôi cũ phải bị THAY, không nối: {moi}"
    );
}

/// Hai lần cùng `doing` ⇒ idempotent (giữ nguyên).
#[test]
fn lap_lai_cung_doing_khong_doi_gi() {
    let a = nhan_co_duoi_viec("[huba]", "grep · 2 phút", SID);
    let b = nhan_co_duoi_viec(&a, "grep · 2 phút", SID);
    assert_eq!(a, b);
}

/// Lệnh KHÁC tên thì phải nối (đuôi cũ của lệnh trước không bị ăn).
#[test]
fn lenh_khac_ten_thi_van_noi_duoi_moi() {
    let a = nhan_co_duoi_viec("[huba]", "grep · 2 phút", SID);
    let b = nhan_co_duoi_viec(&a, "cargo · 1 phút", SID);
    assert_eq!(b, "[huba]·grep · 2 phút·cargo · 1 phút");
}

/// Tên lệnh là TIỀN TỐ của tên khác (`cc` vs `cc1`) không được cắt nhầm.
#[test]
fn ten_lenh_la_tien_to_khong_cat_nham() {
    let a = nhan_co_duoi_viec("[x]", "cc1 · 3 phút", SID);
    let b = nhan_co_duoi_viec(&a, "cc · 4 phút", SID);
    assert_eq!(b, "[x]·cc1 · 3 phút·cc · 4 phút");
}
