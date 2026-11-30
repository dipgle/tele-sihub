//! K7.4 — dữ liệu của màn «Dự án» trong `huba ui`: CHỈ ĐỌC.
//!
//! Danh sách tên lấy từ ĐÚNG hàm mà `/new -s <dự án>` dùng ([`crate::pipeline::known_projects`]) và đường dẫn từ đúng hàm mở
//! phiên dùng ([`crate::config::project_dir`]) — màn không có luật riêng về «thế nào là một dự án». Thứ module này thêm là điều
//! hai hàm ấy không nói: NGĂN nào (`project_roots`) đọc được, ngăn nào không. `known_projects` bỏ qua ngăn không đọc được mà
//! không kêu — đúng cho một lệnh chat, nhưng trên màn thì «0 dự án vì không đọc được ổ» phải khác «0 dự án vì chưa có».

use serde_json::{json, Value};

use crate::config::Config;

fn ten_ngan(r: &str) -> &str {
    r.trim().trim_matches('/')
}

/// `{workspace_root, goc: [{ten, dir, doc_duoc, ly_do?}], projects: [{name, dir, dir_that, goc, claude_md, git}]}`.
pub fn projects_json(cfg: &Config) -> Value {
    let bases = crate::config::project_bases(cfg);
    let goc: Vec<Value> = cfg
        .project_roots
        .iter()
        .zip(&bases)
        .map(|(r, dir)| {
            let ten = ten_ngan(r);
            match std::fs::read_dir(dir) {
                Ok(_) => json!({ "ten": ten, "dir": dir.display().to_string(), "doc_duoc": true }),
                Err(e) => {
                    // «Không có ngăn này» là chuyện thường (máy không có `AI/`) — nói trên màn, không rung nhật ký mỗi 30 giây.
                    if e.kind() != std::io::ErrorKind::NotFound {
                        crate::logging::warn(
                            "ui_projects_root_unreadable",
                            json!({ "dir": dir.display().to_string(), "err": e.to_string() }),
                        );
                    }
                    json!({
                        "ten": ten,
                        "dir": dir.display().to_string(),
                        "doc_duoc": false,
                        "ly_do": format!("không đọc được thư mục {}: {e}", dir.display()),
                    })
                }
            }
        })
        .collect();

    let mut projects: Vec<Value> = Vec::new();
    for name in crate::pipeline::known_projects(cfg) {
        let Some(dir) = crate::config::project_dir(cfg, &name) else {
            // Hai hàm cùng đọc một cây thư mục; lệch nhau chỉ khi thư mục biến mất giữa hai lần đọc.
            crate::logging::warn("ui_projects_dir_vanished", json!({ "project": name }));
            continue;
        };
        let ngan = cfg
            .project_roots
            .iter()
            .zip(&bases)
            .find(|(_, b)| b.join(&name) == dir)
            .map(|(r, _)| ten_ngan(r).to_string());
        projects.push(json!({
            "name": name,
            "dir": dir.display().to_string(),
            // Đường THẬT (đã giải symlink): `cwd` của phiên là đường đã giải, nên màn ghép phiên ↔ dự án theo đường này.
            "dir_that": std::fs::canonicalize(&dir).ok().map(|p| p.display().to_string()),
            "goc": ngan,
            "claude_md": dir.join("CLAUDE.md").is_file(),
            "git": dir.join(".git").exists(),
        }));
    }
    json!({
        "workspace_root": cfg.workspace_root.display().to_string(),
        "goc": goc,
        "projects": projects,
    })
}
