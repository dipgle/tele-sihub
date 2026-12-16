//! Lệnh nền ĐÃ TÁCH của phiên opencode (`setsid … &`, `nohup … &`) — nghiệm thu thật 16/12 trên acc9
//! `ses_d836fb2b`: phiên chạy `setsid nohup sleep 300 >/dev/null 2>&1 &`, cha của `sleep` thành systemd,
//! phép dò cây con của TUI không thấy ⟹ hàng vẫn 💤 (`bg_shell: false`). Mọi tiến trình công cụ của opencode
//! mang `OPENCODE_SESSION_ID=<phiên>` (TUI và `serve` thì không) ⟹ huba đọc biến này.

use huba::sessions::phien_opencode_trong_environ;

#[test]
fn doc_dung_bien_phien_trong_khoi_environ() {
    let env = b"PWD=/mnt/data/projects\0OPENCODE=1\0OPENCODE_SESSION_ID=ses_d836fb2b8fffWPQ9pCm3IyPhil\0TMPDIR=/tmp/x\0";
    assert_eq!(
        phien_opencode_trong_environ(env).as_deref(),
        Some("ses_d836fb2b8fffWPQ9pCm3IyPhil")
    );
}

/// Đối chứng ngược: tiến trình KHÔNG phải công cụ opencode (TUI, phiên Claude, tiến trình lạ) ⟹ None.
/// Tên biến chỉ là TIỀN TỐ của biến khác, hay giá trị rỗng, cũng không được khớp.
#[test]
fn khong_co_bien_thi_khong_phai_cua_phien_nao() {
    assert_eq!(
        phien_opencode_trong_environ(b"OPENCODE=1\0TMPDIR=/tmp/claude/x/ses_abc\0"),
        None
    );
    assert_eq!(
        phien_opencode_trong_environ(b"CLAUDE_CODE_SESSION_ID=29679722\0"),
        None
    );
    assert_eq!(
        phien_opencode_trong_environ(b"OPENCODE_SESSION_ID_CU=ses_x\0"),
        None
    );
    assert_eq!(
        phien_opencode_trong_environ(b"OPENCODE_SESSION_ID=\0"),
        None
    );
    assert_eq!(phien_opencode_trong_environ(b""), None);
}

/// DÂY nối nằm trong vòng dựng ảnh chụp (cần /proc thật) — khoá bằng chữ nguồn, neo ĐẦU DÒNG để dòng gán bị
/// comment hoá không khớp. Đối chứng ngược 16/12: comment dòng gán ⟹ ĐỎ.
#[test]
fn nhanh_lenh_nen_tach_gan_bg_shell() {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/sessions.rs");
    let nguon = std::fs::read_to_string(&p).expect("đọc sessions.rs");
    let re = regex::Regex::new(
        r#"(?m)^[ \t]*row\.bg_shell\s*=\s*true;\s*crate::logging::info\(\s*"opencode_lenh_nen_tach""#,
    )
    .unwrap();
    assert!(
        re.is_match(&nguon),
        "nhánh lệnh-nền-tách không gán bg_shell ⟹ danh sách hiện 💤"
    );
}
