//! «N subagent» cho phiên OPENCODE (Hà 15/12: «Các trạng thái ở danh sách phiên thì sao»). opencode chạy tác tử
//! con thành một phiên RIÊNG trong `session_v2` (`parent_id` = phiên mẹ, agent `general`); huba lọc phiên con
//! khỏi danh sách nhưng không đếm ⟹ dòng phiên mẹ không bao giờ nói «1 subagent» như hàng Claude. Đo kho thật
//! acc8: 2 phiên con, một phiên bận 809 s (time_busy 1795418876453 → time_idle 1795419685559).

use rusqlite::Connection;

fn kho(dir: &std::path::Path) -> std::path::PathBuf {
    let db = dir.join("opencode.db");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE TABLE session_v2 (
            id TEXT PRIMARY KEY, project_id TEXT NOT NULL DEFAULT '',
            workspace_id TEXT, parent_id TEXT, fork_session_id TEXT,
            slug TEXT NOT NULL DEFAULT '', directory TEXT NOT NULL,
            path TEXT, title TEXT, version TEXT NOT NULL DEFAULT '',
            cost REAL DEFAULT 0 NOT NULL,
            tokens_input INTEGER DEFAULT 0 NOT NULL,
            tokens_output INTEGER DEFAULT 0 NOT NULL,
            tokens_reasoning INTEGER DEFAULT 0 NOT NULL,
            tokens_cache_read INTEGER DEFAULT 0 NOT NULL,
            tokens_cache_write INTEGER DEFAULT 0 NOT NULL,
            model TEXT, agent TEXT, time_busy INTEGER, time_idle INTEGER,
            time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, time_archived INTEGER
        );
        INSERT INTO session_v2 (id,parent_id,directory,title,agent,time_busy,time_idle,time_created,time_updated) VALUES
          ('ses_me',  NULL,     '/x/projects','Phiên mẹ',      'build',  9000, 1000, 1000, 9000),
          ('ses_con1','ses_me', '/x/projects','con đang chạy', 'general',8000, 2000, 2000, 8000),
          ('ses_con2','ses_me', '/x/projects','con đang chạy', 'general',8500, NULL, 2000, 8500),
          ('ses_con3','ses_me', '/x/projects','con đã xong',   'general',3000, 4000, 2000, 4000),
          ('ses_le',  NULL,     '/x/projects','Phiên lẻ',      'build',  1000, 5000, 1000, 5000);",
    )
    .unwrap();
    db
}

fn tmp(ten: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("huba-tac-tu-con-{ten}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn phien_me_dem_dung_con_dang_ban() {
    let d = tmp("dem");
    let ds = huba::opencode::read_sessions_at(&kho(&d)).expect("đọc kho");
    let me = ds
        .iter()
        .find(|s| s.id == "ses_me")
        .expect("phiên mẹ lên danh sách");
    // con1 (busy > idle) + con2 (chưa rảnh lần nào) = 2; con3 đã xong không tính.
    assert_eq!(me.subagents_busy, 2);
    // Đối chứng ngược: phiên không có con ⟹ 0; phiên con không lên danh sách.
    let le = ds.iter().find(|s| s.id == "ses_le").expect("phiên lẻ");
    assert_eq!(le.subagents_busy, 0);
    assert!(
        ds.iter().all(|s| !s.id.starts_with("ses_con")),
        "phiên con lọt danh sách"
    );
    let _ = std::fs::remove_dir_all(&d);
}
