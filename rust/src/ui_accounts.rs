//! K6 — dữ liệu màn «Tài khoản & model» của `huba ui` (chỉ ĐỌC ở bước này).
//!
//! Cùng nguồn với trang `huba accounts` (`accounts_page.rs`): `claude_accounts_or_ambient` + `accounts::probe/checks` +
//! `quota::read`. Không chép luật chẩn đoán — chỉ đổi hình dạng sang JSON.
//!
//! 🔴 Luật 4: KHÔNG một giá trị bí mật nào ra JSON. Chỉ TÊN: `api_key_env`, khoá của `extra_env`. `extra_args` có thể
//! mang khoá (`--token=…`) ⟹ chỉ đếm. `opencode_config` có thể mang `apiKey` ⟹ chỉ «có/không».
//! Phép kiểm vắng + đối chứng: `tests/ui_accounts.rs`.

use serde_json::{json, Value};

use crate::accounts::{self, CheckState};
use crate::config::{ClaudeAccountCfg, Config};

fn trang_thai(s: &CheckState) -> &'static str {
    match s {
        CheckState::Ok => "ok",
        CheckState::Fail => "fail",
        CheckState::Unknown => "unknown",
    }
}

fn mot_tai_khoan(acc: &ClaudeAccountCfg, trong_cau_hinh: bool) -> Value {
    let quota = if acc.is_claude() {
        Some(crate::quota::read(
            &acc.name,
            Some(crate::api_key::thu_muc(acc).as_path()),
        ))
    } else {
        None
    };
    let p = accounts::probe(acc, quota.clone());
    let c = accounts::checks(acc, &p);
    let hong: Vec<Value> = c
        .iter()
        .filter(|x| !x.ok())
        .map(|x| json!({"code": x.code, "state": trang_thai(&x.state), "text": x.text, "path": x.path}))
        .collect();
    let dat = c.iter().filter(|x| x.ok()).count();
    json!({
        "name": acc.name,
        "in_config": trong_cau_hinh,
        "cli": if acc.is_opencode() { "opencode" } else if acc.is_claude() { "claude" } else { acc.cli.as_deref().unwrap_or("") },
        "config_dir": acc.config_dir,
        "launch": acc.launch,
        "locked": acc.locked,
        "model": acc.model,
        "effort": acc.effort,
        "base_url": acc.base_url,
        "env_file": acc.env_file,
        "api_key_env": acc.api_key_env,
        "extra_env_keys": acc.extra_env.keys().collect::<Vec<_>>(),
        "extra_args_count": acc.extra_args.len(),
        "has_opencode_config": acc.opencode_config.is_some(),
        "checks": {"ok": dat, "total": c.len(), "problems": hong},
        // `None` cho tài khoản không phải Claude: hạn mức kiểu Claude không áp dụng — khác «không đọc được».
        "quota": quota,
    })
}

/// JSON cho `GET /api/accounts`.
pub fn accounts_json(cfg: &Config) -> Value {
    let accs = cfg.claude_accounts_or_ambient();
    let ds: Vec<Value> = accs
        .iter()
        .map(|a| mot_tai_khoan(a, cfg.claude_accounts.iter().any(|x| x.name == a.name)))
        .collect();
    json!({ "accounts": ds })
}

/// Bộ dò rò: chuỗi JSON có chứa một trong các giá trị bí mật đã biết không. Dùng trong bài kiểm (và đối chứng của nó).
pub fn co_ro_bi_mat(json_text: &str, bi_mat: &[&str]) -> bool {
    bi_mat
        .iter()
        .any(|b| !b.is_empty() && json_text.contains(b))
}
