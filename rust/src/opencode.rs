//! opencode as a SECOND CLI behind the same bridge.
//!
//! huba was written around `claude`: its session list comes from
//! `~/.claude-*/projects`, its fork calls use `-p --fork-session`, and its
//! `/usage` shell runs `claude -p /usage`. An account whose `cli` is
//! `opencode` must not borrow any of those paths — it has its own stores and
//! its own command shape.
//!
//! **Mỗi tài khoản MỘT phân vùng** (`~/.opencode-<tên>/{config,data,cache,state}`):
//! opencode's config, auth, SQLite store and session ids live there, so two
//! accounts cannot see each other. The account row is the only source of truth
//! for the key file and model; nothing here caches either.
//!
//! This module is the read/parse half. Command construction lives in
//! `accounts::launch_line` + `sessions::opencode_terminal_command`, so a
//! change in the wall or the partition shape has exactly one home.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::ClaudeAccountCfg;
use crate::exec::{self, RunOpts};

/// Bản ghi phiên đọc từ kho SQLite của opencode.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OcSession {
    pub id: String,
    pub title: String,
    pub directory: String,
    /// `provider/model`, đúng thứ `LiveSession.model` đang hiển thị.
    pub model: Option<String>,
    /// Token ngữ cảnh đã dùng: input + cache read + cache write.
    pub context_tokens: u64,
    pub cost_usd: f64,
    pub created_ms: i64,
    pub updated_ms: i64,
    /// Chữ của lượt ASSISTANT cuối — để `/session` có preview và `/ask` có
    /// bằng chứng "phiên này đã nói lượt nào".
    pub last_text: Option<String>,
    pub last_role: Option<String>,
    /// Tổng token CỘNG DỒN của cả phiên (để chẩn đoán). KHÔNG phải ngữ cảnh
    /// hiện tại — xem `context_tokens`.
    pub cum_tokens: u64,
    /// Thư mục DỰ ÁN mà chính opencode khai (`project.worktree`) — nguồn đúng
    /// cho nhãn hiển thị. `None` khi kho không có bảng `project`.
    pub project_dir: Option<String>,
    /// Đuôi phiên dựng lại theo HÌNH DẠNG nhật ký Claude (mỗi dòng một bản
    /// ghi), để nhãn dự án đi CHUNG cửa `sessions::folder_for_session` với phiên
    /// Claude — xem [`fill_tails_v2`]. Rỗng khi kho không có `session_message`.
    #[serde(skip)]
    pub tail: String,
    /// ĐẦU phiên dựng theo cùng hình dạng với `tail` (xem [`fill_heads_v2`]) —
    /// nguồn ĐẶT TÊN: Hà 23/11 *"tên lấy ở vài lượt đầu"*, không lấy ở đuôi.
    #[serde(skip)]
    pub head: String,
    /// `true` bận · `false` rảnh · `None` kho không khai — từ `time_busy` /
    /// `time_idle` của `session_v2` ([`fill_state_v2`]).
    #[serde(skip)]
    pub busy: Option<bool>,
    /// Mốc `time_idle` gần nhất (ms) — lúc phiên THÔI làm việc. Dùng để phán
    /// một tiến trình con còn sống có thuộc LƯỢT ĐANG CHẠY hay là rác của lượt
    /// cũ (script canh nền `setsid`/`nohup` sống qua nhiều lượt).
    #[serde(skip)]
    pub idle_ms: Option<i64>,
    /// Chữ lượt USER đầu tiên (`session_message`) — ghép cửa sổ mở bằng
    /// `--prompt` mà không có `--session` ([`lien_ket_thieu`]).
    #[serde(skip)]
    pub first_prompt: Option<String>,
    /// Mốc `time_busy` (ms) — lúc lượt hiện tại BẮT ĐẦU; nguồn `status_at_ms` và đồng
    /// hồ của dòng tiến độ (`LiveSession::activity`). Xem [`fill_state_v2`].
    #[serde(skip)]
    pub busy_ms: Option<i64>,
    /// LỖI của lượt assistant MỚI NHẤT (`data.error`) — hết hạn mức · hết số dư · lỗi
    /// nhà cung cấp. `None` khi lượt cuối không lỗi. Xem [`doc_luot_assistant_cuoi`].
    #[serde(skip)]
    pub last_error: Option<OcLoi>,
    /// Công cụ ĐANG chạy trong lượt assistant mới nhất (`state.status` running/pending).
    #[serde(skip)]
    pub running_tool: Option<String>,
    /// Số phiên CON (`session_v2.parent_id` = phiên này) đang bận — tác tử con của
    /// opencode chạy thành phiên riêng; nguồn `LiveSession::pending_subagents`.
    #[serde(skip)]
    pub subagents_busy: usize,
}

/// Lỗi opencode ghi vào lượt assistant (`data.error`). Đo 15/12 trên kho thật:
/// acc8 `provider.free-limit` 257 · `aborted` 7 · `provider.go-limit` 5 ·
/// `provider.invalid-output` 1; acc10 `provider.quota` 2.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OcLoi {
    /// `error.type`, vd `provider.go-limit`.
    pub kind: String,
    /// `error.message` nguyên văn.
    pub message: String,
    /// `time.created` của lượt lỗi (ms).
    pub at_ms: Option<i64>,
    /// «resets in 10h 2m» trong thân phản hồi ⟹ số phút (tính TỪ `at_ms`).
    pub resets_in_min: Option<i64>,
    /// Cửa hạn mức thân phản hồi khai (`monthly` · `weekly` · `rolling` …).
    pub window: Option<String>,
}

/// Thư mục gốc phân vùng của một tài khoản.
pub fn profile_dir(acc: &ClaudeAccountCfg) -> PathBuf {
    crate::accounts::opencode_profile_dir(acc)
}

/// Đường dẫn kho SQLite — `$XDG_DATA_HOME/opencode/opencode.db`.
pub fn db_path(acc: &ClaudeAccountCfg) -> PathBuf {
    profile_dir(acc)
        .join("data")
        .join("opencode")
        .join("opencode.db")
}

/// Dấu `id:time_busy:time_idle` của mọi phiên trong kho — CÒI ĐÁNH THỨC vòng `hubad`, không phải dữ liệu hiển thị.
///
/// 🔴 Hà 24/11 *"opencode nhận và phản hồi tin vẫn chậm"*: bản ghi `idle` của opencode rồi tin Telegram tới sau
/// 25–112 giây, vì vòng ngủ tới khi dấu vân tay trạng thái đổi mà dấu ấy chỉ đọc sổ Claude. Chỉ đọc HAI cột đổi
/// đúng lúc bắt đầu/kết thúc lượt — KHÔNG đọc `time_updated` (opencode ghi theo từng token: đánh thức mỗi 3 giây).
/// Kho chưa có / mở hỏng / thiếu bảng ⟹ rỗng (đây chỉ là còi; người đọc thật `read_sessions` đã nói mọi lỗi).
pub fn status_marks_at(path: &Path) -> Vec<String> {
    if !path.is_file() {
        return Vec::new();
    }
    let Ok(conn) = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return vec![format!("{}:?", path.display())];
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(200));
    if !matches!(has_table(&conn, "session_v2"), Ok(true)) {
        return Vec::new();
    }
    let Ok(mut stmt) = conn.prepare("SELECT id, time_busy, time_idle FROM session_v2") else {
        return vec![format!("{}:?", path.display())];
    };
    let rows = stmt.query_map([], |r| {
        Ok(format!(
            "{}:{}:{}",
            r.get::<_, String>(0)?,
            r.get::<_, Option<i64>>(1)?.unwrap_or(0),
            r.get::<_, Option<i64>>(2)?.unwrap_or(0)
        ))
    });
    match rows {
        Ok(it) => it.flatten().collect(),
        Err(_) => vec![format!("{}:?", path.display())],
    }
}

/// `seq` của lượt USER cuối cùng của một phiên — MỐC đặt TRƯỚC khi huba dán một
/// khối vào ô nhập, để biết phiên đã NHẬN khối ấy chưa.
///
/// Sinh ra từ một nợ đo được: opencode không ghi nhật ký `.jsonl` như `claude`,
/// nên `pipeline::delivery_transcript` không có tệp để đọc và mọi cú dán vào
/// phiên opencode rơi vào `runin_paste_khong_do_duoc_nhat_ky` — **340 lượt** tới
/// 13/12, 21–29 lượt/ngày trong 10–12/12, trong khi câu trả lời nằm sẵn trong
/// kho (đo `ses_d9662bdde...`: khối `$ git -C …push` vào `session_message` lúc
/// 01:46:36Z, đúng lượt log ghi "không đọc được nhật ký" 35,9 s).
///
/// Ba kết cục KHÔNG gộp (luật 11b): `Ok(Some(seq))` có lượt rồi ·
/// `Ok(None)` đọc được, phiên chưa có lượt nào · `Err` KHÔNG ĐỌC ĐƯỢC — chỗ gọi
/// phải nói "không kiểm chéo được", không được đọc `Err` thành "chưa có lượt".
pub fn last_user_seq(path: &Path, session_id: &str) -> Result<Option<i64>, String> {
    let conn = mo_kho_doc(path)?;
    if !has_table(&conn, "session_message")? {
        return Err(format!("{} thiếu bảng session_message", path.display()));
    }
    conn.query_row(
        "SELECT MAX(seq) FROM session_message WHERE session_id = ?1 AND type = 'user'",
        [session_id],
        |r| r.get::<_, Option<i64>>(0),
    )
    .map_err(|e| format!("hỏi seq lượt user ({}): {e}", path.display()))
}

/// Phiên `session_id` đang BẬN không — đọc thẳng `session_v2.time_busy/time_idle`
/// ([`busy_state`]) đúng lúc hỏi, không qua ảnh chụp của vòng.
///
/// `Ok(None)` = kho không khai (thiếu cột / thiếu hàng) · `Err` = KHÔNG ĐỌC ĐƯỢC.
pub fn session_busy(path: &Path, session_id: &str) -> Result<Option<bool>, String> {
    let conn = mo_kho_doc(path)?;
    if !has_table(&conn, "session_v2")? {
        return Ok(None);
    }
    match conn.query_row(
        "SELECT time_busy, time_idle FROM session_v2 WHERE id = ?1",
        [session_id],
        |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?)),
    ) {
        Ok((b, i)) => Ok(busy_state(b, i)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        // Kho đời cũ không có hai cột ⟹ "không khai", không phải hỏng.
        // (rusqlite trả `SqlInputError` cho lỗi lúc dịch câu — so theo chữ, không theo biến thể.)
        Err(e) if e.to_string().contains("no such column") => Ok(None),
        Err(e) => Err(format!("hỏi bận/rảnh ({}): {e}", path.display())),
    }
}

/// Chữ của MỌI lượt USER có `seq` LỚN HƠN `tu` — phần "nhật ký ghi thêm" kể từ
/// mốc, thay cho `phan_moi_nhat_ky` của nhật ký `.jsonl`.
///
/// `None` = KHÔNG ĐỌC ĐƯỢC (kho mất/mở hỏng/thiếu bảng) · `Some(vec![])` = đọc
/// được, chưa có lượt mới. Hai chuyện khác nhau: gộp chúng là đúng hình dạng
/// "lỗi bị nuốt thành rỗng HỢP LỆ" mà luật 11b cấm.
pub fn user_turns_after(path: &Path, session_id: &str, tu: i64) -> Option<Vec<String>> {
    let conn = mo_kho_doc(path).ok()?;
    if !matches!(has_table(&conn, "session_message"), Ok(true)) {
        return None;
    }
    let mut stmt = conn
        .prepare(
            "SELECT data FROM session_message \
             WHERE session_id = ?1 AND type = 'user' AND seq > ?2 ORDER BY seq",
        )
        .ok()?;
    let rows = stmt
        .query_map(rusqlite::params![session_id, tu], |r| r.get::<_, String>(0))
        .ok()?;
    let mut out = Vec::new();
    let mut bo_qua = 0usize;
    for row in rows {
        let data = match row {
            Ok(d) => d,
            Err(_) => return None,
        };
        match chu_luot_user(&data) {
            Some(t) => out.push(t),
            // Một hàng không đọc được KHÔNG được làm hỏng cả phép đọc, nhưng
            // cũng không được biến mất im lặng (luật 3).
            None => bo_qua += 1,
        }
    }
    if bo_qua > 0 {
        crate::logging::info(
            "opencode_luot_user_khong_doc_duoc",
            json!({ "path": path.display().to_string(), "session": session_id, "so_hang": bo_qua }),
        );
    }
    Some(out)
}

/// Bao nhiêu bản ghi cuối đọc để dựng LƯỢT CUỐI cho [`last_turns_claude_shape`] — cùng
/// cỡ cửa sổ đuôi `TAIL_ROWS` của nhãn.
pub const TURN_ROWS: usize = 80;

/// Mấy bản ghi CUỐI của phiên `session_id`, dựng lại theo HÌNH DẠNG nhật ký `.jsonl` của
/// Claude để `sessions::commands_in_last_turn` đọc — nguồn NÚT LỆNH (▶️/🖥) cho phiên opencode.
///
/// 🔴 Nợ `cmd_source_no_transcript` (đo 15/12 trên `~/huba/logs/huba.log`): 1669/1980 dòng là phiên
/// `ses_…` — `commands_of` chỉ biết tìm `.jsonl`, nên phiên opencode KHÔNG BAO GIỜ có nút lệnh, kể cả
/// lệnh cổng bảo mật vừa chặn (đúng nhánh đáng giá nhất). Hình dạng THẬT của kho (acc9, 15/12):
/// - lượt `user`: `{"text":"…"}` (hoặc `content[].text` ở bản cũ — [`chu_luot_user`]);
/// - lượt `assistant`: `content[]` gồm `text` · `reasoning` · `tool` — `tool` mang `name:"shell"`,
///   `id`, `state.input.command`, `state.status`; lệnh bị cổng chặn ⟹ `state.status:"error"` +
///   `state.error.type:"permission.rejected"` (40/41 lỗi `shell` gần nhất).
///
/// Dịch MỘT-MỘT, không thêm nội dung: `shell` ⟹ `tool_use` tên `Bash`; `permission.rejected` ⟹
/// `tool_result` `is_error` mang câu từ chối của Claude (`result_says_denied` đọc ĐÚNG câu ấy, và
/// chỉ bộ dịch này biết chắc đây là cổng chặn chứ không phải một lệnh chạy hỏng). `cwd` = thư mục
/// phiên (`session_v2.directory`) — opencode không ghi `cwd` theo bản ghi.
///
/// `Err` = KHÔNG ĐỌC ĐƯỢC (kho mất / thiếu bảng) · `Ok("")` = đọc được, phiên chưa có bản ghi nào.
pub fn last_turns_claude_shape(
    path: &Path,
    session_id: &str,
    rows: usize,
) -> Result<String, String> {
    let conn = mo_kho_doc(path)?;
    if !has_table(&conn, "session_message")? {
        return Err(format!("{} thiếu bảng session_message", path.display()));
    }
    let dir: Option<String> = if has_table(&conn, "session_v2")? {
        conn.query_row(
            "SELECT directory FROM session_v2 WHERE id = ?1",
            [session_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e if e.to_string().contains("no such column") => Ok(None),
            e => Err(format!("hỏi thư mục phiên ({}): {e}", path.display())),
        })?
    } else {
        None
    };
    let mut stmt = conn
        .prepare(
            "SELECT type, data FROM session_message \
             WHERE session_id = ?1 AND type IN ('user','assistant') \
             ORDER BY seq DESC LIMIT ?2",
        )
        .map_err(|e| format!("đọc lượt cuối session_message: {e}"))?;
    let mut ban_ghi: Vec<(String, String)> = stmt
        .query_map(rusqlite::params![session_id, rows as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| format!("truy vấn lượt cuối session_message: {e}"))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("đọc lượt cuối session_message: {e}"))?;
    ban_ghi.reverse();
    let mut out = String::new();
    for (kind, data) in &ban_ghi {
        dich_ban_ghi(&mut out, kind, data, dir.as_deref());
    }
    Ok(out)
}

/// Phần THUẦN của [`last_turns_claude_shape`]: MỘT bản ghi `session_message` ⟹ 0..n dòng `.jsonl`
/// kiểu Claude. Bản ghi không đọc được ⟹ không dòng nào (lượt cuối đọc hụt một bản ghi chỉ thiếu
/// nút, không bịa nút).
pub fn dich_ban_ghi(out: &mut String, kind: &str, data: &str, cwd: Option<&str>) {
    let mut day = |v: Value| {
        out.push_str(&v.to_string());
        out.push('\n');
    };
    // Mốc ISO như `.jsonl` của Claude (`timestamp`) — `last_prose_at` đọc nó làm tuổi
    // của lời cuối. `time.created` (ms) có ở cả hai vai trên kho thật.
    let moc = |data: &str| -> Option<String> {
        let v = serde_json::from_str::<Value>(data).ok()?;
        let ms = v.pointer("/time/created").and_then(Value::as_i64)?;
        chrono::DateTime::from_timestamp_millis(ms).map(|d| d.to_rfc3339())
    };
    if kind == "user" {
        if let Some(t) = chu_luot_user(data) {
            let mut rec =
                serde_json::json!({ "type": "user", "message": { "role": "user", "content": t } });
            if let Some(m) = moc(data) {
                rec["timestamp"] = Value::String(m);
            }
            day(rec);
        }
        return;
    }
    if kind != "assistant" {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return;
    };
    let tuoi = moc(data);
    let Some(items) = v.get("content").and_then(Value::as_array) else {
        return;
    };
    let mut blocks: Vec<Value> = Vec::new();
    let mut chan: Vec<Value> = Vec::new();
    for it in items {
        match it.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = it.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        blocks.push(serde_json::json!({ "type": "text", "text": t }));
                    }
                }
            }
            Some("tool") if it.get("name").and_then(Value::as_str) == Some("shell") => {
                let st = it.get("state");
                let (Some(id), Some(cmd)) = (
                    it.get("id").and_then(Value::as_str),
                    st.and_then(|s| s.pointer("/input/command"))
                        .and_then(Value::as_str),
                ) else {
                    continue;
                };
                blocks.push(serde_json::json!({
                    "type": "tool_use", "name": "Bash", "id": id, "input": { "command": cmd }
                }));
                let bi_chan = st.and_then(|s| s.get("status")).and_then(Value::as_str)
                    == Some("error")
                    && st
                        .and_then(|s| s.pointer("/error/type"))
                        .and_then(Value::as_str)
                        == Some("permission.rejected");
                if bi_chan {
                    chan.push(serde_json::json!({
                        "type": "tool_result", "tool_use_id": id, "is_error": true,
                        "content": format!(
                            "Permission to use Bash with command {cmd} has been denied. (opencode: permission.rejected)"
                        )
                    }));
                }
            }
            _ => {}
        }
    }
    if !blocks.is_empty() {
        let mut rec = serde_json::json!({
            "type": "assistant", "message": { "role": "assistant", "content": blocks }
        });
        if let Some(m) = &tuoi {
            rec["timestamp"] = Value::String(m.clone());
        }
        if let Some(c) = cwd {
            rec["cwd"] = Value::String(c.to_string());
        }
        day(rec);
    }
    if !chan.is_empty() {
        // Claude trả kết quả công cụ dưới vai `user` gồm TOÀN `tool_result` — `is_owner_turn` biết
        // bỏ qua đúng hình dạng ấy, nên đây không bị đọc thành ranh giới lượt.
        day(serde_json::json!({ "type": "user", "message": { "content": chan } }));
    }
}

/// Chữ của MỘT lượt USER trong `session_message.data`. Hai hình dạng đã đo trên
/// đĩa thật: `{"time":{…},"text":"…"}` (bản đang chạy) và
/// `{"content":[{"type":"text","text":"…"}]}` (bản cũ, cũng là hình dạng các
/// tệp mẫu của bài kiểm dùng).
pub fn chu_luot_user(data: &str) -> Option<String> {
    let v: Value = serde_json::from_str(data).ok()?;
    if let Some(t) = v.get("text").and_then(Value::as_str) {
        return Some(t.to_string());
    }
    let chu = v
        .get("content")?
        .as_array()?
        .iter()
        .filter_map(|p| p.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n");
    (!chu.is_empty()).then_some(chu)
}

/// Mở kho SQLite để ĐỌC thôi. `Err` nói rõ đường dẫn — người gọi phải coi đây là
/// "không đo được", không phải "không có gì".
fn mo_kho_doc(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!("chưa có kho {}", path.display()));
    }
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("mở {}: {e}", path.display()))
}

/// Đọc danh sách phiên từ kho của tài khoản.
///
/// `Err` là "không đo được", không phải "không có phiên": chỗ gọi phải đẩy nó
/// vào `SessionsSnapshot::blind` (luật 11b). Kho chưa tồn tại (phiên đầu chưa
/// mở) trả `Ok(vec![])` — đó là sự thật "chưa có phiên nào", khác hẳn lỗi mở.
pub fn read_sessions(acc: &ClaudeAccountCfg) -> Result<Vec<OcSession>, String> {
    read_sessions_at(&db_path(acc))
}

/// Đọc MỘT kho SQLite cụ thể; `read_sessions` chỉ là lớp tìm ra đường dẫn ấy.
///
/// 🔴 Một tệp mang HAI lược đồ: opencode cũ ghi hàng vào `session`, bản mới ghi
/// vào `session_v2` và **không** sao chép hàng cũ sang. Chỉ đọc một bảng là
/// đúng hình dạng "phép đo mù" (đo 2026-11-12 00:1x, acc8): danh sách hiện 3
/// phiên đã tắt từ hôm trước và **giấu phiên đang chạy** ⇒ `/session` trên điện
/// thoại không có dòng nào để bấm; `/ask` bắn vào hàng giả `win-ttys001`, đi
/// đường Claude (gõ `/btw` vào TUI opencode), chờ 74 s rồi báo HỎNG; `/new` chờ
/// 45 s rồi báo `opencode_session_not_seen` dù phiên đã nằm trong kho. Bảng nào
/// có thì đọc; cùng một id thì hàng `session_v2` thắng (nó là bản đang ghi tiếp).
pub fn read_sessions_at(path: &Path) -> Result<Vec<OcSession>, String> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("mở {}: {e}", path.display()))?;
    let mut by_id: BTreeMap<String, OcSession> = BTreeMap::new();
    let co_project = has_table(&conn, "project")?;
    if has_table(&conn, "session")? {
        for s in query_sessions(&conn, path, "session", "", co_project)? {
            by_id.insert(s.id.clone(), s);
        }
    }
    if has_table(&conn, "session_v2")? {
        // `parent_id` khác NULL = phiên con của một subagent: không ai bấm vào
        // nó từ điện thoại, và liệt kê chúng chỉ đẩy phiên thật xuống dưới.
        for s in query_sessions(
            &conn,
            path,
            "session_v2",
            " AND s.parent_id IS NULL",
            co_project,
        )? {
            by_id.insert(s.id.clone(), s);
        }
    }
    let mut out: Vec<OcSession> = by_id.into_values().collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.updated_ms));
    out.truncate(200);
    fill_last_turns(&conn, &mut out)?;
    fill_last_turns_v2(&conn, &mut out)?;
    let fork_cua_huba = fill_state_v2(&conn, &mut out)?;
    if !fork_cua_huba.is_empty() {
        // Luật 11b: máy của huba không bao giờ được hiện thành một phiên. Phiên
        // fork của `/ask` (agent `huba-fork`) là phép dò, không phải việc của ai.
        crate::logging::info(
            "opencode_huba_forks_hidden",
            serde_json::json!({ "count": fork_cua_huba.len() }),
        );
        out.retain(|s| !fork_cua_huba.contains(&s.id));
    }
    fill_tails_v2(&conn, &mut out)?;
    fill_last_assistant_v2(&conn, &mut out)?;
    fill_heads_v2(&conn, &mut out)?;
    fill_first_prompts_v2(&conn, &mut out)?;
    Ok(out)
}

/// Lượt assistant MỚI NHẤT của [`TAIL_SESSIONS`] phiên mới nhất ⟹ `last_error` +
/// `running_tool` ([`doc_luot_assistant_cuoi`]). Một truy vấn mỗi phiên, đi đúng chỉ
/// mục `session_message_session_type_seq_idx`.
///
/// 🔴 Hà 15/12 *"trên tele không theo dõi được hết trạng thái của phiên khi dùng
/// opencode"*: opencode ghi hết hạn mức / lỗi nhà cung cấp vào `data.error` của lượt
/// assistant, và huba không đọc — phiên bị chặn hiện 💤 «đứng chờ» mãi.
fn fill_last_assistant_v2(conn: &Connection, sessions: &mut [OcSession]) -> Result<(), String> {
    if !has_table(conn, "session_message")? {
        return Ok(());
    }
    let mut stmt = conn
        .prepare(
            "SELECT data FROM session_message WHERE session_id = ?1 AND type = 'assistant' \
             ORDER BY seq DESC LIMIT 1",
        )
        .map_err(|e| format!("đọc lượt assistant cuối: {e}"))?;
    for s in sessions.iter_mut().take(TAIL_SESSIONS) {
        let data: Option<String> = match stmt.query_row([&s.id], |r| r.get::<_, String>(0)) {
            Ok(d) => Some(d),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(format!("đọc lượt assistant cuối ({}): {e}", s.id)),
        };
        if let Some(d) = data {
            let (loi, tool) = doc_luot_assistant_cuoi(&d);
            s.last_error = loi;
            s.running_tool = tool;
        }
    }
    Ok(())
}

/// Phần THUẦN của [`fill_last_assistant_v2`]: MỘT `session_message.data` của lượt
/// assistant ⟹ (lỗi của lượt, công cụ đang chạy). JSON hỏng ⟹ `(None, None)`.
pub fn doc_luot_assistant_cuoi(data: &str) -> (Option<OcLoi>, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return (None, None);
    };
    let loi = v.get("error").filter(|e| e.is_object()).map(|e| {
        let chu = |k: &str| {
            e.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        // Thân phản hồi là một CHUỖI JSON lồng — đọc như chữ, không phân tích tiếp.
        let than = e
            .pointer("/response/body")
            .and_then(Value::as_str)
            .unwrap_or_default();
        OcLoi {
            kind: chu("type"),
            message: chu("message"),
            at_ms: v.pointer("/time/created").and_then(Value::as_i64),
            resets_in_min: resets_in_min(than),
            window: cua_han_muc(than),
        }
    });
    let tool = v
        .get("content")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().rev().find(|it| {
                it.get("type").and_then(Value::as_str) == Some("tool")
                    && matches!(
                        it.pointer("/state/status").and_then(Value::as_str),
                        Some("running") | Some("pending")
                    )
            })
        })
        .and_then(|it| it.get("name").and_then(Value::as_str))
        .map(str::to_string);
    (loi, tool)
}

/// «resets in 10h 2m» / «resets in 3d 4h» / «resets in 45m» ⟹ số phút. THUẦN.
pub fn resets_in_min(than: &str) -> Option<i64> {
    let low = than.to_lowercase();
    let (_, sau) = low.split_once("resets in ")?;
    let mut tong: i64 = 0;
    let mut thay = false;
    for tu in sau.split_whitespace().take(3) {
        let tu = tu.trim_end_matches([')', ',', '.', ';']);
        let (so, don_vi) = tu.split_at(tu.find(|c: char| !c.is_ascii_digit()).unwrap_or(tu.len()));
        let Ok(n) = so.parse::<i64>() else {
            break;
        };
        let he_so = match don_vi {
            "d" => 1440,
            "h" => 60,
            "m" => 1,
            _ => break,
        };
        tong += n * he_so;
        thay = true;
    }
    thay.then_some(tong)
}

/// «(monthly, resets in …)» ⟹ `monthly`. THUẦN.
fn cua_han_muc(than: &str) -> Option<String> {
    let low = than.to_lowercase();
    let i = low.find(", resets in")?;
    let truoc = &low[..i];
    let tu = truoc.rsplit('(').next()?.trim();
    (!tu.is_empty() && tu.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .then(|| tu.to_string())
}

/// Dựng MỘT bản ghi nhật ký kiểu Claude vào `out` từ một bản ghi `session_message`
/// thật của opencode: dòng thô (để xem trước) + câu hỏi treo + chữ.
///
/// Dùng chung cho [`fill_tails_v2`] (đuôi — xem trước/làn/câu hỏi) và
/// [`fill_heads_v2`] (đầu — ĐẶT TÊN), nên hai cửa không thể đọc khác nhau.
fn them_ban_ghi(out: &mut String, kind: &str, data: &str) {
    out.push_str(&exec::truncate(data, TAIL_RAW_CHARS).replace('\n', " "));
    out.push('\n');
    if kind != "assistant" {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return;
    };
    let hoi = v
        .get("content")
        .and_then(Value::as_array)
        .map(|items| cau_hoi_treo_kieu_claude(items))
        .unwrap_or_default();
    if !hoi.is_empty() {
        let rec = serde_json::json!({ "type": "assistant", "message": { "content": hoi } });
        out.push_str(&rec.to_string());
        out.push('\n');
    }
    let text = v
        .get("content")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|it| it.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|it| it.get("text").and_then(Value::as_str))
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    if text.is_empty() {
        return;
    }
    let rec = serde_json::json!({
        "type": "assistant",
        "message": { "content": [ { "type": "text", "text": text } ] }
    });
    out.push_str(&rec.to_string());
    out.push('\n');
}

/// ĐẦU phiên (bản ghi `HEAD_ROWS` đầu) — nguồn ĐẶT TÊN.
///
/// 🔴 Hà 23/11 22:2x: *"Phiên mở của dự án nào là cố định mãi không có đổi"* +
/// *"tên lấy ở vài lượt đầu"*. Đuôi của phiên dài là việc hôm nay; đọc đuôi để
/// đặt tên vừa sai vừa đắt. Nạp lạnh (memo rỗng) phải ra CÙNG tên với nạp nóng —
/// đó là điều 3 bài kiểm warm/cold canh.
fn fill_heads_v2(conn: &Connection, sessions: &mut [OcSession]) -> Result<(), String> {
    use rusqlite::params_from_iter;
    if !has_table(conn, "session_message")? {
        return Ok(());
    }
    let ids: Vec<&str> = sessions
        .iter()
        .take(TAIL_SESSIONS)
        .map(|s| s.id.as_str())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let ph = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT session_id, type, data FROM ( \
             SELECT session_id, type, data, seq, \
                    ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY seq ASC) rn \
             FROM session_message WHERE session_id IN ({ph}) \
         ) WHERE rn <= {HEAD_ROWS} ORDER BY session_id, seq ASC"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc đầu session_message: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(ids.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("truy vấn đầu session_message: {e}"))?;
    let mut heads: BTreeMap<String, String> = BTreeMap::new();
    for row in rows {
        let (sid, kind, data) = row.map_err(|e| format!("đọc đầu session_message: {e}"))?;
        them_ban_ghi(heads.entry(sid).or_default(), &kind, &data);
    }
    for s in sessions.iter_mut() {
        if let Some(t) = heads.remove(&s.id) {
            s.head = t;
        }
    }
    Ok(())
}

/// [`OcSession::first_prompt`] — `text` của bản ghi `user` có `seq` nhỏ nhất.
/// Kho không có `session_message` ⟹ để `None`.
fn fill_first_prompts_v2(conn: &Connection, sessions: &mut [OcSession]) -> Result<(), String> {
    use rusqlite::params_from_iter;
    if !has_table(conn, "session_message")? || sessions.is_empty() {
        return Ok(());
    }
    let ids: Vec<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
    let ph = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT session_id, data FROM ( \
             SELECT session_id, data, \
                    ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY seq ASC) rn \
             FROM session_message WHERE type = 'user' AND session_id IN ({ph}) \
         ) WHERE rn = 1"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc câu đầu session_message: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(ids.iter()), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| format!("truy vấn câu đầu session_message: {e}"))?;
    let mut dau: BTreeMap<String, String> = BTreeMap::new();
    for row in rows {
        let (sid, data) = row.map_err(|e| format!("đọc câu đầu session_message: {e}"))?;
        if let Some(t) = serde_json::from_str::<Value>(&data)
            .ok()
            .and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_string))
        {
            dau.insert(sid, t);
        }
    }
    for s in sessions.iter_mut() {
        s.first_prompt = dau.remove(&s.id);
    }
    Ok(())
}

/// Trạng thái bận/rảnh + nhận ra fork của chính huba, từ cột `session_v2`.
///
/// Quang 12/11 *"phải cùng trải nghiệm"*: hàng Claude có `busy`/`idle`, hàng
/// opencode `status=null` ⟹ danh sách không nói phiên nào đang làm. Kho mới có
/// `time_busy`/`time_idle` (đo acc8: phiên đang chạy có `time_busy`, `time_idle`
/// rỗng; phiên đã xong có `time_idle` > `time_busy`) và `agent` (fork của `/ask`
/// mang `huba-fork`). Kho thiếu cột ⟹ để `None`, không đoán.
/// Trả về id các phiên là fork của huba.
fn fill_state_v2(
    conn: &Connection,
    sessions: &mut [OcSession],
) -> Result<std::collections::BTreeSet<String>, String> {
    let mut forks = std::collections::BTreeSet::new();
    if !has_table(conn, "session_v2")? {
        return Ok(forks);
    }
    let mut cols = conn
        .prepare("SELECT name FROM pragma_table_info('session_v2')")
        .map_err(|e| format!("đọc cột session_v2: {e}"))?;
    let cols: Vec<String> = cols
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| format!("đọc cột session_v2: {e}"))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("đọc cột session_v2: {e}"))?;
    let co = |c: &str| cols.iter().any(|x| x == c);
    let col = |c: &str| {
        if co(c) {
            c.to_string()
        } else {
            "NULL".to_string()
        }
    };
    if !co("agent") && !(co("time_busy") && co("time_idle")) {
        return Ok(forks);
    }
    let sql = format!(
        "SELECT id, {}, {}, {}, {} FROM session_v2",
        col("agent"),
        col("time_busy"),
        col("time_idle"),
        col("parent_id")
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc trạng thái session_v2: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|e| format!("truy vấn trạng thái session_v2: {e}"))?;
    // (bận?, mốc rảnh, mốc bận)
    type TrangThai = (Option<bool>, Option<i64>, Option<i64>);
    let mut state: BTreeMap<String, TrangThai> = BTreeMap::new();
    // Phiên CON đang bận, đếm theo phiên mẹ — tác tử con của opencode là một phiên
    // riêng (`parent_id`), bị lọc khỏi danh sách nhưng phải hiện thành «N subagent».
    let mut con_ban: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows {
        let (id, agent, busy_at, idle_at, parent) =
            row.map_err(|e| format!("đọc trạng thái session_v2: {e}"))?;
        if agent.as_deref() == Some("huba-fork") {
            forks.insert(id.clone());
        }
        let ban = busy_state(busy_at, idle_at);
        if let (Some(me), Some(true)) = (parent, ban) {
            *con_ban.entry(me).or_default() += 1;
        }
        state.insert(id, (ban, idle_at, busy_at));
    }
    for s in sessions.iter_mut() {
        if let Some((b, idle, busy)) = state.get(&s.id) {
            s.busy = *b;
            s.idle_ms = *idle;
            s.busy_ms = *busy;
        }
        s.subagents_busy = con_ban.get(&s.id).copied().unwrap_or(0);
    }
    Ok(forks)
}

/// Phần THUẦN: bận khi mốc bận mới hơn mốc rảnh (hoặc chưa rảnh lần nào).
pub fn busy_state(busy_at: Option<i64>, idle_at: Option<i64>) -> Option<bool> {
    match (busy_at, idle_at) {
        (Some(b), Some(i)) => Some(b > i),
        (Some(_), None) => Some(true),
        (None, Some(_)) => Some(false),
        (None, None) => None,
    }
}

/// Số phiên MỚI NHẤT được dựng đuôi — danh sách điện thoại chỉ hiện chừng ấy,
/// và mỗi đuôi là vài chục bản ghi JSON (đo 12/11: tới 26 KB một bản ghi).
const TAIL_SESSIONS: usize = 30;
/// Số bản ghi cuối mỗi phiên — đủ phủ `KHAI_QUET_LUOT` lượt nói của bộ đọc
/// lời tự khai, kể cả khi xen giữa là lượt chỉ-gọi-công-cụ.
const TAIL_ROWS: usize = 40;
/// Trần ký tự cho một bản ghi thô trong đuôi (chỉ để ĐẾM đường dẫn).
const TAIL_RAW_CHARS: usize = 6000;

/// Bao nhiêu bản ghi ĐẦU phiên dùng để ĐẶT TÊN (Hà 23/11: *"lấy tên ở vài lượt
/// đầu"*). 4× cửa sổ đếm 12 lượt nói, đủ cho phiên opencode ghi 10–20 bản ghi/lượt.
const HEAD_ROWS: usize = 40;

/// Dựng đuôi phiên theo hình dạng nhật ký Claude cho [`OcSession::tail`].
///
/// 🔴 Quang 2026-11-12: *"làm sao để chạy được như dùng acc khác, nó phải cùng
/// trải nghiệm chứ"*. Đo cùng phút: `/new acc3 …` và `/new acc8 aihub` cùng mở
/// ở `~/projects`; hàng Claude lên `[huba]` (nhãn đọc từ lời tự khai + đường
/// dẫn trong nhật ký), hàng opencode KẸT `[projects]` dù 20/40 bản ghi của nó
/// nhắc `~/projects/aihub/…` — vì nhánh opencode chỉ nhìn THƯ MỤC MỞ PHIÊN.
///
/// Không chép luật nhãn sang đây: mỗi lượt nói assistant thành một dòng
/// `{"type":"assistant","message":{"content":[{"type":"text",…}]}}` (đúng thứ
/// `declared_in_tail_counted` đọc), và bản ghi thô đi kèm ở dòng riêng cho
/// `folder_from_tail` đếm đường dẫn của công cụ. Bản ghi thô bị cắt ⇒ không còn
/// là JSON hợp lệ ⇒ bộ đọc lời khai tự bỏ qua; bộ đếm chỉ tìm chuỗi nên vẫn đếm.
fn fill_tails_v2(conn: &Connection, sessions: &mut [OcSession]) -> Result<(), String> {
    use rusqlite::params_from_iter;
    if !has_table(conn, "session_message")? {
        return Ok(());
    }
    let ids: Vec<&str> = sessions
        .iter()
        .take(TAIL_SESSIONS)
        .map(|s| s.id.as_str())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let ph = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT session_id, type, data FROM ( \
             SELECT session_id, type, data, seq, \
                    ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY seq DESC) rn \
             FROM session_message WHERE session_id IN ({ph}) \
         ) WHERE rn <= {TAIL_ROWS} ORDER BY session_id, seq ASC"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc đuôi session_message: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(ids.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("truy vấn đuôi session_message: {e}"))?;
    let mut tails: BTreeMap<String, String> = BTreeMap::new();
    for row in rows {
        let (sid, kind, data) = row.map_err(|e| format!("đọc đuôi session_message: {e}"))?;
        them_ban_ghi(tails.entry(sid).or_default(), &kind, &data);
    }
    for s in sessions.iter_mut() {
        if let Some(t) = tails.remove(&s.id) {
            s.tail = t;
        }
    }
    Ok(())
}

/// Lời gọi công cụ `question` CÒN TREO (`state.status = "running"`) ⟹ khối
/// `tool_use` `AskUserQuestion` của Claude, để `sessions::pending_question` đọc
/// chung một cửa. Thuần.
///
/// 🔴 Quang 13/11 (mac, ảnh tfl5 `wt-bio-1113`): phiên acc8 treo bảng
/// «Questions · 1. Cho phép — thử push lại …» mà điện thoại không được báo. Đo
/// kho: bản ghi assistant cuối mang `{"type":"tool","name":"question",
/// "state":{"status":"running","input":{"questions":[{header,question,
/// options:[{label,description}]}]}}}` — đúng khuôn `input` của
/// `AskUserQuestion`. Đã trả lời thì status rời `running` ⟹ không dịch, nên
/// không cần dựng `tool_result`.
pub fn cau_hoi_treo_kieu_claude(content: &[Value]) -> Vec<Value> {
    content
        .iter()
        .filter(|it| it.get("type").and_then(Value::as_str) == Some("tool"))
        .filter(|it| it.get("name").and_then(Value::as_str) == Some("question"))
        .filter(|it| it.pointer("/state/status").and_then(Value::as_str) == Some("running"))
        .filter_map(|it| {
            let input = it.pointer("/state/input")?;
            input.get("questions")?.as_array()?;
            let id = it
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("oc-question");
            Some(json!({ "type": "tool_use", "name": "AskUserQuestion", "id": id, "input": input }))
        })
        .collect()
}

/// Một cửa sổ hạn mức gói Go — đúng kiểu `UsageLimits.Meter` của opencode.
#[derive(Debug, Clone, PartialEq)]
pub struct GoMeter {
    pub percent: i64,
    pub limited: bool,
    pub resets_at: Option<String>,
}

/// Hạn mức gói Go do MÁY CHỦ opencode trả (`UsageLimits.Go`).
#[derive(Debug, Clone, PartialEq)]
pub struct GoLimits {
    pub rolling: GoMeter,
    pub weekly: GoMeter,
    pub monthly: GoMeter,
}

/// 🔴 Quang 12/11: *"Không có cách nào lấy được thông tin từ cli à"*. CÓ: chính
/// opencode 2.2.7 hỏi `GET <origin>/zen/go/v1/usage` (Bearer khoá, hàm `tC` trong
/// binary) và trả `{usage:{rolling,weekly,monthly}}`, mỗi cửa sổ
/// `{status:"ok"|"rate-limited", percent, resetsAt}`. Đo 12/11 05:5xZ: acc8 và
/// acc9 trả CÙNG số (một gói, hai khoá) — rolling 0 · weekly 50 · monthly 75;
/// header `x-opencode-org-id` không bắt buộc. Bản tự cộng token trong kho acc8
/// trước đó ra tuần 1% — SAI 50 lần vì không thấy lượt của khoá khác ⟹ đã gỡ.
pub const GO_USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";

/// Phần THUẦN: thân JSON của `/zen/go/v1/usage` → [`GoLimits`].
pub fn parse_go_limits(body: &Value) -> Result<GoLimits, String> {
    let meter = |k: &str| -> Result<GoMeter, String> {
        let m = body
            .pointer(&format!("/usage/{k}"))
            .ok_or_else(|| format!("thiếu usage.{k}"))?;
        let percent = m
            .get("percent")
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("usage.{k}.percent không phải số"))?;
        let status = m.get("status").and_then(Value::as_str).unwrap_or("");
        Ok(GoMeter {
            percent: percent.ceil() as i64,
            limited: status == "rate-limited",
            resets_at: m
                .get("resetsAt")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    };
    Ok(GoLimits {
        rolling: meter("rolling")?,
        weekly: meter("weekly")?,
        monthly: meter("monthly")?,
    })
}

/// Đọc khoá của tài khoản từ `env_file` (dòng `[export ]TÊN=giá trị`). Giá trị
/// KHÔNG bao giờ đi vào log (luật 4) — lỗi chỉ nêu tên biến và đường dẫn.
fn read_key(acc: &ClaudeAccountCfg) -> Result<String, String> {
    let file = acc
        .env_file
        .as_deref()
        .filter(|f| !f.is_empty())
        .ok_or("tài khoản không khai env_file")?;
    let name = acc
        .api_key_env
        .as_deref()
        .filter(|n| !n.is_empty())
        .unwrap_or("OPENCODE_API_KEY");
    let path = crate::config::expand_home(Path::new(file));
    let text =
        std::fs::read_to_string(&path).map_err(|e| format!("đọc {}: {e}", path.display()))?;
    text.lines()
        .map(|l| l.trim().trim_start_matches("export ").trim())
        .find_map(|l| l.strip_prefix(&format!("{name}=")))
        .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{} không có biến {name}", path.display()))
}

/// Bản đọc nhớ trong tiến trình — mọi đường CHỌN tài khoản gọi `quota::read_all`,
/// có khi nhiều lần một vòng; một lượt mạng ~0,7 s mỗi lần là phí.
type GoCache = BTreeMap<String, (i64, Result<GoLimits, String>)>;
static GO_CACHE: std::sync::OnceLock<std::sync::Mutex<GoCache>> = std::sync::OnceLock::new();
/// Tuổi tối đa của bản đọc nhớ.
pub const GO_CACHE_MS: i64 = 5 * 60_000;

/// Hạn mức gói Go của tài khoản, hỏi máy chủ (nhớ [`GO_CACHE_MS`]). Trả kèm mốc
/// ĐỌC thật (`fetched_at_ms`), không phải mốc gọi hàm.
pub fn go_limits(acc: &ClaudeAccountCfg, now_ms: i64) -> (i64, Result<GoLimits, String>) {
    let cache = GO_CACHE.get_or_init(|| std::sync::Mutex::new(BTreeMap::new()));
    if let Ok(m) = cache.lock() {
        if let Some((at, r)) = m.get(&acc.name) {
            if now_ms - at < GO_CACHE_MS {
                return (*at, r.clone());
            }
        }
    }
    let r = fetch_go_limits(acc);
    if let Ok(mut m) = cache.lock() {
        m.insert(acc.name.clone(), (now_ms, r.clone()));
    }
    (now_ms, r)
}

fn fetch_go_limits(acc: &ClaudeAccountCfg) -> Result<GoLimits, String> {
    let key = read_key(acc)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("không dựng được HTTP client: {e}"))?;
    let resp = client
        .get(GO_USAGE_URL)
        .bearer_auth(key.trim())
        // Cloudflare chặn chữ ký mặc định của vài client (đo 12/11: 403 «1010»
        // với Python-urllib) — tự xưng như opencode.
        .header("user-agent", "opencode/2.2.7")
        .send()
        .map_err(|e| {
            format!(
                "không gọi được {GO_USAGE_URL}: {}",
                exec::truncate(&e.to_string(), 160)
            )
        })?;
    let ma = resp.status().as_u16();
    if ma != 200 {
        return Err(format!("{GO_USAGE_URL} trả HTTP {ma}"));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("thân trả về không phải JSON: {e}"))?;
    parse_go_limits(&body)
}

pub const CHATGPT_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

type ChatgptCache = BTreeMap<String, (i64, Result<Value, String>)>;
static CHATGPT_CACHE: std::sync::OnceLock<std::sync::Mutex<ChatgptCache>> =
    std::sync::OnceLock::new();
/// Tuổi tối đa của bản đọc nhớ — cùng nhịp với gói Go.
pub const CHATGPT_CACHE_MS: i64 = 5 * 60_000;

pub fn wham_sang_rate_limits(body: &Value) -> Option<Value> {
    let rl = body.get("rate_limit").filter(|v| v.is_object())?;
    let cua = |w: &Value| -> Value {
        if w.is_null() {
            return Value::Null;
        }
        json!({
            "used_percent": w["used_percent"].as_f64(),
            "window_minutes": w["limit_window_seconds"].as_i64().map(|s| s / 60),
            "resets_at": w["reset_at"].as_i64(),
        })
    };
    let chan = match body["rate_limit_reached_type"].as_str() {
        Some(t) => Value::String(t.to_string()),
        None if rl["limit_reached"].as_bool() == Some(true) => "limit_reached".into(),
        None => Value::Null,
    };
    Some(json!({
        "primary": cua(&rl["primary_window"]),
        "secondary": cua(&rl["secondary_window"]),
        "rate_limit_reached_type": chan,
    }))
}

pub fn chatgpt_rate_limits(acc: &ClaudeAccountCfg, now_ms: i64) -> (i64, Result<Value, String>) {
    let cache = CHATGPT_CACHE.get_or_init(|| std::sync::Mutex::new(BTreeMap::new()));
    if let Ok(m) = cache.lock() {
        if let Some((at, r)) = m.get(&acc.name) {
            if now_ms - at < CHATGPT_CACHE_MS {
                return (*at, r.clone());
            }
        }
    }
    let r = fetch_chatgpt_rate_limits(acc, now_ms);
    if let Err(e) = &r {
        crate::logging::warn(
            "opencode_chatgpt_usage_unreadable",
            json!({ "account": acc.name, "err": e }),
        );
    }
    if let Ok(mut m) = cache.lock() {
        m.insert(acc.name.clone(), (now_ms, r.clone()));
    }
    (now_ms, r)
}

/// `(access, accountID)` của đăng nhập ChatGPT đang bật trong kho opencode — CHỈ ĐỌC.
fn chatgpt_token(acc: &ClaudeAccountCfg, now_ms: i64) -> Result<(String, String), String> {
    let path = db_path(acc);
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("mở {}: {e}", path.display()))?;
    let raw: String = conn
        .query_row(
            "SELECT value FROM credential WHERE integration_id = 'openai' AND active = 1 \
             ORDER BY time_updated DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| {
            "chưa có đăng nhập ChatGPT trong kho opencode — /accounts <tên> -l".to_string()
        })?;
    let v: Value =
        serde_json::from_str(&raw).map_err(|_| "đăng nhập ChatGPT trong kho hỏng".to_string())?;
    if v["type"].as_str() != Some("oauth") {
        return Err("đăng nhập openai không phải OAuth ChatGPT (khoá API?)".into());
    }
    if v["expires"].as_i64().is_some_and(|t| t <= now_ms) {
        return Err(
            "token ChatGPT đã hết hạn — dùng phiên một lượt (opencode tự làm mới) hoặc /accounts <tên> -l"
                .into(),
        );
    }
    let access = v["access"].as_str().filter(|s| !s.is_empty());
    let id = v["metadata"]["accountID"]
        .as_str()
        .filter(|s| !s.is_empty());
    match (access, id) {
        (Some(a), Some(i)) => Ok((a.to_string(), i.to_string())),
        _ => Err("đăng nhập ChatGPT thiếu token hoặc accountID".into()),
    }
}

/// Claims (phần thân, KHÔNG kiểm chữ ký) của một JWT. THUẦN.
pub fn jwt_claims(jwt: &str) -> Option<Value> {
    use base64::Engine;
    let body = jwt.split('.').nth(1)?;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(body.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&raw).ok()
}

/// Email ChatGPT trong claims token opencode (`https://api.openai.com/profile.email`,
/// đo 15/11 trên token acc9). THUẦN.
pub fn email_tu_claims(claims: &Value) -> Option<String> {
    claims["https://api.openai.com/profile"]["email"]
        .as_str()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string)
}

/// Email ChatGPT của hàng opencode — đọc CHỈ-ĐỌC kho opencode, chỉ lấy claim email
/// (token không rời hàm này). `None` = chưa đăng nhập / đọc hỏng (ghi log).
pub fn chatgpt_email(acc: &ClaudeAccountCfg) -> Option<String> {
    let path = db_path(acc);
    let raw: Result<String, String> = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())
    .and_then(|c| {
        c.query_row(
            "SELECT value FROM credential WHERE integration_id = 'openai' AND active = 1 \
             ORDER BY time_updated DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())
    });
    let email = raw
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["access"].as_str().and_then(jwt_claims))
        .and_then(|c| email_tu_claims(&c));
    if email.is_none() {
        crate::logging::warn(
            "opencode_chatgpt_email_unreadable",
            json!({ "account": acc.name, "db": path.display().to_string() }),
        );
    }
    email
}

fn fetch_chatgpt_rate_limits(acc: &ClaudeAccountCfg, now_ms: i64) -> Result<Value, String> {
    let (access, account_id) = chatgpt_token(acc, now_ms)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("không dựng được HTTP client: {e}"))?;
    let resp = client
        .get(CHATGPT_USAGE_URL)
        .bearer_auth(access)
        .header("chatgpt-account-id", account_id)
        .header("accept", "application/json")
        .header("originator", "opencode")
        .send()
        .map_err(|e| {
            format!(
                "không gọi được {CHATGPT_USAGE_URL}: {}",
                exec::truncate(&e.to_string(), 160)
            )
        })?;
    let ma = resp.status().as_u16();
    if ma == 401 || ma == 403 {
        return Err(format!(
            "máy chủ ChatGPT từ chối token (HTTP {ma}) — dùng phiên một lượt để opencode làm mới, hoặc /accounts <tên> -l"
        ));
    }
    if ma != 200 {
        return Err(format!("{CHATGPT_USAGE_URL} trả HTTP {ma}"));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("thân trả về không phải JSON: {e}"))?;
    wham_sang_rate_limits(&body).ok_or_else(|| "thân /wham/usage không có rate_limit".to_string())
}

// ── Cửa sổ ngữ cảnh opencode TỰ KHAI ──────────────────────────────────────────
//
// 🔴 Hà 15/11: *«% trên cửa sổ acc9 thấp nhưng hiện ở lệnh session lại rất cao»*. TUI
// opencode in `tokens / limit.context` với `limit` lấy từ danh sách model SỐNG của dịch
// vụ nền (đo trong mã opencode 2.2.7: `percent: Math.round(l/p.limit.context*100)`).
// Số ấy KHÁC theo provider, kể cả cùng một model — đo 15/11 qua `GET /api/model` của dịch
// vụ acc9: `openai/gpt-6.1-sol` (ChatGPT) = 628 000 · `openai/gpt-6-*` = 400 000 ·
// `opencode/gpt-6.1-sol` (Zen) = 1 050 000. Bảng đoán của huba không có dòng `openai/…`
// ⟹ rơi về 200k ⟹ 118 856 token đọc ra 59 % trong khi TUI in 19 %. Bảng nào cũng trôi;
// số do chính dịch vụ khai mới khớp màn của chủ máy.

/// Bản đọc nhớ cửa sổ theo tài khoản: `(mốc đọc, model → limit.context | lỗi)`.
type CuaSoCache = BTreeMap<String, (i64, Result<BTreeMap<String, u64>, String>)>;
static CUA_SO_CACHE: std::sync::OnceLock<std::sync::Mutex<CuaSoCache>> = std::sync::OnceLock::new();
/// Tuổi tối đa của bản đọc nhớ — danh sách model chỉ đổi khi đăng nhập/cập nhật.
pub const CUA_SO_CACHE_MS: i64 = 10 * 60_000;

/// `limit.context` của MỘT model (`provider/id`) trong thân `GET /api/model`. THUẦN.
pub fn limit_context_tu_api_model(body: &Value, model: &str) -> Option<u64> {
    bang_cua_so_tu_api_model(body).get(model).copied()
}

/// Cả bảng `provider/id → limit.context` của thân `GET /api/model`. THUẦN.
pub fn bang_cua_so_tu_api_model(body: &Value) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for m in body["data"].as_array().into_iter().flatten() {
        let (Some(p), Some(id), Some(n)) = (
            m["providerID"].as_str(),
            m["id"].as_str(),
            m["limit"]["context"].as_u64().filter(|n| *n > 0),
        ) else {
            continue;
        };
        out.insert(format!("{p}/{id}"), n);
    }
    out
}

/// "Đang làm gì" của một phiên opencode — TIÊU ĐỀ do chính phiên đặt
/// (`session_v2.title`, sinh sau câu đầu tiên).
///
/// 🔴 Hà 10/12 (nhờ qua [tfl5/mobile]): 8 phiên tfl5 bị ghim `[tfl5]·<mã>` vì
/// hàng opencode KHÔNG có `doing` (Claude lấy từ `ai-title`, tab Terminal chỉ
/// trả `doing` cho phiên Claude), nên `label_sessions` rơi về mã phiên khi hai
/// phiên trùng dự án. Tiêu đề của opencode chính là lời tự khai tương đương.
/// Rỗng/`(không tên)` ⟹ rỗng: không đoán.
pub fn doing_tu_tieu_de(title: &str) -> String {
    let t = title.trim();
    if t.is_empty() || t == "(không tên)" {
        return String::new();
    }
    t.to_string()
}

/// Chỉ gửi mật khẩu dịch vụ tới MÁY NÀY: `http://127.0.0.1:<cổng>` / `http://localhost:<cổng>`. THUẦN.
pub fn url_cuc_bo(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', '?']).next().unwrap_or("");
    let ten = host.rsplit_once(':').map_or(host, |(h, _)| h);
    matches!(ten, "127.0.0.1" | "localhost")
}

/// Cửa sổ ngữ cảnh mà dịch vụ opencode của tài khoản TỰ KHAI cho `model`. `None` = không
/// hỏi được (dịch vụ chưa chạy, lỗi — đã ghi log) ⟹ người gọi rơi về bảng đoán.
pub fn cua_so_tu_khai(acc: &ClaudeAccountCfg, model: &str, now_ms: i64) -> Option<u64> {
    let cache = CUA_SO_CACHE.get_or_init(|| std::sync::Mutex::new(BTreeMap::new()));
    if let Ok(m) = cache.lock() {
        if let Some((at, r)) = m.get(&acc.name) {
            if now_ms - at < CUA_SO_CACHE_MS {
                return r.as_ref().ok().and_then(|b| b.get(model).copied());
            }
        }
    }
    let r = hoi_bang_cua_so(acc);
    match &r {
        Ok(b) => crate::logging::info(
            "opencode_context_windows_read",
            json!({ "account": acc.name, "so_model": b.len(), "model": model,
                    "context": b.get(model) }),
        ),
        Err(e) => crate::logging::warn(
            "opencode_context_windows_unreadable",
            json!({ "account": acc.name, "err": e,
                    "effect": "% ngữ cảnh rơi về bảng đoán sessions::cua_so" }),
        ),
    }
    let ket = r.as_ref().ok().and_then(|b| b.get(model).copied());
    if let Ok(mut m) = cache.lock() {
        m.insert(acc.name.clone(), (now_ms, r));
    }
    ket
}

/// Hỏi `GET /api/model` của dịch vụ nền opencode ghi trong
/// `~/.opencode-<tên>/state/opencode/service.json` (`url` + `password`, đo 15/11:
/// Basic `opencode:<password>`). Mật khẩu KHÔNG vào log, chỉ đi tới máy này.
///
/// 🔴 opencode 2.x KHÔNG còn `state/opencode/service.json` (đo 07/12: acc9 có
/// `config/opencode/service.json` chỉ mang `password`, không `url`) ⟹ 210 dòng
/// `opencode_context_windows_unreadable` trong ~30 giờ. Cửa thứ hai đọc **danh
/// mục model CLI đã tải sẵn** (`cache/opencode/models.json`, có
/// `providers.<p>.models.<m>.limit.context` — acc9: `opencode-go/deepseek-v4.1-flash`
/// = 1 000 000, đúng số TUI hiện 21% cho 211 K token). Chỉ NÓI khi CẢ HAI trượt.
fn hoi_bang_cua_so(acc: &ClaudeAccountCfg) -> Result<BTreeMap<String, u64>, String> {
    let dich_vu = hoi_bang_cua_so_dichvu(acc);
    let loi_dich_vu = match dich_vu {
        Ok(b) => return Ok(b),
        Err(e) => e,
    };
    let p = crate::accounts::opencode_profile_dir(acc).join("cache/opencode/models.json");
    match bang_cua_so_tu_catalog(&p) {
        Ok(b) => {
            crate::logging::info(
                "opencode_context_windows_from_catalog",
                json!({ "account": acc.name, "path": p.display().to_string(), "so_model": b.len(),
                        "why": "opencode 2.x không có service.json — đọc danh mục model CLI đã tải" }),
            );
            Ok(b)
        }
        Err(e_catalog) => Err(format!("{loi_dich_vu} · {e_catalog}")),
    }
}

/// Bảng cửa sổ ngữ cảnh từ **danh mục model của chính CLI** — thuần, đọc tệp.
///
/// `{"providers": {...}}` (2.x) và dạng phẳng `{<provider>: {models: …}}` (bản
/// cũ) đều nhận: đi qua mọi nhánh mang `models`.
pub fn bang_cua_so_tu_catalog(path: &std::path::Path) -> Result<BTreeMap<String, u64>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("không đọc được {}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} không phải JSON: {e}", path.display()))?;
    let goc = v.get("providers").unwrap_or(&v);
    let mut out = BTreeMap::new();
    if let Some(ds) = goc.as_object() {
        for (provider, pv) in ds {
            let Some(models) = pv.get("models").and_then(Value::as_object) else {
                continue;
            };
            for (id, mv) in models {
                let Some(n) = mv["limit"]["context"].as_u64().filter(|n| *n > 0) else {
                    continue;
                };
                out.insert(format!("{provider}/{id}"), n);
            }
        }
    }
    if out.is_empty() {
        return Err(format!(
            "{} không có model nào mang limit.context",
            path.display()
        ));
    }
    Ok(out)
}

/// Cửa CŨ: dịch vụ nền opencode ≤ 2.1 khai bảng qua `/api/model`.
fn hoi_bang_cua_so_dichvu(acc: &ClaudeAccountCfg) -> Result<BTreeMap<String, u64>, String> {
    let p = crate::accounts::opencode_profile_dir(acc).join("state/opencode/service.json");
    let text =
        std::fs::read_to_string(&p).map_err(|e| format!("không đọc được {}: {e}", p.display()))?;
    let v: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} không phải JSON: {e}", p.display()))?;
    let url = v["url"]
        .as_str()
        .ok_or_else(|| format!("{} thiếu url", p.display()))?;
    if !url_cuc_bo(url) {
        return Err(format!(
            "url dịch vụ không phải máy này ({}) — không gửi mật khẩu",
            exec::truncate(url, 60)
        ));
    }
    let pw = v["password"]
        .as_str()
        .ok_or_else(|| format!("{} thiếu password", p.display()))?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("không dựng được HTTP client: {e}"))?;
    let resp = client
        .get(format!("{}/api/model", url.trim_end_matches('/')))
        .basic_auth("opencode", Some(pw))
        .header("accept", "application/json")
        .send()
        .map_err(|e| {
            format!(
                "không gọi được dịch vụ opencode: {}",
                exec::truncate(&e.to_string(), 120)
            )
        })?;
    let ma = resp.status().as_u16();
    if ma != 200 {
        return Err(format!("dịch vụ opencode trả HTTP {ma} cho /api/model"));
    }
    let body: Value = resp
        .json()
        .map_err(|e| format!("/api/model không trả JSON: {e}"))?;
    let bang = bang_cua_so_tu_api_model(&body);
    if bang.is_empty() {
        return Err("/api/model không có model nào mang limit.context".into());
    }
    Ok(bang)
}

/// Có bảng ấy không. Kho cũ (chưa từng chạy opencode mới) không có
/// `session_v2`; hỏi `sqlite_master` thay vì để câu truy vấn nổ.
fn has_table(conn: &Connection, name: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .map_err(|e| format!("hỏi sqlite_master ({name}): {e}"))
}

/// Một bảng phiên → danh sách. Hai bảng dùng CÙNG tên cột cho 12 cột này, nên
/// chỉ khác tên bảng và điều kiện lọc.
fn query_sessions(
    conn: &Connection,
    path: &Path,
    table: &str,
    extra_where: &str,
    co_project: bool,
) -> Result<Vec<OcSession>, String> {
    // `project.worktree` là nguồn đúng cho nhãn dự án (xem
    // `sessions::opencode_project_label`); kho chưa có bảng ấy thì thôi, không lỗi.
    let (cot, join) = if co_project {
        (
            ", p.worktree",
            " LEFT JOIN project p ON p.id = s.project_id".to_string(),
        )
    } else {
        ("", String::new())
    };
    let sql = format!(
        "SELECT s.id, COALESCE(s.title, ''), s.directory, s.model, \
                s.tokens_input, s.tokens_output, s.tokens_reasoning, \
                s.tokens_cache_read, s.tokens_cache_write, s.cost, \
                s.time_created, s.time_updated{cot} \
         FROM {table} s{join} WHERE s.time_archived IS NULL{extra_where} \
         ORDER BY s.time_updated DESC LIMIT 200"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc schema {} ({table}): {e}", path.display()))?;
    let rows = stmt
        .query_map([], |r| {
            let id: String = r.get(0)?;
            let title: String = r.get(1)?;
            let directory: String = r.get(2)?;
            let model_raw: Option<String> = r.get(3)?;
            let input: i64 = r.get(4).unwrap_or(0);
            let _output: i64 = r.get(5).unwrap_or(0);
            let _reasoning: i64 = r.get(6).unwrap_or(0);
            let cache_read: i64 = r.get(7).unwrap_or(0);
            let cache_write: i64 = r.get(8).unwrap_or(0);
            let cost: f64 = r.get(9).unwrap_or(0.0);
            let created: i64 = r.get(10).unwrap_or(0);
            let updated: i64 = r.get(11).unwrap_or(0);
            let project_dir: Option<String> = if co_project {
                r.get::<_, Option<String>>(12).unwrap_or(None)
            } else {
                None
            };
            Ok(OcSession {
                id,
                title,
                directory,
                idle_ms: None,
                model: parse_model(&model_raw),
                // 🔴 KHÔNG dùng `tokens_*` của bảng session: đó là SỐ CỘNG DỒN
                // của cả phiên (đo 12/11: input 365 488 · cache.read 72 256 512
                // ⇒ 72,6 M "token ngữ cảnh" trong khi opencode hiện 35%). Ngữ
                // cảnh HIỆN TẠI đọc từ `tokens` của lượt assistant cuối
                // (`fill_last_turns_v2`); đây chỉ là giá trị dự phòng.
                context_tokens: 0,
                cum_tokens: input.max(0) as u64
                    + cache_read.max(0) as u64
                    + cache_write.max(0) as u64,
                cost_usd: cost,
                created_ms: created,
                updated_ms: updated,
                last_text: None,
                last_role: None,
                first_prompt: None,
                project_dir,
                tail: String::new(),
                head: String::new(),
                busy: None,
                busy_ms: None,
                last_error: None,
                running_tool: None,
                subagents_busy: 0,
            })
        })
        .map_err(|e| format!("truy vấn {} ({table}): {e}", path.display()))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| format!("đọc hàng {} ({table}): {e}", path.display()))?);
    }
    Ok(out)
}

/// Điền chữ của lượt assistant cuối — hai truy vấn cho CẢ tập, không N+1.
///
/// Không dùng JSON1 của SQLite: `message.data`/`part.data` là JSON nhưng ta
/// parse bằng serde, nên cổng không phụ thuộc cờ biên dịch của SQLite.
fn fill_last_turns(conn: &Connection, sessions: &mut [OcSession]) -> Result<(), String> {
    use rusqlite::params_from_iter;
    if sessions.is_empty() {
        return Ok(());
    }
    // Kho của lược đồ MỚI không có `message`/`part`; thiếu bảng là "không có gì
    // để đọc ở đây", không phải lỗi. (Đo 12/11: bài kiểm v2 đỏ vì câu này.)
    if !has_table(conn, "message")? {
        return Ok(());
    }
    if !has_table(conn, "part")? {
        return Ok(());
    }
    let ids: Vec<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
    let ph = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT session_id, id, data FROM (              SELECT session_id, id, data,                     ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY time_created DESC) rn              FROM message WHERE session_id IN ({ph})          ) WHERE rn <= 4"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc message: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(ids.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("truy vấn message: {e}"))?;
    let mut last_assistant: BTreeMap<String, (String, String)> = BTreeMap::new();
    for row in rows {
        let (sid, mid, data) = row.map_err(|e| format!("đọc message: {e}"))?;
        if last_assistant.contains_key(&sid) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        let role = v.get("role").and_then(Value::as_str).unwrap_or("");
        if role == "assistant" {
            last_assistant.insert(sid, (mid, role.to_string()));
        }
    }
    if last_assistant.is_empty() {
        return Ok(());
    }
    let mids: Vec<&str> = last_assistant.values().map(|(m, _)| m.as_str()).collect();
    let ph2 = vec!["?"; mids.len()].join(",");
    let sql2 = format!(
        "SELECT message_id, data FROM part WHERE message_id IN ({ph2}) ORDER BY time_created ASC"
    );
    let mut stmt2 = conn.prepare(&sql2).map_err(|e| format!("đọc part: {e}"))?;
    let rows2 = stmt2
        .query_map(params_from_iter(mids.iter()), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| format!("truy vấn part: {e}"))?;
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    for row in rows2 {
        let (mid, data) = row.map_err(|e| format!("đọc part: {e}"))?;
        let Ok(v) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        if v.get("type").and_then(Value::as_str) != Some("text") {
            continue;
        }
        let Some(t) = v.get("text").and_then(Value::as_str) else {
            continue;
        };
        let t = t.trim();
        if t.is_empty() {
            continue;
        }
        let e = texts.entry(mid).or_default();
        if !e.is_empty() {
            e.push('\n');
        }
        e.push_str(t);
    }
    for s in sessions.iter_mut() {
        if let Some((mid, role)) = last_assistant.get(&s.id) {
            s.last_text = texts.get(mid).cloned().filter(|t| !t.trim().is_empty());
            s.last_role = Some(role.clone());
        }
    }
    Ok(())
}

/// Điền chữ của lượt assistant cuối cho lược đồ MỚI (`session_v2`).
///
/// Ở đó nội dung KHÔNG nằm trong `part` như bảng cũ mà trong một cột `data` của
/// `session_message`, mang cả message: `content: [{type:"text"|"reasoning"|"tool"}]`.
/// Nên "lượt assistant cuối" phải là lượt CUỐI CÓ CHỮ: lượt cuối cùng thường là
/// toàn `reasoning`/`tool`, và lấy nó sẽ ra preview rỗng — rồi `/ask` lại tưởng
/// phiên chưa nói bao giờ.
///
/// Chỉ điền cho phiên còn trống: hàng `session` cũ (nếu có) đã có đường của nó.
fn fill_last_turns_v2(conn: &Connection, sessions: &mut [OcSession]) -> Result<(), String> {
    use rusqlite::params_from_iter;
    if !has_table(conn, "session_message")? {
        return Ok(());
    }
    let ids: Vec<&str> = sessions
        .iter()
        .filter(|s| s.last_text.is_none())
        .map(|s| s.id.as_str())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let ph = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT session_id, data FROM session_message \
         WHERE type = 'assistant' AND session_id IN ({ph}) ORDER BY seq DESC"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("đọc session_message: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(ids.iter()), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| format!("truy vấn session_message: {e}"))?;
    let mut xong: BTreeMap<String, String> = BTreeMap::new();
    // Ngữ cảnh HIỆN TẠI = `tokens` của lượt assistant mới nhất ĐÃ KHÉP (có
    // `finish`); cột `tokens_*` của bảng session là số CỘNG DỒN cả phiên.
    let mut ngu_canh: BTreeMap<String, u64> = BTreeMap::new();
    for row in rows {
        let (sid, data) = row.map_err(|e| format!("đọc session_message: {e}"))?;
        let Ok(v) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        if !ngu_canh.contains_key(&sid) {
            if let Some(t) = v.get("tokens") {
                let so = |k: &str| t.get(k).and_then(Value::as_u64).unwrap_or(0);
                let cache = t.get("cache");
                let doc = cache
                    .and_then(|c| c.get("read"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let ghi = cache
                    .and_then(|c| c.get("write"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let tong = so("input") + doc + ghi;
                if tong > 0 {
                    ngu_canh.insert(sid.clone(), tong);
                }
            }
        }
        if xong.contains_key(&sid) {
            continue;
        }
        let Some(items) = v.get("content").and_then(Value::as_array) else {
            continue;
        };
        let mut text = String::new();
        for it in items {
            if it.get("type").and_then(Value::as_str) != Some("text") {
                continue;
            }
            let Some(t) = it.get("text").and_then(Value::as_str) else {
                continue;
            };
            let t = t.trim();
            if t.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(t);
        }
        if !text.is_empty() {
            xong.insert(sid, text);
        }
    }
    for s in sessions.iter_mut() {
        if let Some(n) = ngu_canh.get(&s.id) {
            s.context_tokens = *n;
        }
        if let Some(t) = xong.get(&s.id) {
            if s.last_text.is_none() {
                s.last_text = Some(t.clone());
                s.last_role = Some("assistant".into());
            }
        }
    }
    Ok(())
}

/// Đếm phiên trong sổ — dùng cho chẩn đoán, không phải "phiên đang sống".
pub fn count_sessions(acc: &ClaudeAccountCfg) -> Result<usize, String> {
    read_sessions(acc).map(|v| v.len())
}

/// `{"id":"deepseek-v4.1-flash","providerID":"opencode-go"}` → `opencode-go/deepseek-v4.1-flash`.
///
/// Trả `None` khi cột model trống hoặc không phải JSON — KHÔNG bịa tên model.
pub fn parse_model(raw: &Option<String>) -> Option<String> {
    let raw = raw.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let v: Value = serde_json::from_str(raw).ok()?;
    let id = v.get("id").and_then(Value::as_str)?.trim();
    let provider = v
        .get("providerID")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if id.is_empty() {
        return None;
    }
    Some(if provider.is_empty() {
        id.to_string()
    } else {
        format!("{provider}/{id}")
    })
}

// ── Cửa sổ ↔ phiên ─────────────────────────────────────────────────────────

/// Một phiên đã được huba mở trong một cửa sổ Terminal nào.
///
/// opencode không ghi pid/tty vào sổ của nó, nên liên kết này do HUB A ghi lúc
/// mở cửa sổ. Nó nằm TRONG phân vùng của tài khoản (`huba/windows.json`), nên
/// hai tài khoản không bao giờ chung một tên phiên.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowBinding {
    pub window: i64,
    pub tty: String,
    pub at_ms: i64,
    /// Thư mục huba mở cửa sổ — cần cho hàng [`phien_cho_cau_dau`], thứ CHƯA có
    /// hàng nào trong kho để đọc `directory`. Tệp ghi trước 13/11 không có ⟹ `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
}

/// Id phiên opencode do HUBA đặt trước, cùng khuôn opencode tự sinh.
///
/// 🔴 Vì sao (Ubuntu 13/11): `/new -a acc8` không đề bài thì opencode CHƯA có
/// phiên nào — nó chỉ sinh phiên ở câu đầu tiên — nên huba không có id để ghi
/// liên kết cửa sổ. Từ bản vá phiên ma 12/11, hàng không liên kết bị ẩn ⟹ phiên
/// ấy KHÔNG BAO GIỜ lên danh sách (chú thích cũ hứa «tự lên khi gõ câu đầu»).
/// Ghép muộn theo «thư mục + giờ» thì mơ hồ: Quang mở 3 cửa sổ cùng thư mục.
/// opencode 2.2.7 có `--session <id>` = *"continue, or create if it does not
/// exist"*; ĐO trong hồ sơ tạm: TUI hỏi `GET /api/session/<id>` ⟹ 404, và câu
/// đầu tiên sinh phiên mang ĐÚNG id ấy. Nên biết id ngay lúc mở, như `--resume`.
///
/// Khuôn: `ses_` + 12 hex (48 bit thấp của `!(ms·0x1000 + đếm)` — sắp giảm dần
/// theo giờ như id thật, đối chiếu `ses_e2d1955d…` trong kho Ubuntu) + 14 base62.
pub fn tao_id_phien(now_ms: i64) -> String {
    use std::hash::{BuildHasher, Hasher};
    static DEM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dem = DEM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let n = (now_ms.max(0) as u64)
        .wrapping_mul(0x1000)
        .wrapping_add(dem & 0xfff);
    let thoi_gian = !n & 0xffff_ffff_ffff;
    const B62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    // `RandomState` lấy hạt từ hệ điều hành — đủ để hai lần mở không trùng,
    // không cần thêm crate (Cargo chạy `--offline`).
    let mut duoi = String::with_capacity(14);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(dem);
    h.write_i64(now_ms);
    let mut r = h.finish();
    for i in 0..14 {
        if i == 7 {
            let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
            h2.write_u64(r);
            r = h2.finish();
        }
        duoi.push(B62[(r % 62) as usize] as char);
        r /= 62;
    }
    format!("ses_{thoi_gian:012x}{duoi}")
}

/// Hàng «phiên chờ câu đầu»: liên kết huba đã ghi cho một id đặt trước
/// ([`tao_id_phien`]) mà kho CHƯA có hàng, và TUI ở tty ấy còn sống.
///
/// Không có hàng này thì cửa sổ vừa mở chỉ lên dạng `win-<tty>`, con trỏ trỏ
/// vào cái tên ấy, và câu đầu tiên sinh phiên `ses_…` làm hàng trần biến mất —
/// con trỏ treo. Có nó thì MỘT id đi suốt đời phiên.
///
/// Ba luật, đều fail-closed (thà không bịa hàng):
/// * `tui_song = None` (`ps` mù) ⟹ rỗng — không phân biệt được sống/chết.
/// * chỉ id khuôn opencode, tty khác rỗng và có TUI sống.
/// * tty là của liên kết MỚI NHẤT trên nó ([`tty_cua_lien_ket_moi_nhat`]) —
///   tty được dùng lại (luật 11b), liên kết cũ không được mượn TUI mới.
pub fn phien_cho_cau_dau(
    bindings: &BTreeMap<String, WindowBinding>,
    kho_ids: &std::collections::HashSet<String>,
    tui_song: Option<&std::collections::HashSet<String>>,
) -> Vec<(String, WindowBinding)> {
    let Some(song) = tui_song else {
        return Vec::new();
    };
    bindings
        .iter()
        .filter(|(id, _)| id.starts_with("ses_") && !kho_ids.contains(*id))
        .filter(|(_, b)| {
            let t = b.tty.trim_start_matches("/dev/");
            !t.is_empty() && song.contains(t)
        })
        .filter(|(id, b)| tty_cua_lien_ket_moi_nhat(bindings, id, b))
        .map(|(id, b)| (id.clone(), b.clone()))
        .collect()
}

/// Liên kết `id → b` có phải liên kết MỚI NHẤT trên tty của nó không.
///
/// Cùng một `pts/1` lần lượt mang nhiều cửa sổ; liên kết cũ hơn trên tty ấy là
/// phiên đã rời cửa sổ, dù TUI hiện ở đó còn sống. Bằng giờ ⟹ id lớn hơn thắng
/// (thứ tự cố định, không phụ thuộc thứ tự đọc).
pub fn tty_cua_lien_ket_moi_nhat(
    bindings: &BTreeMap<String, WindowBinding>,
    id: &str,
    b: &WindowBinding,
) -> bool {
    let t = b.tty.trim_start_matches("/dev/");
    !bindings.iter().any(|(k, o)| {
        k != id
            && o.tty.trim_start_matches("/dev/") == t
            && (o.at_ms > b.at_ms || (o.at_ms == b.at_ms && k.as_str() > id))
    })
}

/// tty này đã có CHỦ ở tài khoản khác chưa — so liên kết mới nhất của CẢ các
/// tài khoản (`chu` = tty → (tài khoản, mốc)).
///
/// 🔴 Hà 07/12 (*"Sao không thể hiện tình trạng đang chạy của phiên"*): acc9 là
/// bản sao của acc8 nên hai `windows.json` cùng nhớ ttys000/ttys001/ttys004.
/// Xét riêng từng tài khoản, hàng ma của acc8 "sống" chỉ vì tty ấy có TUI thật
/// của acc9 — và nó đè đúng phiên đang chạy của acc9. Một tty chỉ thuộc MỘT
/// cửa sổ, nên liên kết mới nhất thắng xuyên tài khoản.
pub fn tty_thuoc_tai_khoan_khac(
    chu: &BTreeMap<String, (String, i64)>,
    tty: &str,
    tai_khoan: &str,
) -> bool {
    chu.get(tty.trim_start_matches("/dev/"))
        .is_some_and(|(cua, _)| cua != tai_khoan)
}

/// Bản đồ TOÀN MÁY `tty → session_id` của các TUI `opencode` đang sống, ghép
/// từ `--session <id>` trong argv (cùng phép đọc với [`lien_ket_thieu`]).
///
/// 🔴 Vì sao phải có, dù đã có [`tty_thuoc_tai_khoan_khac`] (đo 10/12 22:4x):
/// `windows.json` là TRÍ NHỚ của huba cho MỘT tài khoản; TUI đang chạy là sự
/// thật của cả máy. Ba hàng acc8 chết từ 13–21/11 vẫn hiện «đang sống» vì
/// `pts/8`/`pts/2`/`pts/24` nay thuộc phiên acc9 — mà bản cài lúc ấy chỉ so
/// liên kết TRONG CÙNG tài khoản. Bản đồ này độc lập với `windows.json`: TUI
/// khai phiên nào thì tty ấy thuộc phiên ấy, bất kể sổ liên kết nói gì.
///
/// Ba luật, đều không bịa:
/// * TUI không có `--session` (cửa sổ mở trước bản vá 13/11) không vào bản đồ
///   — không suy được nó là phiên nào thì không ẩn hàng nào (luật 11b).
/// * Hai TUI khác phiên trên CÙNG một tty là mâu thuẫn: bỏ tty ấy khỏi bản đồ
///   và nói ra, thay vì chọn bừa một chủ rồi ẩn oan phiên thật.
/// * `ps` mù ⟹ người gọi truyền danh sách rỗng, bản đồ rỗng.
pub fn phien_theo_tty(tuis: &[(String, String)]) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    let mut xung_dot: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (tty, command) in tuis {
        let t = tty.trim_start_matches("/dev/");
        if t.is_empty() {
            continue;
        }
        let Some(id) = session_trong_argv(command) else {
            continue;
        };
        if xung_dot.contains(t) {
            continue;
        }
        match m.get(t) {
            Some(cu) if cu != &id => {
                crate::logging::warn(
                    "opencode_tty_hai_phien",
                    json!({ "tty": t, "a": cu, "b": id,
                            "effect": "không ẩn hàng nào theo argv ở tty này" }),
                );
                m.remove(t);
                xung_dot.insert(t.to_string());
            }
            Some(_) => {}
            None => {
                m.insert(t.to_string(), id);
            }
        }
    }
    m
}

/// Hàng phiên `id` đang đứng trên `tty` có bị một phiên KHÁC giữ không — bất kể
/// tài khoản (bản đồ từ [`phien_theo_tty`]).
pub fn tty_bi_phien_khac_giu(chu: &BTreeMap<String, String>, tty: &str, id: &str) -> bool {
    chu.get(tty.trim_start_matches("/dev/"))
        .is_some_and(|khac| khac != id)
}

pub fn session_trong_argv(command: &str) -> Option<String> {
    let mut it = command.split_whitespace();
    while let Some(t) = it.next() {
        if t == "--session" {
            let id = it.next()?.trim_matches(|c| c == '\'' || c == '"');
            return id.starts_with("ses_").then(|| id.to_string());
        }
    }
    None
}

/// Tuổi tối đa của một phiên để được ghép với cửa sổ bằng ĐỀ BÀI.
///
/// Cửa sổ mở bằng `--prompt` thì phiên sinh ra trong vài giây; một phiên cập
/// nhật cách đây 6 giờ trở lên không thể là phiên của cửa sổ VỪA mở — nó chỉ là
/// bản sao cũ trùng đoạn mở đầu (ca 07/12: phiên ma 25 ngày).
pub const BIND_DE_MOI_MS: i64 = 6 * 60 * 60 * 1000;

/// Liên kết còn THIẾU, đọc từ TUI đang sống: `(id, tty)` cho mỗi TUI mang
/// `--session <id>` mà id đã có trong kho của tài khoản này và chưa có liên kết.
///
/// 🔴 Quang 13/11 (mac): phiên acc8 treo bảng hỏi mà huba không báo, không đọc
/// được màn. Cửa sổ do `acc-mo-vai.sh` mở qua `huba lenh-mo` — huba chỉ IN dòng
/// lệnh, không phải nó mở cửa sổ, nên không có lúc nào ghi `windows.json` như
/// `/new` ⟹ phiên bị ẩn (luật phiên ma), chỉ còn hàng `win-<tty>`. Nay `lenh-mo`
/// đặt trước id, và mỗi vòng huba tự ghép từ `ps`.
///
/// Fail-closed: id không có trong kho của tài khoản này (TUI của tài khoản khác,
/// hoặc chưa gửi câu đầu) ⟹ bỏ; hai TUI mang cùng id ⟹ bỏ cả hai; đã có liên
/// kết ⟹ không đè (liên kết `/new` / `--resume` ghi lúc mở là nguồn đúng hơn).
///
/// Cửa sổ mở TRƯỚC bản vá ấy (không `--session`, chỉ `--prompt`): Quang 13/11
/// *"rất nhiều phiên đang chạy acc8 nhưng danh sách phiên lại không có"* — đo:
/// ttys004 · ttys011 chỉ lên dạng `win-<tty>`. Ghép bằng đề bài: chữ sau
/// `--prompt` (dòng lệnh huba dựng luôn để nó CUỐI) khớp NGUYÊN VĂN câu user đầu
/// tiên của đúng MỘT phiên chưa liên kết (`cau_dau`, khoảng trắng chuẩn hoá).
/// Một đề bài ↔ nhiều cửa sổ hoặc nhiều phiên ⟹ không ghép.
///
/// 🔴 **Đề bài chỉ ghép với phiên VỪA SỐNG** (`cap_nhat_ms`, 6 giờ) — Hà 07/12:
/// *"Sao không thể hiện tình trạng đang chạy của phiên"*, ảnh tin gim đọc `💤`
/// cho một phiên đang chạy. Đo: `ps` trên macOS KHÔNG trả argv thật — opencode
/// viết lại tiêu đề tiến trình thành **đoạn đầu** của đề bài (`--prompt huba\012\012TRƯỚC KHI LÀM: … ngữ cảnh.`,
/// 259 byte) trong khi câu đầu trong kho dài 972 byte. Khớp nguyên văn vì thế
/// trượt phiên THẬT, rồi khớp đúng một phiên **ma 25 ngày** (bản sao acc8, câu
/// đầu tình cờ đúng bằng đoạn ấy) ⟹ ghi liên kết sai tài khoản, và vì liên kết
/// ấy mới hơn 2 giây nên luật "tty dùng lại" ẩn luôn phiên đang chạy.
/// Hai vế, cả hai đều fail-closed: ① ứng viên phải có `time_updated` trong
/// [`BIND_DE_MOI_MS`] — "vừa mở cửa sổ bằng đề bài" thì phiên sinh ra cũng vừa
/// cập nhật, phiên ma 25 ngày không thể; ② khớp NGUYÊN VĂN trước, không có thì
/// khớp **tiền tố** duy nhất (cửa cho tiêu đề bị cắt), vẫn mơ hồ ⟹ không ghép.
pub fn lien_ket_thieu(
    tuis: &[(String, String)],
    bindings: &BTreeMap<String, WindowBinding>,
    kho_ids: &std::collections::HashSet<String>,
    cau_dau: &BTreeMap<String, String>,
    cap_nhat_ms: &BTreeMap<String, i64>,
    now_ms: i64,
) -> Vec<(String, String)> {
    let gon = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    // Ứng viên ghép-theo-đề-bài: chưa có liên kết VÀ vừa sống. Không rõ tuổi
    // (không có trong bản đồ) = KHÔNG chứng minh được là mới ⟹ loại.
    let con_ung = |id: &str| {
        kho_ids.contains(id)
            && !bindings.contains_key(id)
            && cap_nhat_ms
                .get(id)
                .is_some_and(|t| now_ms.saturating_sub(*t) <= BIND_DE_MOI_MS)
    };
    let mut theo_id: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut theo_de: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (tty, command) in tuis {
        let t = tty.trim_start_matches("/dev/");
        if !crate::sessions::is_real_tty(t) {
            continue;
        }
        if let Some(id) = session_trong_argv(command) {
            theo_id.entry(id).or_default().push(t.to_string());
        } else if let Some((_, de)) = command.split_once(" --prompt ") {
            let de = gon(de);
            if !de.is_empty() {
                theo_de.entry(de).or_default().push(t.to_string());
            }
        }
    }
    let mut out: Vec<(String, String)> = theo_id
        .into_iter()
        .filter(|(id, _)| kho_ids.contains(id) && !bindings.contains_key(id))
        .filter_map(|(id, ttys)| match ttys.as_slice() {
            [mot] => Some((id, mot.clone())),
            _ => {
                crate::logging::warn(
                    "opencode_bind_argv_ambiguous",
                    json!({ "session": id, "ttys": ttys,
                            "effect": "không ghép — hai cửa sổ mang cùng một id" }),
                );
                None
            }
        })
        .collect();
    if theo_de.is_empty() {
        return out;
    }
    let ung: Vec<(String, String, String)> = cau_dau
        .iter()
        .filter(|(id, _)| con_ung(id))
        .map(|(id, cau)| (gon(cau), gon(&vis_ps(cau)), id.clone()))
        .collect();
    // Cửa sổ ĐÃ có liên kết của phiên KHÁC (tty dùng lại): liên kết cũ đó có thể
    // là phiên đã rời cửa sổ — luật "liên kết mới nhất" sẽ tự nhường. Ghi lại
    // việc thay để không ai phải đoán về sau.
    let chu_cu = |tty: &str| {
        bindings
            .iter()
            .find(|(_, b)| b.tty.trim_start_matches("/dev/") == tty)
            .map(|(id, _)| id.clone())
    };
    for (de, ttys) in theo_de {
        // ① NGUYÊN VĂN (hai dạng: `/proc` giữ xuống dòng thật, `ps` macOS mã hoá).
        let mut khop: Vec<&str> = ung
            .iter()
            .filter(|(tho, vis, _)| *tho == de || *vis == de)
            .map(|(_, _, id)| id.as_str())
            .collect();
        // ② TIỀN TỐ — cửa cho tiêu đề tiến trình bị cắt (macOS/opencode). Chỉ
        // nhận khi đoạn argv đủ dài để không phải một cụm chung chung.
        if khop.is_empty() && de.chars().count() >= 40 {
            khop = ung
                .iter()
                .filter(|(tho, vis, _)| tho.starts_with(&de) || vis.starts_with(&de))
                .map(|(_, _, id)| id.as_str())
                .collect();
            if !khop.is_empty() {
                crate::logging::info(
                    "opencode_bind_de_theo_tien_to",
                    json!({ "de_len": de.chars().count(), "sessions": khop }),
                );
            }
        }
        match (ttys.as_slice(), khop.as_slice()) {
            ([tty], [id]) => {
                if let Some(cu) = chu_cu(tty).filter(|cu| cu != id) {
                    crate::logging::info(
                        "opencode_bind_de_thay_lien_ket_cu",
                        json!({ "tty": tty, "session": id, "cu": cu,
                                "why": "cửa sổ đổi phiên — liên kết mới nhất thắng" }),
                    );
                }
                out.push((id.to_string(), tty.clone()))
            }
            (_, []) => crate::logging::info(
                "opencode_bind_de_khong_khop",
                json!({ "de_len": de.chars().count(), "ttys": ttys,
                        "why": "không phiên nào vừa mới sống khớp đề bài (hoặc đề bài chỉ khớp phiên cũ)" }),
            ),
            (ttys, ids) => crate::logging::warn(
                "opencode_bind_prompt_ambiguous",
                json!({ "ttys": ttys, "sessions": ids,
                        "effect": "không ghép — một đề bài khớp nhiều cửa sổ hoặc nhiều phiên" }),
            ),
        }
    }
    out
}

/// Một chuỗi như `ps -ww -o command=` của macOS IN nó trong argv. Đo 16/11 (macOS 26,
/// `perl -e 'sleep 4' …`): xuống dòng ⟹ `\012`, tab ⟹ `\011`, CR ⟹ `^M`; dấu `\` thật
/// GIỮ NGUYÊN (không nhân đôi) — nên `\012` chữ và xuống dòng KHÔNG phân biệt được từ
/// argv, phải mã hoá phía kho chứ không giải mã phía argv. Ký tự điều khiển khác chưa
/// đo ⟹ để nguyên (lệch thì không ghép — an toàn). THUẦN.
pub fn vis_ps(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\012"),
            '\t' => out.push_str("\\011"),
            '\r' => out.push_str("^M"),
            _ => out.push(c),
        }
    }
    out
}

pub fn bindings_path(acc: &ClaudeAccountCfg) -> PathBuf {
    profile_dir(acc).join("huba").join("windows.json")
}

pub fn read_bindings(acc: &ClaudeAccountCfg) -> Result<BTreeMap<String, WindowBinding>, String> {
    let p = bindings_path(acc);
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("đọc {}: {e}", p.display())),
    };
    serde_json::from_str(&text).map_err(|e| {
        format!(
            "{} không phải JSON hợp lệ: {e} — KHÔNG ghi đè, sửa/xoá tay trước",
            p.display()
        )
    })
}

/// Ghi một liên kết phiên → cửa sổ. Ghi tmp + rename, không để tệp nửa vời.
pub fn write_binding(
    acc: &ClaudeAccountCfg,
    session_id: &str,
    window: i64,
    tty: &str,
    dir: Option<&str>,
) -> Result<(), String> {
    let p = bindings_path(acc);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("tạo {}: {e}", dir.display()))?;
    }
    let mut all = read_bindings(acc)?;
    all.insert(
        session_id.to_string(),
        WindowBinding {
            window,
            tty: tty.to_string(),
            at_ms: chrono::Utc::now().timestamp_millis(),
            dir: dir.map(str::to_string),
        },
    );
    let text =
        serde_json::to_string_pretty(&all).map_err(|e| format!("dựng JSON liên kết: {e}"))? + "\n";
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("ghi {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &p).map_err(|e| format!("đổi tên vào {}: {e}", p.display()))?;
    Ok(())
}

/// Phiên MỚI NHẤT sinh sau mốc `since_ms` trong đúng thư mục ấy.
///
/// Nhiều hơn một ứng viên ⇒ `None` và một dòng log: hai phiên cùng thư mục mở
/// trong cùng một khoảng thì không có phép đo nào tách được chúng, và ghép bừa
/// là gõ vào việc của phiên khác. Fail-closed.
pub fn newest_session_since(
    acc: &ClaudeAccountCfg,
    dir: &Path,
    since_ms: i64,
) -> Result<Option<OcSession>, String> {
    let wanted = dir.to_string_lossy();
    let mut hits: Vec<OcSession> = read_sessions(acc)?
        .into_iter()
        .filter(|s| s.created_ms >= since_ms && s.directory == wanted)
        .collect();
    hits.sort_by_key(|s| s.created_ms);
    match hits.len() {
        0 => Ok(None),
        1 => Ok(hits.pop()),
        n => {
            crate::logging::warn(
                "opencode_bind_ambiguous",
                json!({ "account": acc.name, "dir": wanted, "count": n,
                        "effect": "không gắn cửa sổ vào phiên nào — tránh gõ nhầm phiên" }),
            );
            Ok(None)
        }
    }
}

// ── /ask + /handover ───────────────────────────────────────────────────────

/// Kết quả một lượt fork opencode, đã đọc từ luồng JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct ForkAnswer {
    pub new_session_id: String,
    pub text: String,
    pub cost_usd: f64,
}

/// Đọc luồng `opencode run --format json` (mỗi dòng một object).
///
/// Bốn thứ phải đúng, và mỗi thứ là một cách hỏng đã gặp ở CLI Claude:
/// * chỉ lấy `type == "text"` — `step_start`/`step_finish` không phải câu trả lời;
/// * `sessionID` phải là id MỚI (fork), không phải id gốc;
/// * cộng `cost` của mọi `step_finish`;
/// * dòng hỏng thì BỎ QUA nhưng đếm — một luồng toàn dòng hỏng không được đọc
///   thành "câu trả lời rỗng".
pub fn parse_run_stream(stdout: &str, source_id: &str) -> Result<ForkAnswer, String> {
    let mut text = String::new();
    let mut new_id = String::new();
    let mut cost = 0.0f64;
    let mut lines = 0usize;
    let mut bad = 0usize;
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        lines += 1;
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            bad += 1;
            continue;
        };
        if let Some(sid) = v.get("sessionID").and_then(Value::as_str) {
            if sid != source_id {
                new_id = sid.to_string();
            }
        }
        match v.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = v
                    .get("part")
                    .and_then(|p| p.get("text"))
                    .and_then(Value::as_str)
                {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(t);
                }
            }
            Some("step_finish") => {
                if let Some(c) = v
                    .get("part")
                    .and_then(|p| p.get("cost"))
                    .and_then(Value::as_f64)
                {
                    cost += c;
                }
            }
            _ => {}
        }
    }
    if lines > 0 && bad == lines {
        return Err(format!("luồng JSON toàn dòng hỏng ({bad}/{lines})"));
    }
    if new_id.is_empty() {
        return Err(format!(
            "không nhận được session id mới từ fork (nguồn {source_id}, {lines} dòng)"
        ));
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("fork xong nhưng không có chữ trả lời".into());
    }
    Ok(ForkAnswer {
        new_session_id: new_id,
        text,
        cost_usd: cost,
    })
}

/// Chạy một lượt fork trên phiên opencode — nguồn KHÔNG bị chạm.
///
/// `account_call` là cửa duy nhất: nó mang theo dòng launch (phân vùng, khoá,
/// model) và chạy qua `/bin/zsh` nên không phải chép lại cách nạp env. Agent
/// `huba-fork` (khai trong `OPENCODE_CONFIG_CONTENT`) khoá quyền ghi.
pub fn fork_call(
    cfg: &crate::config::Config,
    acc: &ClaudeAccountCfg,
    source_id: &str,
    cwd: &Path,
    prompt: &str,
) -> Result<ForkAnswer, String> {
    let args: Vec<&str> = vec![
        "run",
        "--format",
        "json",
        "--session",
        source_id,
        "--fork",
        "--agent",
        "huba-fork",
        prompt,
    ];
    let (prog, argv) = crate::sessions::account_call(cfg, Some(&acc.name), &args);
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = exec::run(
        &prog,
        &argv,
        RunOpts {
            cwd: cwd.is_dir().then_some(cwd),
            timeout: Some(Duration::from_secs(cfg.call.timeout_sec)),
            ..Default::default()
        },
    )
    .map_err(|e| format!("chạy opencode fork: {e}"))?;
    if out.timed_out {
        return Err(format!("quá {}s", cfg.call.timeout_sec));
    }
    if out.code != Some(0) {
        return Err(format!(
            "opencode exit {:?}: {}",
            out.code,
            exec::truncate(out.stderr.trim(), 300)
        ));
    }
    parse_run_stream(&out.stdout, source_id)
}

// ── Máy chủ dịch vụ mang cấu hình CŨ ──────────────────────────────────────
//
// TUI `opencode` 2.x không tự chạy một mình: lần đầu nó dựng `opencode serve
// --service` cho phân vùng (XDG_CONFIG_HOME) rồi NỐI vào; dịch vụ sống tiếp sau
// khi TUI thoát, và giữ nguyên `OPENCODE_CONFIG_CONTENT` lúc dựng. Đo 13/11 trên
// Ubuntu: dịch vụ pid 13351 dựng 09:32 (chưa có `kem`), `/new` lúc 09:57 truyền
// cấu hình MỚI đúng (`/proc/<tui>/environ` có `kem/bin/project-agent`) mà màn vẫn
// «1 MCP failed · 1 plugin failed» — TUI chỉ nối vào dịch vụ cũ. Cấu hình đổi
// (plugin, MCP, bức tường quyền) không bao giờ tới phiên mới cho tới khi dịch vụ chết.

/// Phán quyết cho một tiến trình khi `/new` sắp mở phân vùng `profile_cfg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DichVu {
    /// Không phải dịch vụ của phân vùng này.
    KhongLienQuan,
    /// Dịch vụ của phân vùng này, cùng cấu hình — để yên.
    Khop,
    /// Dịch vụ của phân vùng này, cấu hình KHÁC (hoặc không đọc ra) — phải dựng lại.
    Lech,
}

/// Thuần: `argv` + biến môi trường của một tiến trình ⟹ [`DichVu`]. So cấu hình
/// bằng JSON đã PHÂN TÍCH (thứ tự khoá không phải sự khác biệt).
pub fn xet_dich_vu(
    argv: &[String],
    env: &BTreeMap<String, String>,
    profile_cfg: &str,
    noi_dung: &Value,
) -> DichVu {
    let la_opencode = argv
        .first()
        .and_then(|a| Path::new(a).file_name())
        .is_some_and(|n| n == "opencode");
    let la_dich_vu = argv.iter().any(|a| a == "serve") && argv.iter().any(|a| a == "--service");
    if !la_opencode || !la_dich_vu {
        return DichVu::KhongLienQuan;
    }
    if env.get("XDG_CONFIG_HOME").map(String::as_str) != Some(profile_cfg) {
        return DichVu::KhongLienQuan;
    }
    match env
        .get("OPENCODE_CONFIG_CONTENT")
        .and_then(|c| serde_json::from_str::<Value>(c).ok())
    {
        Some(v) if &v == noi_dung => DichVu::Khop,
        _ => DichVu::Lech,
    }
}

/// TUI (không phải dịch vụ) của cùng phân vùng — còn TUI thì giết dịch vụ là cắt phiên đang sống.
pub fn la_tui_cua(argv: &[String], env: &BTreeMap<String, String>, profile_cfg: &str) -> bool {
    argv.first()
        .and_then(|a| Path::new(a).file_name())
        .is_some_and(|n| n == "opencode")
        && !argv.iter().any(|a| a == "serve" || a == "run")
        && env.get("XDG_CONFIG_HOME").map(String::as_str) == Some(profile_cfg)
}

#[cfg(target_os = "linux")]
fn doc_proc(pid: i32) -> Option<(Vec<String>, BTreeMap<String, String>)> {
    let tach = |b: Vec<u8>| -> Vec<String> {
        b.split(|c| *c == 0)
            .filter(|x| !x.is_empty())
            .map(|x| String::from_utf8_lossy(x).into_owned())
            .collect()
    };
    let argv = tach(std::fs::read(format!("/proc/{pid}/cmdline")).ok()?);
    let env = tach(std::fs::read(format!("/proc/{pid}/environ")).ok()?)
        .into_iter()
        .filter_map(|kv| {
            kv.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .collect();
    Some((argv, env))
}

/// Trước `/new` một acc opencode: dịch vụ của phân vùng mang cấu hình CŨ thì tắt
/// để TUI dựng lại bằng cấu hình mới — CHỈ khi không còn TUI nào của phân vùng
/// đang nối vào (không cắt phiên đang sống). Mọi nhánh đều ghi log.
///
/// macOS: CHƯA làm — `ps` không đưa biến môi trường của tiến trình khác ra một
/// cách tin được; ghi ở sổ nợ. Nền ấy vẫn mắc đúng lỗi này.
#[cfg(target_os = "linux")]
pub fn don_dich_vu_lech(acc: &ClaudeAccountCfg) {
    let profile_cfg = crate::accounts::opencode_profile_dir(acc)
        .join("config")
        .display()
        .to_string();
    let noi_dung = crate::accounts::opencode_config_content(acc);
    let Ok(rd) = std::fs::read_dir("/proc") else {
        crate::logging::warn(
            "opencode_dich_vu_khong_do_duoc",
            json!({ "account": acc.name, "why": "không đọc được /proc" }),
        );
        return;
    };
    let mut lech: Vec<i32> = Vec::new();
    let mut tuis: Vec<i32> = Vec::new();
    for e in rd.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        let Some((argv, env)) = doc_proc(pid) else {
            continue;
        };
        match xet_dich_vu(&argv, &env, &profile_cfg, &noi_dung) {
            DichVu::Lech => lech.push(pid),
            DichVu::Khop | DichVu::KhongLienQuan => {}
        }
        if la_tui_cua(&argv, &env, &profile_cfg) {
            tuis.push(pid);
        }
    }
    if lech.is_empty() {
        return;
    }
    if !tuis.is_empty() {
        crate::logging::warn(
            "opencode_dich_vu_cu_con_phien",
            json!({ "account": acc.name, "dich_vu": lech, "tui": tuis,
                    "effect": "phiên mới nối vào dịch vụ CŨ ⟹ plugin/MCP/bức tường của cấu hình cũ, tới khi đóng hết phiên của acc này" }),
        );
        return;
    }
    for pid in lech {
        let r = exec::run("kill", &[&pid.to_string()], RunOpts::default());
        let mut het = false;
        for _ in 0..30 {
            if !Path::new(&format!("/proc/{pid}")).exists() {
                het = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if het {
            crate::logging::info(
                "opencode_dich_vu_cu_da_tat",
                json!({ "account": acc.name, "pid": pid,
                        "why": "cấu hình khác cấu hình /new sắp mở — TUI sẽ dựng dịch vụ mới" }),
            );
        } else {
            crate::logging::warn(
                "opencode_dich_vu_cu_khong_tat",
                json!({ "account": acc.name, "pid": pid,
                        "kill": format!("{:?}", r.map(|x| x.code)),
                        "effect": "phiên mới vẫn nối vào dịch vụ cấu hình cũ" }),
            );
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn don_dich_vu_lech(_acc: &ClaudeAccountCfg) {}

/// Ghi mức variant TUI nhớ cho `model` vào `model.json` (thuần trên `Value`).
/// `None` ⟹ tệp không phải object như mong đợi — không sửa.
pub fn dat_variant_trong_state(doc: &mut Value, model: &str, muc: &str) -> Option<()> {
    let obj = doc.as_object_mut()?;
    let v = obj.entry("variant").or_insert_with(|| json!({}));
    v.as_object_mut()?.insert(model.to_string(), json!(muc));
    Some(())
}

/// `/new` mở ĐÚNG mức effort của acc (Quang 13/11: *"lẽ ra phải mặc định là high"*).
///
/// Đo trên Ubuntu: cấu hình đã mang `agent.build.variant = "high"` mà màn vẫn
/// Default — vì TUI NHỚ lựa chọn của lần trước ở `state/opencode/model.json`
/// (`"variant":{"<model>":"default"}`, do chính một lượt Ctrl+T để lại) và nó đè
/// cấu hình. Nên trước khi mở TUI, ghi mức của acc vào đúng ô ấy. Ghi tệp mới rồi
/// đổi tên; tệp đọc hỏng ⟹ KHÔNG đụng, ghi log.
pub fn dat_variant_tui(acc: &ClaudeAccountCfg, model: &str, muc: &str) {
    let path = crate::accounts::opencode_profile_dir(acc)
        .join("state")
        .join("opencode")
        .join("model.json");
    let mut doc = match std::fs::read_to_string(&path) {
        Ok(t) => match serde_json::from_str::<Value>(&t) {
            Ok(v) => v,
            Err(e) => {
                crate::logging::warn(
                    "opencode_variant_state_hong",
                    json!({ "account": acc.name, "path": path.display().to_string(),
                            "err": e.to_string(), "effect": "không ghi mức — /new mở mức TUI nhớ" }),
                );
                return;
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            json!({ "recent": [], "favorite": [], "variant": {} })
        }
        Err(e) => {
            crate::logging::warn(
                "opencode_variant_state_hong",
                json!({ "account": acc.name, "path": path.display().to_string(),
                        "err": e.to_string(), "effect": "không ghi mức — /new mở mức TUI nhớ" }),
            );
            return;
        }
    };
    let cu = doc
        .get("variant")
        .and_then(|v| v.get(model))
        .and_then(Value::as_str)
        .map(str::to_string);
    if cu.as_deref() == Some(muc) {
        return;
    }
    if dat_variant_trong_state(&mut doc, model, muc).is_none() {
        crate::logging::warn(
            "opencode_variant_state_hong",
            json!({ "account": acc.name, "path": path.display().to_string(),
                    "err": "model.json không phải object", "effect": "không ghi mức" }),
        );
        return;
    }
    let tmp = path.with_extension("json.huba-tmp");
    let ghi = path
        .parent()
        .map(std::fs::create_dir_all)
        .unwrap_or(Ok(()))
        .and_then(|_| std::fs::write(&tmp, doc.to_string()))
        .and_then(|_| std::fs::rename(&tmp, &path));
    match ghi {
        Ok(()) => crate::logging::info(
            "opencode_variant_tui_dat",
            json!({ "account": acc.name, "model": model, "tu": cu, "thanh": muc }),
        ),
        Err(e) => crate::logging::warn(
            "opencode_variant_state_khong_ghi",
            json!({ "account": acc.name, "path": path.display().to_string(), "err": e.to_string() }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn lk(tty: &str, at_ms: i64) -> WindowBinding {
        WindowBinding {
            window: 5,
            tty: tty.into(),
            at_ms,
            dir: Some("/w".into()),
        }
    }

    fn tap(xs: &[&str]) -> HashSet<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    /// Kho tối thiểu cho phần "phiên đã nhận khối dán chưa": chỉ bảng
    /// `session_message` với cột `seq` W, đúng cột mà truy vấn dùng.
    fn kho_luot_user(rows: &[(&str, &str, i64, &str)]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("opencode.db");
        let c = Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE session_message (
                id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
                type TEXT NOT NULL, seq INTEGER NOT NULL,
                time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                data TEXT NOT NULL
            );",
        )
        .unwrap();
        for (i, (sid, kind, seq, data)) in rows.iter().enumerate() {
            c.execute(
                "INSERT INTO session_message (id,session_id,type,seq,time_created,
                    time_updated,data) VALUES (?1,?2,?3,?4,?5,?5,?6)",
                rusqlite::params![format!("m{i}"), sid, kind, seq, *seq * 10, data],
            )
            .unwrap();
        }
        (dir, db)
    }

    /// 🔴 Nợ đo được tới 13/12: 340 lượt `runin_paste_khong_do_duoc_nhat_ky`
    /// (21–29/ngày trong 10–12/12) vì opencode không có nhật ký `.jsonl` —
    /// trong khi khối dán nằm sẵn trong `session_message`. Bài này khoá cả hai
    /// vế: MỐC lấy đúng lượt user cuối, và phần "ghi thêm" chỉ là các lượt SAU
    /// mốc (không kể lượt cũ — kể lượt cũ là cú dán nào cũng "đã nhận").
    #[test]
    fn moc_va_cac_luot_user_sau_moc_doc_tu_kho() {
        let (_d, db) = kho_luot_user(&[
            (
                "ses_a",
                "user",
                1,
                r#"{"time":{"created":1},"text":"câu cũ"}"#,
            ),
            (
                "ses_a",
                "assistant",
                2,
                r#"{"content":[{"type":"text","text":"x"}]}"#,
            ),
            (
                "ses_a",
                "user",
                3,
                r#"{"content":[{"type":"text","text":"khối dán"}]}"#,
            ),
            ("ses_b", "user", 9, r#"{"text":"phiên khác"}"#),
        ]);
        assert_eq!(last_user_seq(&db, "ses_a").unwrap(), Some(3));
        assert_eq!(
            user_turns_after(&db, "ses_a", 0).unwrap(),
            vec!["câu cũ".to_string(), "khối dán".to_string()]
        );
        // Mốc = lượt cuối ⟹ chưa có gì mới.
        assert_eq!(
            user_turns_after(&db, "ses_a", 3).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            user_turns_after(&db, "ses_a", 1).unwrap(),
            vec!["khối dán".to_string()],
            "chỉ lượt SAU mốc, và không lẫn lượt của phiên khác"
        );
        // Phiên chưa có lượt nào: đọc được, rỗng — KHÁC "không đọc được".
        assert_eq!(last_user_seq(&db, "ses_moi").unwrap(), None);
        assert_eq!(
            user_turns_after(&db, "ses_moi", 0).unwrap(),
            Vec::<String>::new()
        );
    }

    /// "Không đọc được" là trạng thái RIÊNG, không được gộp vào "rỗng": gộp thì
    /// mọi cú dán vào phiên lạ lại thành "đã nhận" (nuốt lỗi thành rỗng hợp lệ).
    #[test]
    fn kho_mo_hong_la_err_chu_khong_phai_rong() {
        let dir = tempfile::tempdir().unwrap();
        assert!(last_user_seq(&dir.path().join("khong-co.db"), "ses_a").is_err());
        assert_eq!(
            user_turns_after(&dir.path().join("khong-co.db"), "ses_a", 0),
            None
        );
        // Kho mở được nhưng THIẾU bảng: cũng là không đo được.
        let db = dir.path().join("thieu-bang.db");
        Connection::open(&db)
            .unwrap()
            .execute_batch("CREATE TABLE x (a)")
            .unwrap();
        assert!(last_user_seq(&db, "ses_a").is_err());
        assert_eq!(user_turns_after(&db, "ses_a", 0), None);
    }

    /// Hai hình dạng `data` đã đo trên đĩa thật, và dữ liệu hỏng thì KHÔNG đoán ra chữ.
    #[test]
    fn chu_luot_user_doc_hai_hinh_dang() {
        assert_eq!(
            chu_luot_user(r#"{"time":{"created":1},"text":"[huba chạy hộ]\n$ ls"}"#).as_deref(),
            Some("[huba chạy hộ]\n$ ls")
        );
        assert_eq!(
            chu_luot_user(r#"{"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}"#)
                .as_deref(),
            Some("a\nb")
        );
        assert_eq!(chu_luot_user("{"), None);
        assert_eq!(chu_luot_user(r#"{"time":{"created":1}}"#), None);
    }

    /// Mốc "bây giờ" cố định cho test; [`moi`] = những phiên VỪA cập nhật ở mốc ấy.
    const NOW: i64 = 1_800_000_000_000;
    fn moi(ids: &[&str]) -> BTreeMap<String, i64> {
        ids.iter().map(|s| (s.to_string(), NOW)).collect()
    }

    /// Quang 13/11 mac: cửa sổ acc8 do `acc-mo-vai.sh` mở (qua `lenh-mo`) không
    /// có liên kết ⟹ phiên ẩn, bảng hỏi không báo. Ghép từ `--session` trong argv.
    #[test]
    fn ghep_cua_so_tu_session_trong_argv() {
        let oc = "/Users/x/.opencode/bin/opencode --session ses_e2b689ef7fffHubaDoThu0001A --prompt cd /w && đọc brief";
        assert_eq!(
            session_trong_argv(oc).as_deref(),
            Some("ses_e2b689ef7fffHubaDoThu0001A")
        );
        assert_eq!(
            session_trong_argv("opencode --session 'ses_1'").as_deref(),
            Some("ses_1")
        );
        assert_eq!(session_trong_argv("opencode --prompt cd /w"), None);
        assert_eq!(session_trong_argv("opencode --session"), None);

        let tuis = vec![
            ("ttys004".to_string(), oc.to_string()),
            (
                "ttys011".to_string(),
                "opencode --prompt việc khác".to_string(),
            ),
        ];
        let kho = tap(&["ses_e2b689ef7fffHubaDoThu0001A"]);
        let trong = BTreeMap::new();
        assert_eq!(
            lien_ket_thieu(&tuis, &trong, &kho, &BTreeMap::new(), &BTreeMap::new(), NOW),
            vec![(
                "ses_e2b689ef7fffHubaDoThu0001A".to_string(),
                "ttys004".to_string()
            )]
        );
        // Đã có liên kết ⟹ không đè.
        let mut co = BTreeMap::new();
        co.insert(
            "ses_e2b689ef7fffHubaDoThu0001A".to_string(),
            lk("ttys009", 1),
        );
        assert!(
            lien_ket_thieu(&tuis, &co, &kho, &BTreeMap::new(), &BTreeMap::new(), NOW).is_empty()
        );
        // Id chưa có trong kho của tài khoản này ⟹ không ghép (có thể là acc khác).
        assert!(lien_ket_thieu(
            &tuis,
            &trong,
            &tap(&[]),
            &BTreeMap::new(),
            &BTreeMap::new(),
            NOW
        )
        .is_empty());
        // Hai cửa sổ cùng id ⟹ không ghép cái nào.
        let doi = vec![
            ("ttys004".to_string(), oc.to_string()),
            ("ttys005".to_string(), oc.to_string()),
        ];
        assert!(
            lien_ket_thieu(&doi, &trong, &kho, &BTreeMap::new(), &BTreeMap::new(), NOW).is_empty()
        );
        // tty không thật (`??`) ⟹ bỏ.
        let mu = vec![("??".to_string(), oc.to_string())];
        assert!(
            lien_ket_thieu(&mu, &trong, &kho, &BTreeMap::new(), &BTreeMap::new(), NOW).is_empty()
        );
    }

    /// 🔴 Đo 16/11 mac (chuyển [aihub] sang acc9): đề bài bàn giao NHIỀU DÒNG; `ps` của
    /// macOS in xuống dòng thành `\012`, tab `\011`, CR `^M`, và KHÔNG nhân đôi `\` thật
    /// ⟹ so nguyên văn với câu đầu trong kho không khớp ⟹ phiên mới chỉ hiện
    /// `win-<tty>`, Telegram không thấy nó. Ca thứ hai là đúng lượt vấp tiếp theo: bàn
    /// giao của phiên [huba] mang CHỮ `\012` (giải argv thành xuống dòng là ghép hỏng).
    #[test]
    fn ghep_de_bai_nhieu_dong_ps_in_bat_phan() {
        let ps_in = |s: &str| {
            s.replace('\n', "\\012")
                .replace('\t', "\\011")
                .replace('\r', "^M")
        };
        for de in [
            "Tiếp quản phiên trước. BÀN GIAO:\n\n[aihub] **BÀN GIAO**\n\t- việc kế\r\n",
            "BÀN GIAO:\n- `giai_vis_ps`: giải `\\012` để ghép được phiên.\nđường C:\\tmp",
        ] {
            let mut cau = BTreeMap::new();
            cau.insert("ses_a".to_string(), de.to_string());
            // macOS (`ps` mã hoá) và Linux (`/proc` giữ nguyên) đều ghép.
            for argv in [ps_in(de), de.to_string()] {
                let tuis = vec![(
                    "ttys020".to_string(),
                    format!("/Users/x/.opencode/bin/opencode --standalone --prompt {argv}"),
                )];
                assert_eq!(
                    lien_ket_thieu(
                        &tuis,
                        &BTreeMap::new(),
                        &tap(&["ses_a"]),
                        &cau,
                        &moi(&["ses_a"]),
                        NOW
                    ),
                    vec![("ses_a".to_string(), "ttys020".to_string())],
                    "{de:?}"
                );
            }
        }
        // Đối chứng: đề bài KHÁC vẫn không ghép.
        let tuis = vec![(
            "ttys020".to_string(),
            format!(
                "/Users/x/.opencode/bin/opencode --prompt {}",
                ps_in("BÀN GIAO:\nmột")
            ),
        )];
        let mut khac = BTreeMap::new();
        khac.insert("ses_a".to_string(), "BÀN GIAO:\nhai".to_string());
        assert!(lien_ket_thieu(
            &tuis,
            &BTreeMap::new(),
            &tap(&["ses_a"]),
            &khac,
            &moi(&["ses_a"]),
            NOW
        )
        .is_empty());
    }

    /// Quang 13/11 «rất nhiều phiên đang chạy acc8 nhưng danh sách phiên lại
    /// không có»: cửa sổ mở trước `--session` (ttys004 · ttys011) — ghép bằng
    /// đề bài ↔ câu user đầu tiên, chỉ khi một-một.
    #[test]
    fn ghep_cua_so_cu_bang_de_bai() {
        let de =
            "cd /w/tfl5 && đọc .tmp/brief-a.md rồi làm theo. DẢI CỔNG: 'cd web && ./dev-up.sh'";
        let tuis = vec![
            (
                "ttys004".to_string(),
                format!("/Users/x/.opencode/bin/opencode --prompt {de}"),
            ),
            (
                "ttys011".to_string(),
                "/Users/x/.opencode/bin/opencode --prompt việc khác hẳn".to_string(),
            ),
        ];
        let kho = tap(&["ses_a", "ses_b"]);
        let mut cau = BTreeMap::new();
        // Kho giữ đề bài nguyên văn; ps nối argv bằng dấu cách — so sau khi gọn.
        cau.insert("ses_a".to_string(), de.replace(". ", ".  "));
        cau.insert(
            "ses_b".to_string(),
            "đề bài không cửa sổ nào mang".to_string(),
        );
        let trong = BTreeMap::new();
        assert_eq!(
            lien_ket_thieu(&tuis, &trong, &kho, &cau, &moi(&["ses_a", "ses_b"]), NOW),
            vec![("ses_a".to_string(), "ttys004".to_string())]
        );
        // Phiên đã có liên kết ⟹ không ghép lại.
        let mut co = BTreeMap::new();
        co.insert("ses_a".to_string(), lk("ttys004", 1));
        assert!(lien_ket_thieu(&tuis, &co, &kho, &cau, &moi(&["ses_a", "ses_b"]), NOW).is_empty());
        // Hai phiên cùng câu đầu ⟹ mơ hồ ⟹ không ghép.
        let mut hai = cau.clone();
        hai.insert("ses_c".to_string(), de.to_string());
        assert!(lien_ket_thieu(
            &tuis,
            &trong,
            &tap(&["ses_a", "ses_b", "ses_c"]),
            &hai,
            &moi(&["ses_a", "ses_b", "ses_c"]),
            NOW
        )
        .is_empty());
        // Hai cửa sổ cùng đề bài ⟹ không ghép.
        let doi = vec![tuis[0].clone(), ("ttys005".to_string(), tuis[0].1.clone())];
        assert!(
            lien_ket_thieu(&doi, &trong, &kho, &cau, &moi(&["ses_a", "ses_b"]), NOW).is_empty()
        );
        // Phiên không trong kho của tài khoản này ⟹ không ghép.
        assert!(
            lien_ket_thieu(&tuis, &trong, &tap(&["ses_b"]), &cau, &moi(&["ses_b"]), NOW).is_empty()
        );
    }

    /// 🔴 Hà 07/12, ảnh tin gim: phiên đang chạy mà đỉnh buồng đọc `💤` (đứng
    /// chờ) và danh sách chỉ có **phiên ma**.
    ///
    /// Đo được: `ps` của macOS KHÔNG trả argv thật — opencode viết lại tiêu đề
    /// tiến trình thành **đoạn đầu** của đề bài (259 byte), trong khi câu đầu
    /// trong kho dài 972 byte. Phiên THẬT vì thế không khớp nguyên văn; một
    /// phiên **25 ngày tuổi** (bản sao acc8, câu đầu đúng bằng đoạn bị cắt ấy)
    /// khớp ⟹ liên kết ghi vào sai tài khoản, và vì nó mới hơn 2 giây nên luật
    /// "tty dùng lại" ẩn luôn phiên đang chạy.
    #[test]
    fn ghep_de_bai_bo_qua_phien_cu_trung_doan_dau() {
        let doan = "huba\\012\\012TRƯỚC KHI LÀM: đọc /Users/hanguyen/projects/CLAUDE.md — phiên này mở ở gốc `~/projects` nên luật riêng của dự án chưa nằm trong ngữ cảnh.";
        let tuis = vec![(
            "ttys000".to_string(),
            format!("/Users/x/.opencode/bin/opencode --standalone --prompt {doan}"),
        )];
        let mut cau = BTreeMap::new();
        // Phiên ma: câu đầu ĐÚNG BẰNG đoạn bị cắt, cập nhật 25 ngày trước.
        cau.insert(
            "ses_ma".to_string(),
            "huba\n\nTRƯỚC KHI LÀM: đọc /Users/hanguyen/projects/CLAUDE.md — phiên này mở ở gốc `~/projects` nên luật riêng của dự án chưa nằm trong ngữ cảnh.".to_string(),
        );
        // Phiên THẬT: cùng đoạn mở đầu, dài hơn, vừa cập nhật.
        cau.insert(
            "ses_that".to_string(),
            format!("{doan}\\012\\012[NHẮC VÀO PHIÊN] Tin trên ĐÃ nêu tên dự án ⇒ chạy cổng ngay."),
        );
        let kho = tap(&["ses_ma", "ses_that"]);
        let mut tuoi = BTreeMap::new();
        tuoi.insert("ses_ma".to_string(), NOW - 25 * 24 * 60 * 60 * 1000);
        tuoi.insert("ses_that".to_string(), NOW);
        assert_eq!(
            lien_ket_thieu(&tuis, &BTreeMap::new(), &kho, &cau, &tuoi, NOW),
            vec![("ses_that".to_string(), "ttys000".to_string())],
            "phải ghép phiên VỪA sống, không phải bản sao cũ trùng đoạn đầu"
        );
        // Cửa sổ đang mang liên kết CŨ (phiên đã rời cửa sổ) vẫn phải ghép lại:
        // nếu không, tty dùng lại sẽ giữ phiên ma mãi.
        let mut cu = BTreeMap::new();
        cu.insert("ses_roi_cua_so".to_string(), lk("ttys000", NOW - 1000));
        assert_eq!(
            lien_ket_thieu(&tuis, &cu, &kho, &cau, &tuoi, NOW),
            vec![("ses_that".to_string(), "ttys000".to_string())]
        );
    }

    /// Danh mục model của CLI (opencode 2.x) là nguồn cửa sổ ngữ cảnh thay
    /// `service.json` — hai hình dạng đều đọc, thiếu số thì NÓI (không trả rỗng).
    #[test]
    fn bang_cua_so_tu_catalog_doc_hai_hinh_dang() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("models.json");
        std::fs::write(
            &p,
            r#"{"providers":{"opencode-go":{"models":{"deepseek-v4.1-flash":{"limit":{"context":1000000}}}}}}"#,
        )
        .unwrap();
        let b = bang_cua_so_tu_catalog(&p).unwrap();
        assert_eq!(b.get("opencode-go/deepseek-v4.1-flash"), Some(&1_000_000));
        // Dạng phẳng của bản cũ.
        std::fs::write(
            &p,
            r#"{"opencode":{"models":{"x":{"limit":{"context":200000}}}}}"#,
        )
        .unwrap();
        assert_eq!(
            bang_cua_so_tu_catalog(&p).unwrap().get("opencode/x"),
            Some(&200_000)
        );
        // Thiếu `limit.context` ⟹ lỗi (để người gọi rơi về bảng đoán và NÓI ra).
        std::fs::write(&p, r#"{"providers":{"a":{"models":{"b":{}}}}}"#).unwrap();
        assert!(bang_cua_so_tu_catalog(&p).is_err());
        // Tệp hỏng ⟹ lỗi.
        std::fs::write(&p, "{").unwrap();
        assert!(bang_cua_so_tu_catalog(&p).is_err());
    }

    /// Tiêu đề phiên opencode là "đang làm gì" của nó — nhưng rỗng/`(không tên)`
    /// thì KHÔNG đoán (nhãn sẽ rơi về dự án, không bịa việc).
    #[test]
    fn doing_tu_tieu_de_bo_rong_va_ten_giu_cho() {
        assert_eq!(doing_tu_tieu_de(""), "");
        assert_eq!(doing_tu_tieu_de("   "), "");
        assert_eq!(doing_tu_tieu_de("(không tên)"), "");
        assert_eq!(doing_tu_tieu_de("  LÀN-P4 test web "), "LÀN-P4 test web");
    }

    /// Một tty chỉ thuộc MỘT tài khoản (acc8/acc9 là bản sao của nhau).
    #[test]
    fn tty_mot_chu_xuyen_tai_khoan() {
        let mut chu = BTreeMap::new();
        chu.insert("ttys000".to_string(), ("acc9".to_string(), 2));
        assert!(tty_thuoc_tai_khoan_khac(&chu, "ttys000", "acc8"));
        assert!(!tty_thuoc_tai_khoan_khac(&chu, "/dev/ttys000", "acc9"));
        assert!(!tty_thuoc_tai_khoan_khac(&chu, "ttys009", "acc8"));
    }

    /// 🔴 Đo 10/12 22:4x: ba hàng acc8 chết từ 13–21/11 vẫn hiện «đang sống» vì
    /// `pts/8`/`pts/2`/`pts/24` được acc9 dùng lại — sổ liên kết của acc8 không
    /// biết chủ mới, chỉ argv của TUI đang chạy biết. Hàng cùng tài khoản vẫn
    /// theo luật cũ (`tty_cua_lien_ket_moi_nhat`, bài ngay dưới).
    #[test]
    fn tty_dung_lai_boi_phien_khac_bi_an_du_hai_tai_khoan() {
        let tuis = vec![
            (
                "pts/8".to_string(),
                "/x/opencode --standalone --session ses_acc9moi --prompt …".to_string(),
            ),
            (
                "pts/2".to_string(),
                "/x/opencode --standalone --prompt dwork/dci".to_string(),
            ),
        ];
        let chu = phien_theo_tty(&tuis);
        // (a) hai tài khoản cùng một tty: hàng cũ của acc8 phải nhượng.
        assert!(tty_bi_phien_khac_giu(&chu, "pts/8", "ses_acc8cu"));
        assert!(tty_bi_phien_khac_giu(&chu, "/dev/pts/8", "ses_acc8cu"));
        // (c) hàng THẬT của phiên đang sống vẫn hiện.
        assert!(!tty_bi_phien_khac_giu(&chu, "pts/8", "ses_acc9moi"));
        // TUI chỉ có `--prompt` (cửa sổ mở trước bản vá 13/11): không suy được
        // chủ ⟹ không ẩn hàng nào (luật 11b).
        assert!(!chu.contains_key("pts/2"));
        assert!(!tty_bi_phien_khac_giu(&chu, "pts/2", "ses_acc8cu"));
        // tty lạ ⟹ không ẩn.
        assert!(!tty_bi_phien_khac_giu(&chu, "pts/99", "ses_acc8cu"));
    }

    /// Hai TUI khác phiên trên CÙNG tty là mâu thuẫn: không chọn bừa một chủ
    /// rồi ẩn oan phiên thật — bỏ tty ấy khỏi bản đồ và NÓI ra.
    #[test]
    fn tty_hai_phien_mau_thuan_thi_khong_an_oan() {
        let tuis = vec![
            (
                "pts/3".to_string(),
                "/x/opencode --session ses_a".to_string(),
            ),
            (
                "pts/3".to_string(),
                "/x/opencode --session ses_b".to_string(),
            ),
            (
                "pts/3".to_string(),
                "/x/opencode --session ses_c".to_string(),
            ),
        ];
        let chu = phien_theo_tty(&tuis);
        assert!(!chu.contains_key("pts/3"), "hai chủ ⟹ không chọn bừa");
        assert!(!tty_bi_phien_khac_giu(&chu, "pts/3", "ses_a"));
    }

    /// Không đo được tuổi phiên = không chứng minh được "vừa mở" ⟹ KHÔNG ghép.
    #[test]
    fn ghep_de_bai_khong_ro_tuoi_thi_khong_ghep() {
        let de = "cd /w && đọc brief.md rồi làm theo, dải cổng riêng cho từng vai";
        let tuis = vec![(
            "ttys020".to_string(),
            format!("/Users/x/.opencode/bin/opencode --prompt {de}"),
        )];
        let mut cau = BTreeMap::new();
        cau.insert("ses_a".to_string(), de.to_string());
        assert!(lien_ket_thieu(
            &tuis,
            &BTreeMap::new(),
            &tap(&["ses_a"]),
            &cau,
            &BTreeMap::new(),
            NOW
        )
        .is_empty());
    }

    /// Quang 13/11 mac: bảng hỏi opencode treo mà không báo. Khuôn bản ghi đo
    /// trong kho acc8 (`ses_e2bb47ee…`, công cụ `question` status `running`).
    #[test]
    fn cau_hoi_opencode_dang_treo_thanh_asking() {
        let ban_ghi = json!({
            "agent": "build",
            "content": [
                { "type": "reasoning", "text": "Use question tool." },
                { "type": "tool", "id": "call_3c42", "name": "question", "executed": false,
                  "state": { "status": "running", "input": { "questions": [ {
                      "header": "Đẩy nhánh lên origin",
                      "question": "Cổng hoangha đã XANH — bạn muốn?",
                      "options": [
                          { "label": "Cho phép — thử push lại", "description": "…" },
                          { "label": "Bạn tự đẩy", "description": "…" },
                          { "label": "Chưa đẩy, để sau", "description": "…" } ] } ] } } }
            ]
        });
        let khoi = cau_hoi_treo_kieu_claude(ban_ghi["content"].as_array().unwrap());
        assert_eq!(khoi.len(), 1);
        let tail = json!({ "type": "assistant", "message": { "content": khoi } }).to_string();
        let hoi = crate::sessions::pending_question(&tail).expect("phải đọc ra bảng hỏi");
        assert_eq!(hoi.header, "Đẩy nhánh lên origin");
        assert_eq!(
            hoi.options,
            vec!["Cho phép — thử push lại", "Bạn tự đẩy", "Chưa đẩy, để sau"]
        );

        // Đã trả lời (status rời `running`) ⟹ không còn treo.
        let mut xong = ban_ghi.clone();
        xong["content"][1]["state"]["status"] = json!("completed");
        assert!(cau_hoi_treo_kieu_claude(xong["content"].as_array().unwrap()).is_empty());
        // Công cụ khác đang chạy ⟹ không phải bảng hỏi.
        let mut khac = ban_ghi.clone();
        khac["content"][1]["name"] = json!("bash");
        assert!(cau_hoi_treo_kieu_claude(khac["content"].as_array().unwrap()).is_empty());
    }

    #[test]
    fn id_dat_truoc_cung_khuon_id_opencode_that() {
        // Id thật trong kho Ubuntu 13/11: `ses_e2d1955daffewmTXb7FBLtOMq1`,
        // time_created 1794539694647 (id sinh sớm hơn ~18 ms).
        let id = tao_id_phien(1_794_539_694_629);
        assert_eq!(id.len(), "ses_e2d1955daffewmTXb7FBLtOMq1".len(), "{id}");
        assert!(crate::sessions::is_opencode_session_id(&id), "{id}");
        assert!(
            id.starts_with("ses_e2d1955"),
            "phần giờ phải giải như id thật: {id}"
        );
        let hex = &id[4..16];
        assert!(
            hex.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "{id}"
        );
        assert!(id[16..].chars().all(|c| c.is_ascii_alphanumeric()), "{id}");
        // Sắp GIẢM dần theo giờ, như opencode.
        let sau = tao_id_phien(1_794_539_694_629 + 60_000);
        assert!(sau[4..16] < id[4..16], "{sau} phải nhỏ hơn {id}");
        // Hai lần mở cùng một ms không trùng.
        assert_ne!(tao_id_phien(1), tao_id_phien(1));
    }

    #[test]
    fn cua_so_chua_co_phien_trong_kho_len_hang_cho_cau_dau() {
        let mut b = BTreeMap::new();
        b.insert("ses_moi".to_string(), lk("pts/1", 200));
        let song = tap(&["pts/1"]);
        let r = phien_cho_cau_dau(&b, &HashSet::new(), Some(&song));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, "ses_moi");
        assert_eq!(r[0].1.dir.as_deref(), Some("/w"));
    }

    #[test]
    fn hang_cho_cau_dau_fail_closed() {
        let mut b = BTreeMap::new();
        b.insert("ses_moi".to_string(), lk("pts/1", 200));
        let song = tap(&["pts/1"]);
        // `ps` mù ⟹ không bịa hàng.
        assert!(phien_cho_cau_dau(&b, &HashSet::new(), None).is_empty());
        // TUI đã chết ⟹ không có hàng.
        assert!(phien_cho_cau_dau(&b, &HashSet::new(), Some(&tap(&["pts/9"]))).is_empty());
        // Kho đã có hàng ⟹ hàng THẬT lo, không dựng bản sao.
        assert!(phien_cho_cau_dau(&b, &tap(&["ses_moi"]), Some(&song)).is_empty());
        // Không phải khuôn id opencode / tty rỗng.
        let mut c = BTreeMap::new();
        c.insert("win-ttypts1".to_string(), lk("pts/1", 200));
        c.insert("ses_rong".to_string(), lk("", 300));
        assert!(phien_cho_cau_dau(&c, &HashSet::new(), Some(&song)).is_empty());
    }

    #[test]
    fn tty_dung_lai_thuoc_lien_ket_moi_nhat() {
        // pts/1 từng mang `ses_cu` (chưa gõ câu nào, cửa sổ đã đóng), rồi /new
        // mới nhận lại đúng pts/1 cho `ses_moi`. TUI sống ở pts/1 là của ses_moi.
        let mut b = BTreeMap::new();
        b.insert("ses_cu".to_string(), lk("pts/1", 100));
        b.insert("ses_moi".to_string(), lk("/dev/pts/1", 200));
        let song = tap(&["pts/1"]);
        let r = phien_cho_cau_dau(&b, &HashSet::new(), Some(&song));
        assert_eq!(
            r.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            vec!["ses_moi"]
        );
        assert!(!tty_cua_lien_ket_moi_nhat(&b, "ses_cu", &b["ses_cu"]));
        assert!(tty_cua_lien_ket_moi_nhat(&b, "ses_moi", &b["ses_moi"]));
        // Bằng giờ ⟹ thứ tự cố định (id lớn hơn), đúng MỘT bên thắng.
        let mut d = BTreeMap::new();
        d.insert("ses_a".to_string(), lk("pts/2", 100));
        d.insert("ses_b".to_string(), lk("pts/2", 100));
        let thang: Vec<_> = d
            .iter()
            .filter(|(k, v)| tty_cua_lien_ket_moi_nhat(&d, k, v))
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(thang, vec!["ses_b"]);
    }

    #[test]
    fn lien_ket_cu_khong_co_dir_van_doc_duoc() {
        let cu = r#"{"ses_x":{"window":3,"tty":"ttys004","at_ms":7}}"#;
        let m: BTreeMap<String, WindowBinding> = serde_json::from_str(cu).expect("tệp cũ");
        assert_eq!(m["ses_x"].dir, None);
        let ghi = serde_json::to_string(&m).expect("ghi");
        assert!(!ghi.contains("dir"), "None không ghi ra: {ghi}");
    }

    #[test]
    fn parse_model_doc_dung_provider_va_id() {
        let raw = Some(r#"{"id":"deepseek-v4.1-flash","providerID":"opencode-go"}"#.to_string());
        assert_eq!(
            parse_model(&raw).as_deref(),
            Some("opencode-go/deepseek-v4.1-flash")
        );
        assert_eq!(parse_model(&Some("".into())), None);
        assert_eq!(parse_model(&Some("không phải json".into())), None);
    }

    #[test]
    fn parse_stream_lay_chu_va_id_moi_va_cost() {
        let stdout = concat!(
            r#"{"type":"step_start","sessionID":"ses_new","part":{}}"#,
            "\n",
            r#"{"type":"text","sessionID":"ses_new","part":{"type":"text","text":"Xin chào"}}"#,
            "\n",
            r#"{"type":"text","sessionID":"ses_new","part":{"type":"text","text":"Thế giới"}}"#,
            "\n",
            r#"{"type":"step_finish","sessionID":"ses_new","part":{"reason":"stop","cost":0.25}}"#,
            "\n",
        );
        let a = parse_run_stream(stdout, "ses_cu").expect("phải đọc được");
        assert_eq!(a.new_session_id, "ses_new");
        assert_eq!(a.text, "Xin chào\nThế giới");
        assert!((a.cost_usd - 0.25).abs() < 1e-9);
    }

    #[test]
    fn parse_stream_tu_choi_khi_id_khong_doi() {
        let stdout = r#"{"type":"text","sessionID":"ses_cu","part":{"type":"text","text":"x"}}"#;
        let err = parse_run_stream(stdout, "ses_cu").unwrap_err();
        assert!(err.contains("session id mới"), "{err}");
    }

    #[test]
    fn parse_stream_tu_choi_khi_toan_dong_hong() {
        let err = parse_run_stream("rác\nrác", "ses_cu").unwrap_err();
        assert!(err.contains("toàn dòng hỏng"), "{err}");
    }

    #[test]
    fn doc_bang_sqlite_that_va_anh_xa_token() {
        let tmp = std::env::temp_dir().join(format!(
            "huba-oc-test-{}-{}",
            std::process::id(),
            crate::logging::now_iso().replace([':', '.', 'T', 'Z'], "_")
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db = tmp.join("opencode.db");
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE session (
                    id TEXT PRIMARY KEY, project_id TEXT NOT NULL DEFAULT '',
                    workspace_id TEXT, parent_id TEXT, slug TEXT NOT NULL DEFAULT '',
                    directory TEXT NOT NULL, path TEXT, title TEXT NOT NULL,
                    version TEXT NOT NULL DEFAULT '', share_url TEXT,
                    summary_additions INTEGER, summary_deletions INTEGER,
                    summary_files INTEGER, summary_diffs TEXT, metadata TEXT,
                    cost REAL DEFAULT 0 NOT NULL,
                    tokens_input INTEGER DEFAULT 0 NOT NULL,
                    tokens_output INTEGER DEFAULT 0 NOT NULL,
                    tokens_reasoning INTEGER DEFAULT 0 NOT NULL,
                    tokens_cache_read INTEGER DEFAULT 0 NOT NULL,
                    tokens_cache_write INTEGER DEFAULT 0 NOT NULL,
                    revert TEXT, permission TEXT, agent TEXT, model TEXT,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    time_compacting INTEGER, time_archived INTEGER
                );
                INSERT INTO session (id,directory,title,model,cost,tokens_input,
                    tokens_cache_read,tokens_cache_write,time_created,time_updated)
                VALUES ('ses_1','/tmp/p','Một phiên',
                    '{\"id\":\"deepseek-v4.1-flash\",\"providerID\":\"opencode-go\"}',
                    0.5, 100, 20, 3, 1000, 2000);",
            )
            .unwrap();
        }
        let got = read_sessions_at(&db).expect("đọc được");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "ses_1");
        assert_eq!(
            got[0].model.as_deref(),
            Some("opencode-go/deepseek-v4.1-flash")
        );
        // Cột `tokens_*` là CỘNG DỒN — không phải ngữ cảnh hiện tại.
        assert_eq!(got[0].cum_tokens, 123);
        assert_eq!(
            got[0].context_tokens, 0,
            "không có `tokens` của lượt ⇒ không bịa"
        );
        assert_eq!(got[0].created_ms, 1000);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Lược đồ MỚI: opencode ghi `session_v2` + `session_message`, và KHÔNG chép
    /// hàng cũ sang bảng `session`. Bài này là đối chứng ngược cho lỗi đo
    /// 2026-11-12: chỉ đọc `session` ⇒ thấy 3 phiên chết, giấu phiên đang chạy.
    #[test]
    fn doc_bang_session_v2_va_luot_co_chu_cuoi() {
        let tmp = std::env::temp_dir().join(format!(
            "huba-oc-v2-{}-{}",
            std::process::id(),
            crate::logging::now_iso().replace([':', '.', 'T', 'Z'], "_")
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db = tmp.join("opencode.db");
        {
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
                    model TEXT, time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL, time_archived INTEGER
                );
                CREATE TABLE session_message (
                    id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
                    type TEXT NOT NULL, seq INTEGER NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                INSERT INTO session_v2 (id,directory,title,model,cost,tokens_input,
                    tokens_cache_read,time_created,time_updated) VALUES
                  ('ses_live','/Users/x/projects','Phiên đang chạy',
                   '{\"id\":\"deepseek-v4.1-flash\",\"providerID\":\"opencode-go\"}',
                   0.25, 400, 20, 5000, 9000),
                  ('ses_con','/Users/x/projects','Phiên con của subagent',
                   NULL, 0, 0, 0, 5000, 9500),
                  ('ses_cu','/Users/x/projects','Phiên cũ', NULL, 0, 0, 0, 1000, 2000);
                UPDATE session_v2 SET parent_id='ses_live' WHERE id='ses_con';
                INSERT INTO session_message (id,session_id,type,seq,time_created,
                    time_updated,data) VALUES
                  ('m1','ses_live','assistant',1,6000,6000,
                   '{\"content\":[{\"type\":\"text\",\"text\":\"Xong việc.\"}]}'),
                  ('m2','ses_live','assistant',2,7000,7000,
                   '{\"content\":[{\"type\":\"reasoning\",\"text\":\"nghĩ\"},
                                   {\"type\":\"tool\",\"tool\":\"bash\"}],
                     \"tokens\":{\"input\":10,\"output\":5,\"cache\":{\"read\":50,\"write\":2}}}'),
                  ('m3','ses_live','user',3,8000,8000,
                   '{\"content\":[{\"type\":\"text\",\"text\":\"câu của người\"}]}');",
            )
            .unwrap();
        }
        let got = read_sessions_at(&db).expect("đọc được");
        // Phiên con (parent_id) không lên danh sách; hai phiên gốc thì có.
        let ids: Vec<&str> = got.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["ses_live", "ses_cu"], "thứ tự + lọc phiên con");
        let live = &got[0];
        assert_eq!(live.title, "Phiên đang chạy");
        assert_eq!(
            live.model.as_deref(),
            Some("opencode-go/deepseek-v4.1-flash")
        );
        // Ngữ cảnh HIỆN TẠI = tokens của lượt mới nhất (10+50+2), không phải
        // cột cộng dồn 420 — hai số này lệch nhau 5 bậc trên phiên thật.
        assert_eq!(live.context_tokens, 62);
        assert_eq!(live.cum_tokens, 420);
        // Lượt assistant CUỐI CÓ CHỮ, không phải lượt cuối cùng (toàn reasoning).
        assert_eq!(live.last_text.as_deref(), Some("Xong việc."));
        assert_eq!(live.last_role.as_deref(), Some("assistant"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Phiên ma 12/11: hàng opencode chỉ sống khi có TUI ở tty liên kết. Dòng
    /// `ps` thật đo trên máy cùng ngày.
    #[test]
    fn nhan_ra_tui_opencode_trong_ps() {
        use crate::sessions::is_opencode_tui;
        assert!(is_opencode_tui(
            "/Users/x/.opencode/bin/opencode --prompt aihub\n\nTRƯỚC KHI LÀM"
        ));
        assert!(is_opencode_tui("opencode"));
        // Service chung và fork `/ask` không phải cửa sổ của ai.
        assert!(!is_opencode_tui(
            "/Users/x/.opencode/bin/opencode serve --service"
        ));
        assert!(!is_opencode_tui(
            "/Users/x/.opencode/bin/opencode run --format json --session ses_x --fork"
        ));
        assert!(!is_opencode_tui("claude --permission-mode auto"));
        assert!(!is_opencode_tui("/usr/bin/opencode-helper"));
        assert!(!is_opencode_tui(""));
    }

    /// Hàng opencode phải có bận/rảnh như hàng Claude, và fork `/ask` của
    /// huba (agent `huba-fork`) KHÔNG lên danh sách — số đo acc8 12/11.
    #[test]
    fn v2_ban_ranh_va_an_fork_cua_huba() {
        assert_eq!(busy_state(Some(5), None), Some(true));
        assert_eq!(busy_state(Some(5), Some(9)), Some(false));
        assert_eq!(busy_state(Some(9), Some(5)), Some(true));
        assert_eq!(busy_state(None, None), None);
        let tmp = std::env::temp_dir().join(format!(
            "huba-oc-state-{}-{}",
            std::process::id(),
            crate::logging::now_iso().replace([':', '.', 'T', 'Z'], "_")
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db = tmp.join("opencode.db");
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE session_v2 (
                    id TEXT PRIMARY KEY, parent_id TEXT, fork_session_id TEXT,
                    directory TEXT NOT NULL, title TEXT, agent TEXT,
                    cost REAL DEFAULT 0 NOT NULL,
                    tokens_input INTEGER DEFAULT 0 NOT NULL,
                    tokens_output INTEGER DEFAULT 0 NOT NULL,
                    tokens_reasoning INTEGER DEFAULT 0 NOT NULL,
                    tokens_cache_read INTEGER DEFAULT 0 NOT NULL,
                    tokens_cache_write INTEGER DEFAULT 0 NOT NULL,
                    model TEXT, time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL, time_archived INTEGER,
                    time_busy INTEGER, time_idle INTEGER
                );
                INSERT INTO session_v2 (id,fork_session_id,directory,title,agent,time_created,time_updated,time_busy,time_idle) VALUES
                  ('ses_chay',NULL,'/p','đang chạy','build',1,9,8,NULL),
                  ('ses_xong',NULL,'/p','xong','build',1,8,3,7),
                  ('ses_fork','ses_chay','/p','x (fork #1)','huba-fork',1,7,4,6),
                  ('ses_tay','ses_chay','/p','fork chủ máy tự làm','build',1,6,NULL,NULL);",
            )
            .unwrap();
        }
        let got = read_sessions_at(&db).expect("đọc được");
        let ids: Vec<&str> = got.iter().map(|s| s.id.as_str()).collect();
        // Fork của HUBA ẩn; fork chủ máy tự tạo (agent khác) thì vẫn là phiên.
        assert_eq!(ids, vec!["ses_chay", "ses_xong", "ses_tay"]);
        assert_eq!(got[0].busy, Some(true));
        assert_eq!(got[1].busy, Some(false));
        assert_eq!(got[2].busy, None);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Quang 12/11: `/new acc8 aihub` mở ở gốc workspace rồi làm việc trong
    /// `aihub`, mà hàng vẫn đọc `[projects]` — trong khi phiên Claude cùng
    /// hoàn cảnh lên đúng dự án. Đuôi dựng từ kho opencode phải cho
    /// `folder_for_session` (cửa nhãn CHUNG) đọc được lời tự khai. Phần «đếm đường
    /// dẫn công cụ ⇒ dự án» của bài này đã ĐẢO 20/11 (ca 16/11): xem chú thích tại chỗ.
    #[test]
    fn duoi_v2_cho_nhan_du_an_nhu_phien_claude() {
        let tmp = std::env::temp_dir().join(format!(
            "huba-oc-duoi-{}-{}",
            std::process::id(),
            crate::logging::now_iso().replace([':', '.', 'T', 'Z'], "_")
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db = tmp.join("opencode.db");
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE session_v2 (
                    id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT NOT NULL,
                    title TEXT, cost REAL DEFAULT 0 NOT NULL,
                    tokens_input INTEGER DEFAULT 0 NOT NULL,
                    tokens_output INTEGER DEFAULT 0 NOT NULL,
                    tokens_reasoning INTEGER DEFAULT 0 NOT NULL,
                    tokens_cache_read INTEGER DEFAULT 0 NOT NULL,
                    tokens_cache_write INTEGER DEFAULT 0 NOT NULL,
                    model TEXT, time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL, time_archived INTEGER
                );
                CREATE TABLE session_message (
                    id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
                    type TEXT NOT NULL, seq INTEGER NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                INSERT INTO session_v2 (id,directory,title,time_created,time_updated) VALUES
                  ('ses_dem','/Users/x/projects','đếm',1,9),
                  ('ses_khai','/Users/x/projects','khai',1,8);
                INSERT INTO session_message (id,session_id,type,seq,time_created,time_updated,data) VALUES
                  ('d1','ses_dem','user',1,1,1,'{\"content\":[{\"type\":\"text\",\"text\":\"aihub\"}]}'),
                  ('d2','ses_dem','assistant',2,2,2,'{\"content\":[{\"type\":\"tool\",\"state\":{\"input\":{\"path\":\"/Users/x/projects/aihub/MEMORY.md\"}}}]}'),
                  ('d3','ses_dem','assistant',3,3,3,'{\"content\":[{\"type\":\"tool\",\"state\":{\"input\":{\"path\":\"/Users/x/projects/aihub/src/a.ts\"}}}]}'),
                  ('d4','ses_dem','assistant',4,4,4,'{\"content\":[{\"type\":\"text\",\"text\":\"Rig cannot reproduce.\"}]}'),
                  ('k1','ses_khai','assistant',1,1,1,'{\"content\":[{\"type\":\"text\",\"text\":\"[tfl5] Đã đọc sổ.\"}]}');",
            )
            .unwrap();
        }
        let got = read_sessions_at(&db).expect("đọc được");
        let ws = "/Users/x/projects";
        let dem = got.iter().find(|s| s.id == "ses_dem").unwrap();
        let khai = got.iter().find(|s| s.id == "ses_khai").unwrap();
        let id = |s: &str| format!("{s}-{}", std::process::id());
        // 🔄 ĐẢO CHIỀU 2026-11-20: đếm đường dẫn công cụ KHÔNG còn tự đặt tên dự án
        // (ca 16/11). Phiên mở ở gốc, chủ máy chỉ gõ chữ `aihub`, công cụ đọc hai
        // tệp trong `aihub` — chưa được giao dự án ⇒ không có dự án nào, và đuôi
        // vẫn phải mang đường dẫn (`fill_tails_v2` còn chạy) để phép thử này có nghĩa.
        assert!(dem.tail.contains("aihub/MEMORY.md"), "đuôi: {}", dem.tail);
        assert_eq!(
            crate::sessions::folder_for_session(&id("dem"), &dem.tail, ws, ""),
            None,
            "đường dẫn công cụ đã đặt tên dự án: {}",
            dem.tail
        );
        // Lời tự khai `[tfl5]` ở đầu lượt nói ⇒ đọc được, cùng luật với Claude
        // (luật ấy chỉ nhận tên là THƯ MỤC CÓ THẬT ⇒ dựng gốc thật). Một lượt khai
        // đơn chỉ gieo được khi khớp scope ⇒ phiên mở trong `tfl5`.
        let ws_that = tmp.join("ws");
        std::fs::create_dir_all(ws_that.join("tfl5")).unwrap();
        assert_eq!(
            crate::sessions::folder_for_session(
                &id("khai"),
                &khai.tail,
                &ws_that.to_string_lossy(),
                "tfl5"
            )
            .as_deref(),
            Some("tfl5")
        );
        // Đối chứng: đuôi rỗng (bản trước 12/11) KHÔNG ra được dự án — tức bài
        // này đỏ nếu `fill_tails_v2` bị gỡ.
        assert_eq!(
            crate::sessions::folder_for_session(&id("rong"), "", ws, ""),
            None
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Kho CŨ không có `session_v2` phải đọc được như trước (fail-closed chỉ khi
    /// hỏng thật, không phải khi thiếu bảng của bản mới).
    #[test]
    fn kho_cu_khong_co_bang_v2_van_doc_duoc() {
        let tmp = std::env::temp_dir().join(format!(
            "huba-oc-{}-{}",
            std::process::id(),
            crate::logging::now_iso().replace([':', '.', 'T', 'Z'], "_")
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db = tmp.join("opencode.db");
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE session (
                    id TEXT PRIMARY KEY, title TEXT NOT NULL,
                    directory TEXT NOT NULL, model TEXT, cost REAL DEFAULT 0,
                    tokens_input INTEGER DEFAULT 0, tokens_output INTEGER DEFAULT 0,
                    tokens_reasoning INTEGER DEFAULT 0,
                    tokens_cache_read INTEGER DEFAULT 0,
                    tokens_cache_write INTEGER DEFAULT 0,
                    parent_id TEXT, time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL, time_archived INTEGER
                );
                INSERT INTO session (id,title,directory,time_created,time_updated)
                VALUES ('ses_cu','Một phiên','/Users/x',10,20);",
            )
            .unwrap();
        }
        let got = read_sessions_at(&db).expect("đọc được");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "ses_cu");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
