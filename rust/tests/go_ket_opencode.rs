//! Tự gỡ kẹt ô nhập cho phiên OPENCODE giống Claude (Hà 15/12: «bật tự gỡ kẹt ô nhập cho opencode giống
//! Claude»). `auto_unstick_box` có ba chỗ chỉ hiểu màn Claude: hàng opencode không mang `box_text`;
//! `o_sau_cu_bam` (đọc lại ô sau cú Enter) không thấy ô opencode ⟹ «không có ô» ⟹ không bao giờ kết luận
//! «đã gửi»; `cau_da_vao_nhat_ky` chỉ hiểu nhãn dán `[Pasted text …` của Claude, opencode vẽ
//! `[Pasted ~5 lines]`. Màn thật: `fixtures/man-o-nhap-opencode-khoi-dan-chua-gui-20261123.txt` (ô còn khối
//! dán) và `fixtures/man-opencode-ban-hang-cho-20261214.txt` (ô trống).

use huba::pipeline::{cau_da_vao_nhat_ky, o_sau_cu_bam, OSau};

fn fixture(name: &str) -> String {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("đọc {}: {e}", p.display()))
}

fn o_cua(man: &str) -> String {
    huba::keys::opencode_input_text(man).expect("màn opencode có ô nhập")
}

#[test]
fn chu_con_trong_o_opencode_la_van_chu_ay() {
    let man = fixture("man-o-nhap-opencode-khoi-dan-chua-gui-20261123.txt");
    let o = o_cua(&man);
    assert!(o.contains("[Pasted"), "neo fixture: {o}");
    assert_eq!(o_sau_cu_bam(&o, &man), OSau::VanChuAy);
}

#[test]
fn o_opencode_trong_sau_cu_bam_la_trong() {
    let man = fixture("man-opencode-ban-hang-cho-20261214.txt");
    assert_eq!(o_sau_cu_bam("[Pasted ~5 lines]", &man), OSau::Trong);
}

/// Đối chứng ngược: ô còn chữ KHÁC chữ đã gửi (người vừa gõ bản nháp) ⟹ `ChuKhac`, không phải `Trong`.
#[test]
fn o_opencode_mang_chu_khac() {
    let man = fixture("man-o-nhap-opencode-khoi-dan-chua-gui-20261123.txt");
    assert_eq!(o_sau_cu_bam("một câu khác hẳn", &man), OSau::ChuKhac);
}

/// Nhãn dán opencode không còn chữ gốc để so ⟹ nhận bất kỳ lượt nhập mới nào KHÔNG phải của máy, cùng
/// luật với nhãn `[Pasted text` của Claude.
#[test]
fn nhan_dan_opencode_khop_luot_moi_trong_nhat_ky() {
    let luot = serde_json::json!({ "type": "user",
        "message": { "role": "user", "content": "dòng 1\ndòng 2\ndòng 3\ndòng 4\ndòng 5" } })
    .to_string();
    assert!(cau_da_vao_nhat_ky(&luot, "[Pasted ~5 lines]"));
    // Lượt của máy (thông báo liên phiên mở bằng `<`) không tính.
    let may = serde_json::json!({ "type": "user",
        "message": { "content": "<task-notification>…</task-notification>" } })
    .to_string();
    assert!(!cau_da_vao_nhat_ky(&may, "[Pasted ~5 lines]"));
}
