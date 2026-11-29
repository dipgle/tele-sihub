//! K6.4 — đổi model / effort của MỘT tài khoản: `accounts::doi_model_effort` (cửa dùng chung cho `huba ui`; cùng đường lưu
//! với trang `huba accounts`: cấu hình trước — nguồn sự thật — rồi `settings.json` của tài khoản).
//!
//! Khoá: mức effort sai bị từ chối và nói đủ các mức (Claude ≠ opencode) · model có khoảng trắng / ký tự điều khiển bị từ chối
//! · ô model trống = «mặc định của CLI» (`None`), không phải chuỗi rỗng · tài khoản mặc định (không nằm trong cấu hình) không
//! sửa được · lượt hợp lệ đổi ĐÚNG hai trường, mọi trường khác giữ nguyên.

use huba::accounts::doi_model_effort;
use huba::config::{self, ClaudeAccountCfg, Config};

mod common;

fn cfg(tmp: &std::path::Path) -> Config {
    let mut c = common::cfg_for_tests();
    c.claude_accounts = vec![
        ClaudeAccountCfg {
            name: "accA".into(),
            config_dir: Some(tmp.join("cfg-accA").display().to_string()),
            launch: Some("claude3".into()),
            model: Some("cu".into()),
            effort: Some("high".into()),
            ..Default::default()
        },
        ClaudeAccountCfg {
            name: "accO".into(),
            config_dir: Some(tmp.join("cfg-accO").display().to_string()),
            cli: Some("opencode".into()),
            ..Default::default()
        },
    ];
    c.config_file = tmp.join("huba.config.json");
    c.hub_home = tmp.to_path_buf();
    config::save(&c).expect("ghi cấu hình");
    c
}

fn hang(c: &Config, ten: &str) -> ClaudeAccountCfg {
    config::load(Some(&c.config_file))
        .expect("nạp")
        .claude_accounts
        .into_iter()
        .find(|a| a.name == ten)
        .expect("có hàng")
}

#[test]
fn doi_dung_hai_truong_giu_nguyen_phan_con_lai() {
    let tmp = tempfile::tempdir().unwrap();
    let c = cfg(tmp.path());
    let truoc = hang(&c, "accA");
    let msg =
        doi_model_effort(&c, "accA", Some("claude-opus-5-5"), Some("xhigh"), "test").expect("đổi");
    assert!(msg.contains("accA"), "{msg}");
    let sau = hang(&c, "accA");
    assert_eq!(sau.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(sau.effort.as_deref(), Some("xhigh"));
    let mut so = sau.clone();
    so.model = truoc.model.clone();
    so.effort = truoc.effort.clone();
    assert_eq!(
        serde_json::to_value(&so).unwrap(),
        serde_json::to_value(&truoc).unwrap(),
        "chỉ được đổi model + effort"
    );
}

#[test]
fn o_model_trong_la_mac_dinh_cua_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let c = cfg(tmp.path());
    doi_model_effort(&c, "accA", Some("   "), None, "test").expect("đổi");
    let sau = hang(&c, "accA");
    assert_eq!(
        sau.model, None,
        "trống ⟹ None (mặc định của CLI), không phải chuỗi rỗng"
    );
    assert_eq!(sau.effort, None);
}

#[test]
fn tu_choi_dau_vao_sai_va_khong_ghi_gi() {
    let tmp = tempfile::tempdir().unwrap();
    let c = cfg(tmp.path());
    let goc = std::fs::read(&c.config_file).unwrap();
    let e = doi_model_effort(&c, "accA", Some("m"), Some("cuc-manh"), "test").unwrap_err();
    assert!(e.contains("xhigh"), "phải nói đủ các mức Claude: {e}");
    let e = doi_model_effort(&c, "accO", Some("openai/gpt-x"), Some("xhigh"), "test").unwrap_err();
    assert!(e.contains("default"), "opencode có bộ mức RIÊNG: {e}");
    let e = doi_model_effort(&c, "accA", Some("claude opus"), None, "test").unwrap_err();
    assert!(e.contains("model"), "{e}");
    let e = doi_model_effort(&c, "accA", Some("m\u{7}x"), None, "test").unwrap_err();
    assert!(e.contains("model"), "{e}");
    let e = doi_model_effort(&c, "khong-co", Some("m"), None, "test").unwrap_err();
    assert!(e.contains("không có tài khoản"), "{e}");
    assert_eq!(
        std::fs::read(&c.config_file).unwrap(),
        goc,
        "từ chối mà vẫn ghi tệp"
    );
}

#[test]
fn opencode_nhan_muc_cua_opencode() {
    let tmp = tempfile::tempdir().unwrap();
    let c = cfg(tmp.path());
    doi_model_effort(&c, "accO", Some("openai/gpt-x"), Some("high"), "test").expect("đổi");
    let sau = hang(&c, "accO");
    assert_eq!(sau.model.as_deref(), Some("openai/gpt-x"));
    assert_eq!(sau.effort.as_deref(), Some("high"));
}
