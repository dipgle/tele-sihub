//! K6.1 — `GET /api/accounts` (dữ liệu của màn «Tài khoản & model»): đủ thứ để nhìn, KHÔNG một giá trị bí mật nào.
//!
//! Luật 4 + cách dựng phép kiểm VẮNG của `no_money_on_screen.rs`: ① giá trị bí mật là chuỗi KHÔNG trường nào khác sinh ra
//! được; ② khẳng định JSON CÓ thứ mong đợi TRƯỚC khi khẳng định nó THIẾU thứ cấm (JSON rỗng không được đọc là «sạch»);
//! ③ đối chứng: đưa chính bộ dò một chuỗi rò ⟹ nó phải bắt được.

use huba::config::ClaudeAccountCfg;
use huba::ui_accounts::{accounts_json, co_ro_bi_mat};

mod common;

const BI_MAT: &str = "sk-BI-MAT-KHONG-DUOC-LO-7f3a9c";

fn cfg_mau(tmp: &std::path::Path) -> huba::config::Config {
    let mut cfg = common::cfg_for_tests();
    let mut env = std::collections::BTreeMap::new();
    env.insert("ANTHROPIC_AUTH_TOKEN".to_string(), BI_MAT.to_string());
    cfg.claude_accounts = vec![
        ClaudeAccountCfg {
            name: "accA".into(),
            config_dir: Some(tmp.join("cfg-accA").display().to_string()),
            launch: Some("claude3".into()),
            model: Some("claude-opus-5-5".into()),
            effort: Some("high".into()),
            api_key_env: Some("KHOA_ACC_A".into()),
            extra_env: env,
            extra_args: vec![format!("--token={BI_MAT}")],
            ..Default::default()
        },
        ClaudeAccountCfg {
            name: "accB".into(),
            config_dir: Some(tmp.join("cfg-accB").display().to_string()),
            cli: Some("opencode".into()),
            locked: true,
            opencode_config: Some(
                serde_json::json!({"provider": {"x": {"options": {"apiKey": BI_MAT}}}}),
            ),
            ..Default::default()
        },
    ];
    cfg
}

#[test]
fn danh_sach_tai_khoan_du_de_nhin_khong_lo_bi_mat() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cfg = cfg_mau(tmp.path());
    let v = accounts_json(&cfg);
    let s = v.to_string();
    // ① CÓ thứ mong đợi.
    let ds = v["accounts"].as_array().expect("accounts");
    assert_eq!(ds.len(), 2);
    let a = &ds[0];
    assert_eq!(a["name"], "accA");
    assert_eq!(a["cli"], "claude");
    assert_eq!(a["model"], "claude-opus-5-5");
    assert_eq!(a["effort"], "high");
    assert_eq!(a["launch"], "claude3");
    assert_eq!(a["locked"], false);
    assert_eq!(a["api_key_env"], "KHOA_ACC_A", "TÊN biến được hiện");
    assert_eq!(
        a["extra_env_keys"][0], "ANTHROPIC_AUTH_TOKEN",
        "TÊN khoá env được hiện"
    );
    assert!(
        a["checks"]["total"].as_u64().unwrap_or(0) > 0,
        "có chẩn đoán"
    );
    assert!(
        a.get("quota").is_some(),
        "có ô hạn mức (kể cả «không đọc được»)"
    );
    assert_eq!(ds[1]["cli"], "opencode");
    assert_eq!(ds[1]["locked"], true);
    assert_eq!(ds[1]["has_opencode_config"], true);
    // ② THIẾU thứ cấm.
    assert!(
        !co_ro_bi_mat(&s, &[BI_MAT]),
        "giá trị bí mật lọt ra JSON: {s}"
    );
    assert!(
        !s.contains("--token="),
        "extra_args có thể mang bí mật ⟹ chỉ đếm, không hiện"
    );
    assert_eq!(a["extra_args_count"], 1);
}

#[test]
fn doi_chung_bo_do_bat_duoc_chuoi_ro() {
    // ③ Bộ dò phải ĐỎ được: đưa nó một JSON có chuỗi bí mật.
    let ro = serde_json::json!({"accounts": [{"extra_env": {"K": BI_MAT}}]}).to_string();
    assert!(co_ro_bi_mat(&ro, &[BI_MAT]));
}

/// 🔴 Đo 30/11: `huba ui` chụp cấu hình MỘT lần lúc khởi động ⟹ khoá/thêm tài khoản bằng `huba accounts` (hay Telegram)
/// không bao giờ hiện trên màn cho tới khi chạy lại `huba ui`. hubd nạp lại theo mtime; màn phải đọc lại mỗi lượt.
#[test]
fn moi_luot_lam_moi_doc_lai_cau_hinh() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut cfg = common::cfg_for_tests();
    cfg.claude_accounts = vec![ClaudeAccountCfg {
        name: "accA".into(),
        config_dir: Some(tmp.path().join("cfg-accA").display().to_string()),
        ..Default::default()
    }];
    cfg.config_file = tmp.path().join("huba.config.json");
    cfg.hub_home = tmp.path().to_path_buf();
    huba::config::save(&cfg).expect("ghi cấu hình");
    let v1 = huba::uiserver::produce_accounts(&cfg).expect("lượt 1");
    assert_eq!(v1["accounts"][0]["locked"], false);
    // Một cửa KHÁC (trang `huba accounts`, Telegram) khoá tài khoản ⟹ tệp đổi; `cfg` trong tay máy chủ thì KHÔNG đổi.
    huba::accounts::set_locked(&cfg, "accA", true, "test").expect("khoá");
    let v2 = huba::uiserver::produce_accounts(&cfg).expect("lượt 2");
    assert_eq!(
        v2["accounts"][0]["locked"], true,
        "màn vẫn hiện cấu hình lúc khởi động — không đọc lại tệp"
    );
}
