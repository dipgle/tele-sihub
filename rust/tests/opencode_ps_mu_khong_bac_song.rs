//! `ps` hỏng KHÔNG được đọc thành "mọi phiên opencode trong kho đang sống".
//!
//! Ca thật 22/12 10:03–10:09 (`ses_d6efe175` và 55 phiên cũ khác): máy tải nặng
//! (`load 506`), `Procs::read()` hỏng 2 lượt. Nhánh `opencode_liveness_blind`
//! giữ **mọi** hàng opencode đọc từ SQLite (138 hàng thay vì 9) — chúng vào sổ
//! theo dõi; lượt sau `ps` đọc được, 129 hàng biến mất ⟹ chuông báo **56 tin
//! "đã tắt hẳn"** liên tiếp về các phiên đã tắt từ lâu.
//!
//! Luật 11b: phép đo hỏng là *không đo được*, không phải "tất cả đều sống".
//! Tài khoản phải vào `blind` (sổ theo dõi giữ nguyên mốc cũ), không đưa hàng
//! giả vào ảnh chụp.
#![cfg(unix)]

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use huba::config::ClaudeAccountCfg;
use rusqlite::{params, Connection};

fn mo_kho_accx(home: &Path) {
    let dir = home.join(".opencode-accx/data/opencode");
    fs::create_dir_all(&dir).expect("tạo thư mục kho opencode");
    let db = Connection::open(dir.join("opencode.db")).expect("mở kho");
    db.execute_batch(
        "CREATE TABLE session_v2 (
            id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT NOT NULL,
            title TEXT, cost REAL NOT NULL DEFAULT 0,
            tokens_input INTEGER NOT NULL DEFAULT 0,
            tokens_output INTEGER NOT NULL DEFAULT 0,
            tokens_reasoning INTEGER NOT NULL DEFAULT 0,
            tokens_cache_read INTEGER NOT NULL DEFAULT 0,
            tokens_cache_write INTEGER NOT NULL DEFAULT 0,
            model TEXT, time_created INTEGER NOT NULL,
            time_updated INTEGER NOT NULL, time_archived INTEGER
         );
         CREATE TABLE session_message (
            id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
            type TEXT NOT NULL, seq INTEGER NOT NULL,
            time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
            data TEXT NOT NULL
         );",
    )
    .expect("dựng schema");
    for i in 0..3 {
        db.execute(
            "INSERT INTO session_v2 (id,directory,title,time_created,time_updated)
             VALUES (?1,'/Users/x/projects','phiên cũ đã tắt',1,2)",
            params![format!("ses_cu{i}")],
        )
        .expect("chèn phiên cũ");
    }
}

#[test]
fn ps_hong_khong_bien_moi_phien_cu_thanh_dang_song() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let home = tmp.path();
    std::env::set_var("HOME", home);

    // `ps` giả luôn hỏng (exit 1) — PATH chỉ còn thư mục này nên osascript/pgrep
    // cũng không spawn được (hỏng nhanh, không đụng máy thật).
    let bin = home.join("bin");
    fs::create_dir_all(&bin).expect("tạo bin");
    let fake_ps = bin.join("ps");
    fs::write(&fake_ps, "#!/bin/sh\nexit 1\n").expect("ghi ps giả");
    fs::set_permissions(&fake_ps, fs::Permissions::from_mode(0o755)).expect("chmod ps giả");
    std::env::set_var("PATH", &bin);
    let _u = huba::exec::urgent();

    let mut cfg = common::cfg_for_tests();
    cfg.workspace_root = home.join("projects");
    fs::create_dir_all(&cfg.workspace_root).expect("tạo workspace");
    cfg.hub_home = home.join("huba");
    fs::create_dir_all(&cfg.hub_home).expect("tạo hub_home");
    let acc = ClaudeAccountCfg {
        name: "accx".into(),
        cli: Some("opencode".into()),
        ..Default::default()
    };
    cfg.claude_accounts = vec![acc.clone()];
    mo_kho_accx(home);

    let snap = huba::sessions::snapshot(&cfg);
    assert!(
        snap.sessions.is_empty(),
        "ps hỏng mà ảnh chụp vẫn khoe {} hàng opencode đọc từ SQLite (gồm cả phiên tắt từ lâu) — \
         chúng sẽ vào sổ theo dõi và bị báo 'đã tắt hẳn' ở lượt sau: {:?}",
        snap.sessions.len(),
        snap.sessions
            .iter()
            .map(|s| (&s.session_id, &s.status))
            .collect::<Vec<_>>()
    );
    assert!(
        snap.blind.contains(&"accx".to_string()),
        "ps hỏng là KHÔNG ĐO ĐƯỢC — tài khoản phải vào blind để sổ theo dõi giữ nguyên \
         (không báo tắt hàng loạt), blind={:?}",
        snap.blind
    );

    // ĐỐI CHỨNG NGƯỢC: cùng kho, cùng liên kết cửa sổ, chỉ `ps` đọc được —
    // hàng opencode thật vẫn phải lên (không phải cổng luôn-rỗng).
    huba::opencode::write_binding(&acc, "ses_cu0", 123, "/dev/ttys009", None)
        .expect("ghi liên kết cửa sổ");
    fs::write(
        &fake_ps,
        "#!/bin/sh\necho '4242 1 ttys009 00:01 opencode --standalone --session ses_cu0 --prompt x'\n",
    )
    .expect("ghi ps giả đọc được");
    fs::set_permissions(&fake_ps, fs::Permissions::from_mode(0o755)).expect("chmod ps giả");
    let snap = huba::sessions::snapshot(&cfg);
    assert!(
        snap.blind.is_empty(),
        "ps đọc được mà vẫn báo mù: {:?}",
        snap.blind
    );
    assert!(
        snap.sessions
            .iter()
            .any(|s| s.session_id == "ses_cu0" && s.kind == "opencode"),
        "đối chứng ngược: phiên opencode có TUI sống phải lên danh sách, có={:?}",
        snap.sessions
            .iter()
            .map(|s| &s.session_id)
            .collect::<Vec<_>>()
    );
}
