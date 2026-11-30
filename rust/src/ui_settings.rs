//! K7.11–K7.13 — dữ liệu của màn «Cài đặt» trong `huba ui` và cửa sửa MỘT trường.
//!
//! Đọc: từng trường LÁ của tệp cấu hình đang chạy (trừ `claude_accounts` — màn Tài khoản & model lo), kèm kiểu, mặc định
//! trong mã, «sửa được không» và «áp dụng khi nào». Tệp cấu hình chỉ giữ TÊN biến env (luật 4) nên không có bí mật nào ở đây.
//! Ghi: đúng MỘT đường — `pipeline::set_config_field` (cùng đường với `/set` trên Telegram), sau khi so `revision`.
//!
//! `revision` = SHA-256 của BYTE tệp. Màn gửi lại revision nó đã đọc; tệp đã đổi (ai đó `/set` từ Telegram, sửa tay) ⟹ từ
//! chối, KHÔNG ghi — không ai ghi đè lên thay đổi mình chưa nhìn thấy.

use serde_json::{json, Value};

use crate::config::Config;

/// Khoá cấp một không thuộc màn này.
const BO_QUA: &[&str] = &["claude_accounts"];

/// `config::save_edited` luôn chép đè ba đường dẫn này bằng giá trị ĐANG CHẠY (đường suy ra lúc chạy không lấy từ bản đã
/// sửa) ⟹ ghi chúng qua cửa sửa-một-trường không có tác dụng. Nói ra thay vì trả «đã đặt» cho một tệp không đổi.
pub const KHONG_GHI_DUOC: &[&str] = &["db", "log_file", "notify.file"];

/// Kiểu của một giá trị, theo đúng cách `pipeline::set_config_field` đọc chữ gõ vào.
pub fn kieu(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "bool",
        Value::Number(_) => "so",
        Value::String(_) => "chu",
        Value::Array(a) if a.iter().all(Value::is_string) => "ds_chu",
        Value::Array(_) => "ds_khac",
        Value::Object(_) => "muc_rong",
        Value::Null => "chua_dat",
    }
}

/// «Áp dụng khi nào» + chỗ đọc trong mã làm căn cứ (K7.13). Suy từ CHỖ ĐỌC, không đoán: hubd nạp lại tệp cấu hình khi mtime
/// đổi ở đầu mỗi vòng (`bin/hubad.rs:410`), nên trường nào được đọc qua `cfg` trong vòng là «ngay»; trường chỉ đọc lúc khởi
/// động là «khởi động lại»; trường chỉ đọc khi mở phiên là «phiên mới». Trường không có trong bảng ⟹ «chưa đo».
pub fn ap_dung(key: &str) -> (&'static str, &'static str) {
    const BANG: &[(&str, &str, &str)] = &[
        ("poll_interval_sec", "ngay", "bin/hubad.rs:434"),
        ("call.", "ngay", "sessions.rs:7851"),
        ("auto_handover.", "ngay", "pipeline.rs:2325"),
        ("auto_run.", "ngay", "pipeline.rs:3009"),
        ("auto_unstick.", "ngay", "pipeline.rs:3644"),
        ("confirm.timeout_sec", "ngay", "confirm.rs:238"),
        ("confirm.delete_after_hours", "ngay", "telegram.rs:811"),
        ("pin_following", "ngay", "pipeline.rs:681"),
        ("tin_goc_workspace", "ngay", "accounts.rs:258"),
        ("notify.macos_notification", "ngay", "bin/hubad.rs:63"),
        ("workspace_root", "ngay", "accounts.rs:210"),
        ("project_roots", "ngay", "ui_projects.rs:20"),
        ("new_in_terminal", "phien_moi", "sessions.rs:10771"),
        ("claude_cli", "phien_moi", "sessions.rs:5613"),
        ("opencode_cli", "phien_moi", "accounts.rs:340"),
        ("confirm.enabled", "khoi_dong_lai", "telegram.rs:1604"),
        ("confirm.bot_token_env", "khoi_dong_lai", "telegram.rs:1634"),
        ("confirm.chat_id_env", "khoi_dong_lai", "telegram.rs:1635"),
        ("log_file", "khoi_dong_lai", "bin/hubad.rs:283"),
        ("db", "khoi_dong_lai", "bin/hubad.rs:350"),
        ("notify.file", "khoi_dong_lai", "bin/hubad.rs:47"),
    ];
    BANG.iter()
        .find(|(k, _, _)| {
            if k.ends_with('.') {
                key.starts_with(k)
            } else {
                key == *k
            }
        })
        .map(|(_, a, n)| (*a, *n))
        .unwrap_or(("chua_do", ""))
}

fn dong(key: &str, v: &Value, mac: Option<&Value>, trong_tep: bool) -> Value {
    let k = kieu(v);
    let (ad, nguon) = ap_dung(key);
    let ly_do = if !trong_tep {
        Some("trường chưa có trong tệp — đang dùng mặc định của mã")
    } else if KHONG_GHI_DUOC.contains(&key) {
        Some("đường dẫn suy ra lúc chạy — sửa tệp cấu hình bằng tay rồi khởi động lại hubd")
    } else if !matches!(k, "bool" | "so" | "chu" | "ds_chu") {
        Some("kiểu này chưa sửa được từ giao diện")
    } else {
        None
    };
    json!({
        "key": key,
        "muc": key.split_once('.').map(|(m, _)| m).unwrap_or(""),
        "value": v,
        "kieu": k,
        "co_mac_dinh": mac.is_some(),
        "mac_dinh": mac,
        "khac_mac_dinh": mac.is_some_and(|m| m != v),
        "trong_tep": trong_tep,
        "sua_duoc": ly_do.is_none(),
        "ly_do_khong_sua": ly_do,
        "ap_dung": ad,
        "ap_dung_nguon": nguon,
    })
}

fn di(tien_to: &str, v: &Value, mac: Option<&Value>, trong_tep: bool, out: &mut Vec<Value>) {
    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, con) in m {
                let key = if tien_to.is_empty() {
                    k.clone()
                } else {
                    format!("{tien_to}.{k}")
                };
                di(&key, con, mac.and_then(|d| d.get(k)), trong_tep, out);
            }
        }
        _ => out.push(dong(tien_to, v, mac, trong_tep)),
    }
}

/// Mọi trường lá của `root` (tệp) + trường chỉ có trong `mac_dinh` (mã) mà tệp chưa có. Thuần.
pub fn truong(root: &Value, mac_dinh: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let rong = serde_json::Map::new();
    let goc = root.as_object().unwrap_or(&rong);
    for (k, v) in goc {
        if !BO_QUA.contains(&k.as_str()) {
            di(k, v, mac_dinh.get(k), true, &mut out);
        }
    }
    // Trường mã có mà tệp chưa có (tệp viết tay, hoặc bản huba mới thêm trường): hiện ra để người xem biết nó TỒN TẠI.
    let mut chi_ma = Vec::new();
    if let Some(m) = mac_dinh.as_object() {
        for (k, v) in m {
            if !BO_QUA.contains(&k.as_str()) {
                di(k, v, Some(v), false, &mut chi_ma);
            }
        }
    }
    let da_co: std::collections::HashSet<String> = out
        .iter()
        .filter_map(|d| d["key"].as_str().map(str::to_string))
        .collect();
    // Một MỤC có trong tệp thì trường con vắng mới tính là «chỉ mã có»; so theo khoá đầy đủ.
    out.extend(
        chi_ma
            .into_iter()
            .filter(|d| d["key"].as_str().is_some_and(|k| !da_co.contains(k))),
    );
    out
}

pub fn revision(bytes: &[u8]) -> String {
    crate::sha256::hex(bytes)
}

/// Dữ liệu màn từ BYTE của tệp cấu hình. Thuần (test không cần tệp).
pub fn settings_tu_bytes(bytes: &[u8], mac_dinh: &Value) -> Result<Value, String> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("tệp cấu hình không phải JSON hợp lệ: {e}"))?;
    if !root.is_object() {
        return Err("tệp cấu hình không phải một đối tượng JSON".into());
    }
    Ok(json!({
        "revision": revision(bytes),
        "version": env!("CARGO_PKG_VERSION"),
        "truong": truong(&root, mac_dinh),
    }))
}

fn doc_tep(cfg: &Config) -> Result<Vec<u8>, String> {
    std::fs::read(&cfg.config_file)
        .map_err(|e| format!("không đọc được {}: {e}", cfg.config_file.display()))
}

/// Toàn bộ dữ liệu màn «Cài đặt».
pub fn settings_json(cfg: &Config) -> Result<Value, String> {
    let mac_dinh = serde_json::to_value(Config::default())
        .map_err(|e| format!("không dựng được mặc định: {e}"))?;
    let mut v = settings_tu_bytes(&doc_tep(cfg)?, &mac_dinh)?;
    v["tep"] = json!(cfg.config_file.display().to_string());
    Ok(v)
}

/// Vì sao một lượt sửa không được ghi.
#[derive(Debug, PartialEq, Eq)]
pub enum Loi {
    /// Tệp đã đổi từ lúc màn đọc — kèm revision HIỆN TẠI. KHÔNG ghi.
    LechRevision(String),
    /// Khoá/kiểu/giá trị bị từ chối — lời nguyên văn. KHÔNG ghi.
    TuChoi(String),
}

/// Chữ mà `set_config_field` sẽ đọc lại theo kiểu của giá trị hiện có.
fn thanh_chu(v: &Value) -> Result<String, String> {
    match v {
        Value::Bool(b) => Ok(b.to_string()),
        Value::Number(n) => Ok(n.to_string()),
        Value::String(s) => Ok(s.clone()),
        Value::Array(a) => a
            .iter()
            .map(|x| match x.as_str() {
                Some(s) if !s.contains(',') => Ok(s.trim().to_string()),
                Some(_) => Err("một mục của danh sách chứa dấu phẩy — cửa này ngăn mục bằng dấu phẩy nên không ghi đúng được".to_string()),
                None => Err("danh sách chỉ nhận chữ".to_string()),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|ds| ds.join(",")),
        _ => Err("kiểu giá trị này chưa sửa được từ giao diện".to_string()),
    }
}

/// K7.12 — sửa MỘT trường. Thứ tự: revision → khoá cấm → kiểu → `set_config_field` (validate + sao lưu + đổi tên tạm).
pub fn sua(cfg: &Config, key: &str, value: &Value, revision_da_doc: &str) -> Result<String, Loi> {
    let hien = revision(&doc_tep(cfg).map_err(Loi::TuChoi)?);
    if hien != revision_da_doc {
        return Err(Loi::LechRevision(hien));
    }
    let key = key.trim();
    let goc = key.split('.').next().unwrap_or("");
    if BO_QUA.contains(&goc) {
        return Err(Loi::TuChoi(format!(
            "'{goc}' không sửa ở màn này — dùng màn Tài khoản & model"
        )));
    }
    if KHONG_GHI_DUOC.contains(&key) {
        return Err(Loi::TuChoi(format!("'{key}' là đường dẫn suy ra lúc chạy — sửa tệp cấu hình bằng tay rồi khởi động lại hubd")));
    }
    let raw = thanh_chu(value).map_err(Loi::TuChoi)?;
    crate::pipeline::set_config_field(cfg, key, &raw, "ui").map_err(|e| Loi::TuChoi(e.to_string()))
}
