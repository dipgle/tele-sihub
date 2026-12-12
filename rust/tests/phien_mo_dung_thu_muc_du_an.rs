//! Máy mở phiên có dự án ⟹ mở ĐÚNG thư mục dự án, để cái tên đi theo cwd.
//!
//! 🔴 Hà 12/12: *"mọi phiên mới mở đều phải nhắc tên dự án… tên nó chính là tên
//! thư mục luôn rồi"*. Trước bản vá, `start_background` ép `workspace_root`
//! (`let root = cfg.workspace_root.clone();`) — quyết định 10/08 để tránh hộp
//! tin-thư-mục. Cái giá đo được: cwd là gốc ⟹ `du_an_tu_cwd` của banner không
//! suy ra tên; opencode khai `project.worktree` = gốc ⟹ nhãn `[projects]`; luật
//! riêng của dự án không tự nạp (đo 15/09: chỉ thấy `huba/CLAUDE.md` ở dòng 27).
//!
//! Không có kênh phụ nào (env, tệp marker, đề bài giả): mở đúng thư mục là đủ.

use std::path::PathBuf;

use huba::sessions::{nhac_luat_du_an, open_root};

fn thu_muc_tam(ten: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("huba-mo-{}-{ten}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dựng được thư mục tạm");
    d
}

/// Có dự án ⟹ cwd là thư mục dự án (thư mục ấy là tên).
#[test]
fn co_du_an_thi_mo_dung_thu_muc_du_an() {
    let goc = thu_muc_tam("goc");
    let du_an = goc.join("dwork");
    std::fs::create_dir(&du_an).unwrap();
    assert_eq!(open_root(&goc, &du_an, "dwork"), du_an);
}

/// Không có dự án ⟹ vẫn ở gốc workspace: một phiên không thuộc dự án nào là
/// trạng thái có thật, không phải lỗi.
#[test]
fn khong_du_an_thi_van_o_goc() {
    let goc = thu_muc_tam("goc-2");
    let du_an = goc.join("dwork");
    std::fs::create_dir(&du_an).unwrap();
    assert_eq!(open_root(&goc, &du_an, ""), goc);
    assert_eq!(open_root(&goc, &du_an, "   "), goc);
}

/// Dự án có tên nhưng thư mục đã biến mất: KHÔNG mở ở một đường không tồn tại,
/// cũng không bịa — lùi về gốc và để chỗ khác nói ra (start_background đã bail
/// trước đó; đây là lưới cho người gọi khác).
#[test]
fn thu_muc_du_an_bien_mat_thi_lui_ve_goc() {
    let goc = thu_muc_tam("goc-3");
    let mat = goc.join("khong-co");
    assert_eq!(open_root(&goc, &mat, "khong-co"), goc);
}

/// Câu nhắc cũ nói *"phiên này mở ở gốc `~/projects`"* — từ bản vá ấy là câu
/// SAI. Một câu giải thích sai chỗ đứng còn tệ hơn không có câu nào.
#[test]
fn cau_nhac_khong_noi_sai_cho_dung() {
    let d = thu_muc_tam("co-luat");
    std::fs::write(d.join("CLAUDE.md"), "# luật\n").unwrap();
    let ra = nhac_luat_du_an("[duan] việc", &d);
    assert!(ra.contains("TRƯỚC KHI LÀM"), "mất câu nhắc: {ra}");
    assert!(
        !ra.contains("mở ở gốc"),
        "câu nhắc còn nói phiên mở ở gốc trong khi cwd là thư mục dự án: {ra}"
    );
}

/// DÂY NỐI — đường cong đúng mà không ai gọi thì không vá gì (bài học
/// `cycle_wiring.rs`). `start_background` phải dùng `open_root`, và dòng ép gốc
/// cũ phải biến mất.
#[test]
fn start_background_dung_open_root() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/sessions.rs"))
        .expect("đọc được src/sessions.rs");
    let start = src
        .find("pub fn start_background(")
        .expect("không còn `start_background` — đổi tên thì sửa bài kiểm này");
    let rest = &src[start..];
    let end = rest[1..]
        .find("\npub fn ")
        .or_else(|| rest[1..].find("\nfn "))
        .map(|i| i + 1)
        .unwrap_or(rest.len());
    let than = &rest[..end];
    assert!(
        than.contains("open_root("),
        "start_background không dùng open_root ⟹ phiên vẫn mở ở gốc, vẫn không có tên dự án"
    );
    assert!(
        !than.contains("let root = cfg.workspace_root.clone();"),
        "dòng ép gốc workspace vẫn còn — thay nó bằng open_root"
    );
}

/// Đường `--bg` cũng nhận `root` đã tính; nếu ai đó tính lại root ở giữa hàm thì
/// hai nhánh (cửa sổ · nền) lại lệch nhau. Khoá đúng DÒNG cũ — không khoá cả
/// chữ `cfg.workspace_root`, vì khối chú thích của tệp được phép nhắc tới nó.
#[test]
fn ca_ba_duong_mo_deu_dung_cung_mot_root() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/sessions.rs"))
        .expect("đọc được src/sessions.rs");
    let start = src
        .find("pub fn start_background(")
        .expect("còn start_background");
    let rest = &src[start..];
    let end = rest[1..]
        .find("\npub fn ")
        .or_else(|| rest[1..].find("\nfn "))
        .map(|i| i + 1)
        .unwrap_or(rest.len());
    let than = &rest[..end];
    assert!(
        !than.contains("let root = cfg.workspace_root"),
        "start_background tự tính root lần nữa ⟹ hai nhánh có thể lệch root"
    );
}
