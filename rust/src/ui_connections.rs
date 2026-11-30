//! K7.7 — dữ liệu của màn «Kết nối» trong `huba ui`: CHỈ ĐỌC, và KHÔNG tự gọi mạng.
//!
//! Ba khối, mỗi khối nói điều ĐO được trên máy này lúc này:
//! - **hubd** — dịch vụ nền có đang chạy không. Đọc `data/hubd.lock` (khoá pid của `hubad`) rồi hỏi hệ điều hành về pid ấy.
//!   Ba câu trả lời khác nhau, không gộp: *đang chạy* · *không chạy* · *chưa đo được* (không đọc nổi khoá, lệnh dò hỏng).
//!   🔴 pid được DÙNG LẠI (CLAUDE.md luật 11b nói điều ấy về tty): pid còn sống mà tên tiến trình không phải hubd ⟹ không chạy.
//! - **Telegram** — bật/tắt, TÊN biến env của token và chat (luật 4: không bao giờ giá trị) + có/thiếu, mốc NHẬN gần nhất và
//!   số tin chưa khép (`tin_den`), mốc huba ghi sổ tin đã GỬI gần nhất. Token có ĐÚNG không là việc của nút «Kiểm kết nối»
//!   (K7.8, gọi `getMe` khi chủ máy bấm) — có biến chưa phải là nối được.
//! - **MCP project-agent** — đường binary mà hubd ĐANG CHẠY được khai (`HUBA_MCP_PROJECT_AGENT` trong môi trường của chính
//!   tiến trình hubd, đọc qua `/proc/<pid>/environ`; vắng ở đó thì tới `huba.env` mà hubd nạp sau khi khởi động), và tệp ấy
//!   có thật không. Hệ không có `/proc` ⟹ «chưa đo».

use std::path::Path;

use serde_json::{json, Value};

use crate::config::Config;

/// Tệp khoá pid của `hubad`, đã đọc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Khoa {
    KhongCo,
    KhongDocDuoc(String),
    NoiDung(String),
}

/// Câu trả lời của hệ điều hành về MỘT pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Song {
    /// Còn sống, kèm tên tiến trình (rỗng = hệ này không cho biết tên).
    Song(String),
    Chet,
    /// Lệnh dò hỏng / hết giờ — KHÔNG phải «chết».
    KhongDo(String),
}

pub fn doc_khoa(lock: &Path) -> Khoa {
    match std::fs::read_to_string(lock) {
        Ok(s) => Khoa::NoiDung(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Khoa::KhongCo,
        Err(e) => Khoa::KhongDocDuoc(e.to_string()),
    }
}

/// Tên tiến trình có phải dịch vụ huba không (`hubad` khi chạy từ target, `hubd` khi đã cài; Windows thêm `.exe`).
fn la_hubd(ten: &str) -> bool {
    let t = ten.trim().to_ascii_lowercase();
    let t = t.rsplit(['/', '\\']).next().unwrap_or("");
    let t = t.strip_suffix(".exe").unwrap_or(t);
    t == "hubd" || t == "hubad" || t.ends_with("-hubd")
}

/// Trạng thái hubd từ khoá + câu trả lời về pid. THUẦN — `do_pid` là cửa hỏi hệ điều hành (test gắn bản giả).
pub fn hubd_tu_khoa(khoa: Khoa, do_pid: &dyn Fn(u32) -> Song) -> Value {
    let chua_do = |ly_do: String| json!({ "trang_thai": "chua_do", "ly_do": ly_do });
    let noi_dung = match khoa {
        Khoa::KhongCo => {
            return json!({
                "trang_thai": "khong_chay",
                "ly_do": "không có tệp khoá — hubd chưa từng chạy với thư mục này, hoặc đã tắt và dọn khoá",
            })
        }
        Khoa::KhongDocDuoc(e) => return chua_do(format!("không đọc được tệp khoá: {e}")),
        Khoa::NoiDung(s) => s,
    };
    let Ok(pid) = noi_dung.trim().parse::<u32>() else {
        return chua_do("tệp khoá không chứa một số pid".to_string());
    };
    match do_pid(pid) {
        Song::Song(ten) if ten.trim().is_empty() || la_hubd(&ten) => {
            json!({ "trang_thai": "dang_chay", "pid": pid, "ten": ten.trim() })
        }
        Song::Song(ten) => json!({
            "trang_thai": "khong_chay",
            "pid": pid,
            "ly_do": format!("khoá trỏ pid {pid}, nhưng pid ấy nay là «{}» — pid đã được dùng lại, hubd không còn", ten.trim()),
        }),
        Song::Chet => json!({
            "trang_thai": "khong_chay",
            "pid": pid,
            "ly_do": format!("khoá trỏ pid {pid} nhưng tiến trình ấy không còn"),
        }),
        Song::KhongDo(e) => {
            let mut v = chua_do(format!("không hỏi được hệ điều hành về pid {pid}: {e}"));
            v["pid"] = json!(pid);
            v
        }
    }
}

/// Hỏi hệ điều hành THẬT về một pid. `ps -p <pid> -o comm=` chạy được trên cả GNU lẫn BSD; Windows dùng `tasklist`.
pub fn do_pid_that(pid: u32) -> Song {
    let p = pid.to_string();
    let opts = || crate::exec::RunOpts {
        timeout: Some(std::time::Duration::from_secs(5)),
        ..Default::default()
    };
    #[cfg(windows)]
    let r = crate::exec::run(
        "tasklist",
        &["/FI", &format!("PID eq {p}"), "/FO", "CSV", "/NH"],
        opts(),
    );
    #[cfg(not(windows))]
    let r = crate::exec::run("ps", &["-p", &p, "-o", "comm="], opts());
    match r {
        Ok(o) if o.timed_out => Song::KhongDo("lệnh dò hết giờ".into()),
        #[cfg(windows)]
        Ok(o) if o.code == Some(0) => {
            if crate::exec::tasklist_has_pid(&o.stdout, &p) {
                Song::Song(o.stdout.split('"').nth(1).unwrap_or("").to_string())
            } else {
                Song::Chet
            }
        }
        #[cfg(not(windows))]
        Ok(o) if o.code == Some(0) && !o.stdout.trim().is_empty() => {
            Song::Song(o.stdout.trim().to_string())
        }
        // `ps -p` thoát 1 khi không có pid ấy.
        #[cfg(not(windows))]
        Ok(o) if o.code == Some(1) => Song::Chet,
        Ok(o) => Song::KhongDo(format!("lệnh dò thoát mã {:?}", o.code)),
        Err(e) => Song::KhongDo(e.to_string()),
    }
}

fn khong_doc_duoc(ly_do: String) -> Value {
    json!({ "doc_duoc": false, "ly_do": ly_do })
}

/// Chiều NHẬN (sổ `tin_den`) và chiều GỬI (mốc huba ghi sổ tin đã gửi) — đọc từ CSDL, chỉ đọc.
fn khoi_nhan_gui(db: &Path) -> (Value, Value) {
    let c = match crate::ui_activity::mo_chi_doc(db) {
        Ok(c) => c,
        Err(e) => return (khong_doc_duoc(e.clone()), khong_doc_duoc(e)),
    };
    // Sổ `tin_den` chỉ hubd tạo, còn tệp CSDL thì lệnh `huba` nào cũng tạo (`main.rs` gọi `Db::open`) ⟹ trên máy hubd chưa
    // từng chạy, trạng thái thật là «có CSDL, thiếu bảng». Đó là một trạng thái BIẾT TRƯỚC: nói bằng lời, không ghi cảnh báo
    // mỗi 15 giây, và không đưa câu «no such table» của SQLite lên màn. Hỏi không được thì để câu truy vấn bên dưới tự nói.
    let co_so_tin_den = c
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'tin_den'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(true);
    let nhan = if !co_so_tin_den {
        khong_doc_duoc(
            "chưa có sổ tin đến — hubd chưa từng chạy với thư mục dữ liệu này".to_string(),
        )
    } else {
        doc_nhan(&c)
    };
    let gui = c
        .query_row(
            "SELECT (SELECT updated_at FROM cursors WHERE k = ?1)",
            [crate::telegram::SENT_KEY],
            |r| Ok(json!({ "doc_duoc": true, "gan_nhat": r.get::<_, Option<String>>(0)? })),
        )
        .unwrap_or_else(|e| {
            crate::logging::warn(
                "ui_connections_table_unreadable",
                json!({ "table": "cursors", "err": e.to_string() }),
            );
            khong_doc_duoc(format!("không đọc được bảng cursors: {e}"))
        });
    (nhan, gui)
}

/// Chiều NHẬN từ sổ `tin_den`: mốc gần nhất · số tin còn trong sổ · số tin chưa chạy xong (`nhan` + `chay`).
fn doc_nhan(c: &rusqlite::Connection) -> Value {
    c.query_row(
        "SELECT max(nhan_luc), count(*), coalesce(sum(buoc IN ('nhan','chay')), 0) FROM tin_den",
        [],
        |r| {
            Ok(json!({
                "doc_duoc": true,
                "gan_nhat": r.get::<_, Option<String>>(0)?,
                "tong": r.get::<_, i64>(1)?,
                "chua_khep": r.get::<_, i64>(2)?,
            }))
        },
    )
    .unwrap_or_else(|e| {
        crate::logging::warn(
            "ui_connections_table_unreadable",
            json!({ "table": "tin_den", "err": e.to_string() }),
        );
        khong_doc_duoc(format!("không đọc được bảng tin_den: {e}"))
    })
}

/// Khối Telegram. Chỉ TÊN biến env và có/thiếu — không bao giờ giá trị.
pub fn khoi_telegram(cfg: &Config) -> Value {
    let bien =
        |ten: &str| json!({ "bien": ten, "co": crate::config::secret_from_env(ten).is_some() });
    let (nhan, gui) = khoi_nhan_gui(&cfg.db);
    json!({
        "bat": cfg.confirm.enabled,
        "token": bien(&cfg.confirm.bot_token_env),
        "chat": bien(&cfg.confirm.chat_id_env),
        "nhan": nhan,
        "gui": gui,
    })
}

/// Giá trị một biến trong khối `environ` (các mục `K=V` ngăn bằng NUL) của một tiến trình. Thuần.
pub fn bien_trong_environ(environ: &[u8], ten: &str) -> Option<String> {
    environ.split(|b| *b == 0).find_map(|muc| {
        let s = String::from_utf8_lossy(muc);
        let (k, v) = s.split_once('=')?;
        (k == ten).then(|| v.to_string())
    })
}

/// Giá trị một biến trong CHỮ của một tệp env (`KEY=VALUE` mỗi dòng) — đọc đúng như `config::load_env_file` (bỏ dòng
/// trống / `#`, bỏ dấu nháy bao quanh, dòng ĐẦU mang khoá ấy thắng kể cả khi giá trị rỗng). Thuần.
pub fn bien_trong_tep_env(text: &str, ten: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            return None;
        }
        let (k, v) = l.split_once('=')?;
        (k.trim() == ten).then(|| v.trim().trim_matches('"').trim_matches('\'').to_string())
    })
}

/// Biến ấy trong `<hub_home>/huba.env` rồi `<hub_home>/.env` (thứ tự của `config::load_env_file`). Không có tệp là chuyện
/// thường; CÓ tệp mà không đọc được thì là «chưa đo», không phải «không khai».
fn bien_tu_tep_env(hub_home: &Path, ten: &str) -> Result<Option<String>, String> {
    for f in ["huba.env", ".env"] {
        let p = hub_home.join(f);
        match std::fs::read_to_string(&p) {
            Ok(t) => {
                if let Some(v) = bien_trong_tep_env(&t, ten) {
                    return Ok(Some(v));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("không đọc được {}: {e}", p.display())),
        }
    }
    Ok(None)
}

/// Khối MCP project-agent, theo thứ hubd ĐANG CHẠY (`pid`) nhìn thấy. Không có hubd / không có `/proc` ⟹ chưa đo.
///
/// Hai nguồn, đúng thứ tự hubd dùng: môi trường lúc khởi động (`/proc/<pid>/environ` — vd biến khai trong unit systemd) THẮNG,
/// rồi tới `huba.env` / `.env` trong `hub_home`. 🔴 Phải đọc cả tệp: hubd nạp tệp ấy bằng `set_var` SAU khi exec, nên biến
/// khai ở đó KHÔNG hiện trong `environ`; chỉ đọc `environ` thì máy khai biến trong `huba.env` bị nói «chưa khai» trong khi
/// hubd đang dùng. `nguon` nói giá trị lấy từ đâu (tệp được đọc LÚC NÀY, không phải lúc hubd khởi động — màn nói rõ điều ấy).
pub fn khoi_mcp(pid_hubd: Option<u32>, proc_root: &Path, hub_home: &Path) -> Value {
    const BIEN: &str = "HUBA_MCP_PROJECT_AGENT";
    let chua_do = |ly_do: String| json!({ "trang_thai": "chua_do", "bien": BIEN, "ly_do": ly_do });
    let Some(pid) = pid_hubd else {
        return chua_do("hubd không chạy nên không có môi trường nào để đọc".into());
    };
    let p = proc_root.join(pid.to_string()).join("environ");
    let environ = match std::fs::read(&p) {
        Ok(b) => b,
        Err(e) => return chua_do(format!("không đọc được {}: {e}", p.display())),
    };
    let (gia_tri, nguon) = match bien_trong_environ(&environ, BIEN) {
        Some(v) => (Some(v), "moi_truong"),
        None => match bien_tu_tep_env(hub_home, BIEN) {
            Ok(v) => (v, "tep_env"),
            Err(e) => return chua_do(e),
        },
    };
    match gia_tri.filter(|v| !v.trim().is_empty()) {
        None => json!({
            "trang_thai": "chua_khai",
            "bien": BIEN,
            "ly_do": "hubd đang chạy không được khai biến này ⟹ tài khoản opencode không được gắn MCP project-agent",
        }),
        Some(duong) => {
            let co = Path::new(&duong).is_file();
            json!({
                "trang_thai": if co { "co" } else { "thieu_tep" },
                "bien": BIEN,
                "duong": duong,
                "nguon": nguon,
            })
        }
    }
}

/// Toàn bộ dữ liệu màn «Kết nối».
pub fn connections_json(cfg: &Config) -> Value {
    let lock = cfg.hub_home.join("data").join("hubd.lock");
    let hubd = hubd_tu_khoa(doc_khoa(&lock), &do_pid_that);
    let pid = (hubd["trang_thai"] == "dang_chay")
        .then(|| hubd["pid"].as_u64().map(|p| p as u32))
        .flatten();
    json!({
        "hubd": hubd,
        "telegram": khoi_telegram(cfg),
        "mcp": khoi_mcp(pid, Path::new("/proc"), &cfg.hub_home),
        "khoa": lock.display().to_string(),
    })
}
