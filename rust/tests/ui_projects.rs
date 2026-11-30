//! K7.4 — `GET /api/projects` (dữ liệu của màn «Dự án»): CHỈ ĐỌC.
//!
//! Tên dự án phải là ĐÚNG tập `/new -s <dự án>` nhận (`pipeline::known_projects`) và đường dẫn là đúng chỗ phiên sẽ mở
//! (`config::project_dir`). Thứ bài này canh thêm: ngăn (`project_roots`) không đọc được phải được NÓI RA — «0 dự án vì không
//! đọc được» khác «0 dự án vì chưa có».

use std::collections::BTreeMap;
use std::path::Path;

use huba::localserver::Req;
use huba::ui_projects::projects_json;
use huba::uiserver::{handle, UiState, COOKIE};
use serde_json::{json, Value};

mod common;

fn thu_muc(p: &Path) {
    std::fs::create_dir_all(p).expect("tạo thư mục mẫu");
}
fn tep(p: &Path) {
    if let Some(d) = p.parent() {
        thu_muc(d);
    }
    std::fs::write(p, "x").expect("tạo tệp mẫu");
}

fn cfg_tren(root: &Path, roots: &[&str]) -> huba::config::Config {
    let mut cfg = common::cfg_for_tests();
    cfg.workspace_root = root.to_path_buf();
    cfg.project_roots = roots.iter().map(|s| s.to_string()).collect();
    cfg
}

fn ten(v: &Value) -> Vec<String> {
    v["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .map(|p| p["name"].as_str().unwrap_or("").to_string())
        .collect()
}

#[test]
fn danh_sach_du_an_dung_tap_new_nhan_va_dung_cho_mo_phien() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    tep(&r.join("alpha/CLAUDE.md"));
    thu_muc(&r.join("beta/.git"));
    thu_muc(&r.join("logs")); // không dấu hiệu nào ⟹ không phải dự án
    tep(&r.join(".an/CLAUDE.md")); // tên bắt đầu bằng dấu chấm ⟹ không lên
    tep(&r.join("AI/gamma/package.json"));
    tep(&r.join("AI/alpha/CLAUDE.md")); // trùng tên: bản ở GỐC thắng (đúng thứ tự `project_dir`)
    let cfg = cfg_tren(r, &["", "AI"]);

    let v = projects_json(&cfg);
    // `AI` là NGĂN (không dấu hiệu nào) nên tự nó không phải dự án; `logs` và `.an` cũng không lên.
    assert_eq!(ten(&v), vec!["alpha", "beta", "gamma"]);
    // Cùng tập với cửa `/new` — không phải một danh sách màn tự nghĩ ra.
    assert_eq!(ten(&v), huba::pipeline::known_projects(&cfg));

    let p = |n: &str| {
        v["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == n)
            .cloned()
            .expect("có dự án")
    };
    assert_eq!(
        p("alpha")["dir"],
        r.join("alpha").display().to_string(),
        "trùng tên ⟹ bản ở gốc"
    );
    assert_eq!(p("alpha")["goc"], "");
    assert_eq!(p("alpha")["claude_md"], true);
    assert_eq!(p("alpha")["git"], false);
    assert_eq!(
        p("beta")["claude_md"],
        false,
        "có .git nhưng CHƯA có CLAUDE.md"
    );
    assert_eq!(p("beta")["git"], true);
    assert_eq!(p("gamma")["goc"], "AI");
    assert_eq!(p("gamma")["dir"], r.join("AI/gamma").display().to_string());
    assert_eq!(
        p("gamma")["dir"],
        huba::config::project_dir(&cfg, "gamma")
            .unwrap()
            .display()
            .to_string(),
        "đúng chỗ phiên sẽ mở"
    );

    let goc = v["goc"].as_array().expect("goc");
    assert_eq!(goc.len(), 2);
    assert!(goc.iter().all(|g| g["doc_duoc"] == true), "{goc:?}");
    assert_eq!(v["workspace_root"], r.display().to_string());
}

#[test]
fn ngan_khong_doc_duoc_duoc_noi_ra_va_khong_keo_ngan_khac() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    tep(&r.join("alpha/CLAUDE.md"));
    let cfg = cfg_tren(r, &["", "khong-co-ngan-nay"]);
    let v = projects_json(&cfg);
    assert_eq!(ten(&v), vec!["alpha"], "ngăn đọc được vẫn lên đủ");
    let goc = v["goc"].as_array().unwrap();
    assert_eq!(goc[0]["doc_duoc"], true);
    assert_eq!(goc[1]["ten"], "khong-co-ngan-nay");
    assert_eq!(goc[1]["doc_duoc"], false);
    assert!(
        goc[1]["ly_do"]
            .as_str()
            .unwrap_or("")
            .contains("khong-co-ngan-nay"),
        "lý do phải nêu thư mục: {goc:?}"
    );
}

#[test]
fn goc_workspace_mat_la_chua_doc_duoc_khong_phai_khong_co_du_an() {
    let d = tempfile::tempdir().unwrap();
    let cfg = cfg_tren(&d.path().join("o-dia-chua-gan"), &["", "AI"]);
    let v = projects_json(&cfg);
    assert_eq!(ten(&v), Vec::<String>::new());
    let goc = v["goc"].as_array().unwrap();
    assert_eq!(goc.len(), 2);
    assert!(
        goc.iter().all(|g| g["doc_duoc"] == false),
        "mọi ngăn đều KHÔNG đọc được ⟹ màn phải nói «chưa đọc được», không phải «0 dự án»: {goc:?}"
    );
}

#[cfg(unix)]
#[test]
fn du_an_la_symlink_co_duong_that_de_ghep_voi_cwd_cua_phien() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path().join("ws");
    thu_muc(&r);
    let that = d.path().join("o-khac/du-an-that");
    tep(&that.join("CLAUDE.md"));
    std::os::unix::fs::symlink(&that, r.join("lien-ket")).expect("tạo symlink");
    let cfg = cfg_tren(&r, &[""]);
    let v = projects_json(&cfg);
    assert_eq!(ten(&v), vec!["lien-ket"]);
    let p = &v["projects"][0];
    assert_eq!(p["dir"], r.join("lien-ket").display().to_string());
    assert_eq!(
        p["dir_that"],
        std::fs::canonicalize(&that).unwrap().display().to_string(),
        "đường THẬT (đã giải symlink) — cwd của phiên là đường này"
    );
}

// ── cửa HTTP ───────────────────────────────────────────────────────────────

const PORT: u16 = 45877;

fn get(s: &UiState, target: &str, co_cookie: bool) -> (u16, Value) {
    let mut h = BTreeMap::new();
    h.insert("host".to_string(), format!("127.0.0.1:{PORT}"));
    if co_cookie {
        h.insert("cookie".to_string(), format!("{COOKIE}={}", s.session()));
    }
    let r = handle(
        s,
        &Req {
            method: "GET".into(),
            target: target.into(),
            headers: h,
            body: Vec::new(),
        },
    );
    let txt = String::from_utf8_lossy(&r.body).to_string();
    (r.status, serde_json::from_str(&txt).unwrap_or(Value::Null))
}

#[test]
fn api_projects_can_cookie_va_loi_thi_giu_ban_cu() {
    let d = tempfile::tempdir().unwrap();
    let ui = d.path().join("ui");
    thu_muc(&ui);
    std::fs::write(ui.join("index.html"), "x").unwrap();
    let s = UiState::new(PORT, ui);

    assert_eq!(get(&s, "/api/projects", false).0, 401);
    let (st, v) = get(&s, "/api/projects", true);
    assert_eq!(st, 200);
    assert_eq!(v["loading"], true);
    assert!(v["data"].is_null());

    s.put_projects(Ok(json!({ "projects": [{ "name": "alpha" }] })), 10);
    let (_, v) = get(&s, "/api/projects", true);
    assert_eq!(v["data"]["projects"][0]["name"], "alpha");

    s.put_projects(Err("đọc hỏng thử".into()), 20);
    let (_, v) = get(&s, "/api/projects", true);
    assert_eq!(v["error"], "đọc hỏng thử");
    assert_eq!(v["data"]["projects"][0]["name"], "alpha", "lỗi GIỮ bản cũ");
    assert_eq!(v["ok_at_ms"], 10);
}
