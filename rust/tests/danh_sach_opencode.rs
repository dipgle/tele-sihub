//! Danh sách `/session` khi có phiên OPENCODE lẫn phiên Claude (Hà 15/12: «Các trạng thái ở danh sách phiên
//! thì sao»). Hai chỗ lệch đo được: dòng đầu «📋 … · đều tự duyệt» bỏ qua hàng không khai chế độ quyền
//! (opencode không có chế độ kiểu Claude) nên nói «đều tự duyệt» về cả phiên opencode; và hàng opencode
//! có lệnh nền còn chạy sau lượt (129 dòng `opencode_tool_song_sau_luot`) hiện 💤 thay vì 🌀.

use huba::pipeline::session_list_text;
use huba::sessions::LiveSession;

fn hang(id: &str, acc: &str, mode: Option<&str>) -> LiveSession {
    LiveSession {
        session_id: id.into(),
        account: acc.into(),
        name: id.into(),
        host: "terminal".into(),
        tty: "pts/9".into(),
        permission_mode: mode.map(str::to_string),
        ..Default::default()
    }
}

#[test]
fn dong_dau_khong_noi_deu_tu_duyet_khi_co_hang_khong_khai() {
    let ds = [
        hang("a294b1cc-0000-0000-0000-000000000001", "acc6", Some("auto")),
        hang("ses_d8b8a9dbbfff93zPKHl5CLDkmP", "acc9", None),
    ];
    let chu = session_list_text(&ds, "", 0);
    let dau = chu.lines().next().unwrap_or_default();
    assert!(
        !dau.contains("đều"),
        "dòng đầu nói sai về hàng opencode: {dau}"
    );
    // Hàng Claude vẫn mang chế độ của nó ngay trên dòng.
    assert!(chu.contains("tự duyệt"), "{chu}");
}

/// Đối chứng ngược: mọi hàng cùng khai `auto` ⟹ vẫn gom thành «đều tự duyệt» như cũ.
#[test]
fn moi_hang_cung_khai_thi_van_gom() {
    let ds = [
        hang("a294b1cc-0000-0000-0000-000000000001", "acc6", Some("auto")),
        hang("b294b1cc-0000-0000-0000-000000000002", "acc3", Some("auto")),
    ];
    let chu = session_list_text(&ds, "", 0);
    assert!(
        chu.lines()
            .next()
            .unwrap_or_default()
            .contains("đều tự duyệt"),
        "{chu}"
    );
}

/// Hàng opencode mang `bg_shell` ⟹ 🌀 «lệnh nền còn chạy», không phải 💤.
#[test]
fn hang_opencode_lenh_nen_la_trang_lenh_nen() {
    let mut s = hang("ses_d8b8a9dbbfff93zPKHl5CLDkmP", "acc9", None);
    s.kind = "opencode".into();
    s.bg_shell = true;
    assert_eq!(huba::sessions::state_of(&s).0, huba::sessions::ST_BG);
}

/// Bài trên chỉ khoá `state_of`; DÂY nối nằm trong vòng dựng ảnh chụp (cần cây tiến trình thật). Khoá
/// bằng chữ nguồn, cùng kiểu `pin_rebuild::every_rebuild_path_is_wired`: nhánh «con sống sau lượt» phải
/// gán `row.bg_shell = true` ngay trước dòng log của nó — neo ĐẦU DÒNG, để dòng gán bị comment hoá không khớp.
/// Đối chứng ngược (15/12): xoá hoặc comment dòng gán ⟹ ĐỎ.
#[test]
fn nhanh_con_song_sau_luot_gan_bg_shell() {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/sessions.rs");
    let nguon = std::fs::read_to_string(&p).expect("đọc sessions.rs");
    assert!(
        nguon.contains("\"opencode_tool_song_sau_luot\""),
        "neo: mất dòng log của nhánh"
    );
    let re = regex::Regex::new(
        r#"(?m)^[ \t]*row\.bg_shell\s*=\s*true;\s*crate::logging::info\(\s*"opencode_tool_song_sau_luot""#,
    )
    .unwrap();
    assert!(
        re.is_match(&nguon),
        "nhánh con-sống-sau-lượt không gán bg_shell ⟹ danh sách hiện 💤"
    );
}
