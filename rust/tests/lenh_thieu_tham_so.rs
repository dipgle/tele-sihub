//! Quang 13/11 gõ trần `/type` trên bot Ubuntu ⟹ huba đáp "Chưa hiểu lệnh này" —
//! sai nghĩa: lệnh có thật, chỉ thiếu chữ.
use huba::commands::thieu_tham_so;

#[test]
fn type_tran_noi_dung_thu_thieu() {
    let c = thieu_tham_so("/type").expect("phải nhận ra /type thiếu chữ");
    assert!(c.starts_with("/type cần kèm <chữ>"), "{c}");
    // Bí danh và đuôi @tên_bot cũng vậy.
    assert!(thieu_tham_so("/go").is_some());
    assert!(thieu_tham_so("/type@ai_hubha_bot").is_some());
    assert!(thieu_tham_so("  /TYPE  ").is_some());
}

#[test]
fn khong_dung_ca_khac() {
    // Có chữ ⟹ không phải ca thiếu.
    assert!(thieu_tham_so("/type xin chào").is_none());
    // Lệnh không bắt buộc tham số.
    assert!(thieu_tham_so("/shot").is_none());
    assert!(thieu_tham_so("/session").is_none());
    // Lệnh không có ⟹ vẫn là "chưa hiểu", không bịa cú pháp.
    assert!(thieu_tham_so("/sesion").is_none());
    assert!(thieu_tham_so("type").is_none());
}

/// Hà 17/12 (nghiệm thu hàng chờ acc9): Telegram gửi đúng `/runin d832e178` (thiếu dòng lệnh) — hai lần,
/// huba đáp «Chưa hiểu lệnh này — gõ /help» vì `/runin` là `Arg::Custom`, không phải `RestRequired`.
/// Lệnh BIẾT TÊN mà bộ đọc từ chối ⟹ nói đúng cách dùng của nó.
#[test]
fn lenh_custom_thieu_phan_sau_thi_noi_cach_dung() {
    let c = thieu_tham_so("/runin d832e178").expect("/runin thiếu dòng lệnh phải được nhận ra");
    assert!(c.starts_with("/runin cần kèm"), "{c}");
    assert!(c.contains("<dòng lệnh>"), "{c}");
    assert!(thieu_tham_so("/runin").is_some());
    assert!(thieu_tham_so("/runin@ai_hubha_bot d832e178").is_some());
}

/// Đối chứng ngược: dòng `/runin` ĐỦ thì bộ đọc nhận ⟹ không phải «thiếu tham số».
#[test]
fn lenh_custom_du_tham_so_thi_khong_bi_bat() {
    assert!(thieu_tham_so("/runin d832e178 echo xin-chao").is_none());
}
