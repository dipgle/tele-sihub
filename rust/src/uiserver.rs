//! Lõi bảo mật của giao diện web cục bộ (`huba ui`) — HÀM THUẦN: nhận `Req`, trả `Resp`, không đụng ổ cắm.
//!
//! W1 của `docs/ui/ke-hoach-cong-viec.md`. Cổng 127.0.0.1 KHÔNG phải hàng rào: mọi tiến trình cùng máy gọi được, và một
//! trang web lạ trong trình duyệt của chủ máy cũng bắn được yêu cầu vào đó (DNS-rebinding, CSRF). Giao diện này sẽ GÕ được
//! vào phiên CLI, nên hở là hở lệnh. Thứ tự kiểm — mỗi tầng chặn trước tầng sau, và KHÔNG tầng nào đốt vé:
//!
//! 1. `Host` phải là `127.0.0.1:<cổng>` hoặc `localhost:<cổng>` (chống DNS-rebinding: trang `evil.com` trỏ DNS về
//!    127.0.0.1 vẫn gửi `Host: evil.com`).
//! 2. Không phải GET ⟹ `Origin` phải là chính nó (chống CSRF; `SameSite=Strict` là lớp thứ hai, không thay thế).
//! 3. Thân > [`MAX_BODY`] ⟹ 413.
//! 4. `GET /?t=<vé>`: vé MỘT LẦN, đúng ⟹ cookie phiên `HttpOnly; SameSite=Strict`, rồi 303 về `/` (vé rời thanh địa chỉ).
//! 5. Mọi thứ còn lại cần cookie phiên đúng (so sánh thời gian không đổi) ⟹ không thì 401.
//! 6. Định tuyến: `/api/*` và tệp tĩnh từ `ui_dir`. Tệp tĩnh KHÔNG thoát khỏi `ui_dir` (phân giải thật + so tiền tố, nên cả
//!    liên kết mềm dẫn ra ngoài cũng bị chặn).
//!
//! Token: 128 bit từ hệ điều hành (`getrandom`); không lấy được ⟹ KHÔNG dựng (không bao giờ rơi về khoá yếu).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

pub use crate::localserver::MAX_BODY;
use crate::localserver::{parse_form, percent_decode, Req};

/// Tên cookie phiên.
pub const COOKIE: &str = "huba_ui";

#[derive(Debug, Clone)]
pub struct Resp {
    pub status: u16,
    pub ctype: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Bộ nhớ đệm danh sách phiên. `snapshot` tốn ~4,7 giây (đo 23/11: 11 phiên) nên KHÔNG tính theo từng yêu cầu — một thread
/// riêng làm mới, giao diện đọc bản đệm. Lỗi làm mới KHÔNG xoá bản cũ: giao diện phải thấy «dữ liệu cũ + lỗi», không thấy «0 phiên».
#[derive(Default)]
struct SessionsCache {
    data: Option<serde_json::Value>,
    ok_at_ms: Option<i64>,
    tried_at_ms: Option<i64>,
    error: Option<String>,
}

/// Nhà cung cấp nội dung một phiên: nhận hàng phiên (JSON trong bản đệm) + giới hạn, trả JSON hoặc lời lỗi.
pub type StreamFn =
    Box<dyn Fn(&serde_json::Value, usize) -> Result<serde_json::Value, String> + Send + Sync>;

/// Trần/mặc định số sự kiện của `/api/sessions/<id>/stream` (kẹp phía máy chủ, không tin tham số).
const STREAM_DEFAULT: usize = 80;
const STREAM_MAX: usize = 300;

/// Nhà cung cấp việc GỬI tin vào phiên (K4): nhận hàng phiên (JSON trong bản đệm) + chữ, trả kết cục. Mã chạy thật gắn
/// `ui_send::send`; test gắn bản giả — nhờ vậy hàng rào của đường POST kiểm được mà không đụng Terminal nào.
/// Cửa khoá/mở khoá một tài khoản (K6.3): (tên, khoá?) ⟹ lời của cửa ghi + JSON tài khoản MỚI (để thay bản đệm ngay) hoặc lời từ chối.
pub type LockFn =
    Box<dyn Fn(&str, bool) -> Result<(String, Option<serde_json::Value>), String> + Send + Sync>;

/// Cửa đổi model/effort (K6.4): (tên, model, effort) — `None` = mặc định của CLI.
pub type ModelFn = Box<
    dyn Fn(
            &str,
            Option<String>,
            Option<String>,
        ) -> Result<(String, Option<serde_json::Value>), String>
        + Send
        + Sync,
>;

/// Cửa bật trang `huba accounts` (K6.5): trả URL có vé một lần, hoặc lời lỗi.
pub type OpenPageFn = Box<dyn Fn() -> Result<String, String> + Send + Sync>;

/// Cửa «Kiểm kết nối Telegram» (K7.8): hỏi `getMe` MỘT lần. Mã chạy thật gắn `telegram::health`; test gắn bản giả.
pub type TelegramCheckFn = Box<dyn Fn() -> crate::adapters::Health + Send + Sync>;

/// Cửa sửa MỘT trường cấu hình (K7.12): (khoá, giá trị, revision màn đã đọc) ⟹ (lời xác nhận, bản settings đọc LẠI).
pub type SettingsFn = Box<
    dyn Fn(
            &str,
            &serde_json::Value,
            &str,
        ) -> Result<(String, Option<serde_json::Value>), crate::ui_settings::Loi>
        + Send
        + Sync,
>;

pub type SendFn = Box<dyn Fn(&serde_json::Value, &str) -> crate::ui_send::SendResult + Send + Sync>;

/// Số kết quả gửi gần nhất được nhớ theo `client_id` (để bấm lặp/mạng retry không gõ hai lần). Trần cố định: bộ nhớ không phình.
const SEND_REMEMBER: usize = 200;

/// Sổ chống gõ hai lần: `client_id` đã có kết quả (nhớ SEND_REMEMBER cái gần nhất), `client_id` và phiên đang được gửi.
#[derive(Default)]
struct SendBook {
    done: std::collections::VecDeque<(String, serde_json::Value)>,
    in_flight: std::collections::HashSet<String>,
    busy_sessions: std::collections::HashSet<String>,
}

pub struct UiState {
    pub port: u16,
    pub ui_dir: PathBuf,
    session: String,
    ticket: String,
    ticket_used: AtomicBool,
    sessions: RwLock<SessionsCache>,
    usage: RwLock<SessionsCache>,
    accounts: RwLock<SessionsCache>,
    activity: RwLock<SessionsCache>,
    projects: RwLock<SessionsCache>,
    connections: RwLock<SessionsCache>,
    settings: RwLock<SessionsCache>,
    stream_fn: RwLock<Option<StreamFn>>,
    send_fn: RwLock<Option<SendFn>>,
    lock_fn: RwLock<Option<LockFn>>,
    model_fn: RwLock<Option<ModelFn>>,
    open_page_fn: RwLock<Option<OpenPageFn>>,
    telegram_check_fn: RwLock<Option<TelegramCheckFn>>,
    settings_fn: RwLock<Option<SettingsFn>>,
    sends: std::sync::Mutex<SendBook>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 16 byte ngẫu nhiên của hệ điều hành ⟹ 32 chữ số hex.
fn random_hex() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b)
        .map_err(|e| format!("không lấy được số ngẫu nhiên từ hệ điều hành: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

impl UiState {
    /// Dựng trạng thái. Lỗi nếu hệ điều hành không cấp được số ngẫu nhiên — KHÔNG rơi về khoá yếu.
    pub fn try_new(port: u16, ui_dir: PathBuf) -> Result<Self, String> {
        let session = random_hex()?;
        let mut ticket = random_hex()?;
        // Xác suất 2^-128, nhưng «vé trùng khoá phiên» là lỗ hổng thật nên không để nó xảy ra.
        while ticket == session {
            ticket = random_hex()?;
        }
        Ok(UiState {
            port,
            ui_dir,
            session,
            ticket,
            ticket_used: AtomicBool::new(false),
            sessions: RwLock::new(SessionsCache::default()),
            usage: RwLock::new(SessionsCache::default()),
            accounts: RwLock::new(SessionsCache::default()),
            activity: RwLock::new(SessionsCache::default()),
            projects: RwLock::new(SessionsCache::default()),
            connections: RwLock::new(SessionsCache::default()),
            settings: RwLock::new(SessionsCache::default()),
            stream_fn: RwLock::new(None),
            send_fn: RwLock::new(None),
            lock_fn: RwLock::new(None),
            model_fn: RwLock::new(None),
            open_page_fn: RwLock::new(None),
            telegram_check_fn: RwLock::new(None),
            settings_fn: RwLock::new(None),
            sends: std::sync::Mutex::new(SendBook::default()),
        })
    }

    /// Gắn cửa khoá/mở khoá tài khoản (mã chạy thật gắn `accounts::set_locked`, `via = "ui"`; test gắn bản giả).
    pub fn set_lock_provider(&self, f: LockFn) {
        *self.lock_fn.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// Gắn cửa bật trang `huba accounts` (mã chạy thật: [`bat_trang_tai_khoan`]; test gắn bản giả).
    pub fn set_open_page_provider(&self, f: OpenPageFn) {
        *self.open_page_fn.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// Gắn cửa «Kiểm kết nối Telegram» (mã chạy thật: `telegram::health` — gọi `getMe` ra mạng; test gắn bản giả).
    pub fn set_telegram_check_provider(&self, f: TelegramCheckFn) {
        *self
            .telegram_check_fn
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// Gắn cửa đổi model/effort (mã chạy thật gắn `accounts::doi_model_effort`, `via = "ui"`; test gắn bản giả).
    pub fn set_model_provider(&self, f: ModelFn) {
        *self.model_fn.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// Gắn nhà cung cấp việc gửi tin (mã chạy thật gắn `ui_send::send`; test gắn bản giả).
    pub fn set_send_provider(&self, f: SendFn) {
        *self.send_fn.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// Ghi kết quả một lần làm mới danh sách phiên. `Ok` thay bản đệm; `Err` giữ bản cũ và ghi lỗi.
    pub fn put_sessions(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.sessions.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    /// Ghi kết quả một lần làm mới thống kê token (K5). Cùng luật với danh sách phiên: lỗi GIỮ bản cũ.
    pub fn put_usage(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.usage.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    /// Ghi kết quả một lần làm mới danh sách tài khoản (K6). Lỗi GIỮ bản cũ.
    pub fn put_accounts(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.accounts.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    /// Ghi kết quả một lần làm mới dữ liệu màn «Hoạt động» (K7.1). Lỗi GIỮ bản cũ.
    pub fn put_activity(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.activity.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    fn activity_json(&self) -> serde_json::Value {
        let c = self.activity.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    /// Ghi kết quả một lần làm mới danh sách dự án (K7.4). Lỗi GIỮ bản cũ.
    pub fn put_projects(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.projects.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    fn projects_json(&self) -> serde_json::Value {
        let c = self.projects.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    /// Ghi kết quả một lần làm mới dữ liệu màn «Kết nối» (K7.7). Lỗi GIỮ bản cũ.
    pub fn put_connections(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.connections.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    fn connections_json(&self) -> serde_json::Value {
        let c = self.connections.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    /// Ghi kết quả một lần đọc cấu hình cho màn «Cài đặt» (K7.11). Lỗi GIỮ bản cũ.
    pub fn put_settings(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.settings.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);
        match r {
            Ok(v) => {
                c.data = Some(v);
                c.ok_at_ms = Some(now);
                c.error = None;
            }
            Err(e) => c.error = Some(e),
        }
    }

    fn settings_json(&self) -> serde_json::Value {
        let c = self.settings.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    /// Gắn cửa sửa một trường cấu hình (mã chạy thật: `ui_settings::sua`, `via = "ui"`; test gắn bản giả).
    pub fn set_settings_provider(&self, f: SettingsFn) {
        *self.settings_fn.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn accounts_json(&self) -> serde_json::Value {
        let c = self.accounts.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    fn usage_json(&self) -> serde_json::Value {
        let c = self.usage.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    /// Gắn nhà cung cấp nội dung phiên (mã chạy thật gắn `sessions::stream`; test gắn bản giả).
    pub fn set_stream_provider(&self, f: StreamFn) {
        *self.stream_fn.write().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// Hàng phiên (JSON) theo id trong bản đệm; `None` nếu id không có trong danh sách đang đệm.
    fn session_row(&self, id: &str) -> Option<serde_json::Value> {
        let c = self.sessions.read().unwrap_or_else(|e| e.into_inner());
        c.data
            .as_ref()?
            .get("sessions")?
            .as_array()?
            .iter()
            .find(|s| s.get("session_id").and_then(|v| v.as_str()) == Some(id))
            .cloned()
    }

    fn sessions_json(&self) -> serde_json::Value {
        let c = self.sessions.read().unwrap_or_else(|e| e.into_inner());
        serde_json::json!({
            "loading": c.tried_at_ms.is_none(),
            "error": c.error,
            "ok_at_ms": c.ok_at_ms,
            "now_ms": now_ms(),
            "data": c.data,
        })
    }

    /// Như [`try_new`] nhưng dừng chương trình khi không có số ngẫu nhiên (dùng trong test).
    pub fn new(port: u16, ui_dir: PathBuf) -> Self {
        Self::try_new(port, ui_dir)
            .expect("uiserver: không có số ngẫu nhiên ⟹ không dựng giao diện")
    }

    /// Vé một lần để ghép vào URL đầu tiên.
    pub fn ticket(&self) -> &str {
        &self.ticket
    }

    /// Giá trị cookie phiên (test dùng; mã chạy thật chỉ đưa nó qua `Set-Cookie`).
    pub fn session(&self) -> &str {
        &self.session
    }

    fn hosts(&self) -> [String; 2] {
        [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ]
    }

    fn origins(&self) -> [String; 2] {
        [
            format!("http://127.0.0.1:{}", self.port),
            format!("http://localhost:{}", self.port),
        ]
    }
}

/// So sánh không rò độ dài-khớp qua thời gian (độ dài khác ⟹ sai ngay; chỉ độ dài là lộ, mà nó cố định 32).
fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; \
                   frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

fn mk(status: u16, ctype: &str, body: impl Into<Vec<u8>>) -> Resp {
    Resp {
        status,
        ctype: ctype.to_string(),
        headers: vec![],
        body: body.into(),
    }
}

fn text(status: u16, msg: &str) -> Resp {
    mk(status, "text/plain; charset=utf-8", msg.as_bytes().to_vec())
}

/// Gắn tiêu đề an toàn lên MỌI phản hồi (kể cả lỗi).
fn finish(mut r: Resp) -> Resp {
    for (k, v) in [
        ("X-Content-Type-Options", "nosniff"),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Frame-Options", "DENY"),
        ("Content-Security-Policy", CSP),
    ] {
        r.headers.push((k.to_string(), v.to_string()));
    }
    r
}

fn cookie_value<'a>(req: &'a Req, name: &str) -> Option<&'a str> {
    let h = req.headers.get("cookie")?;
    h.split(';').find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == name).then_some(v)
    })
}

pub fn handle(state: &UiState, req: &Req) -> Resp {
    finish(route(state, req))
}

fn route(state: &UiState, req: &Req) -> Resp {
    // 1. Host
    let host = req.headers.get("host").map(|h| h.to_ascii_lowercase());
    match host {
        Some(h) if state.hosts().contains(&h) => {}
        _ => return text(403, "Host không hợp lệ"),
    }
    // 2. Origin khi không phải GET
    let is_get = req.method.eq_ignore_ascii_case("GET");
    if !is_get {
        match req.headers.get("origin") {
            Some(o) if state.origins().iter().any(|ok| ok == o) => {}
            _ => return text(403, "Origin không hợp lệ"),
        }
    }
    // 3. Thân
    if req.body.len() > MAX_BODY {
        return text(413, "Thân yêu cầu quá lớn");
    }
    let (path, query) = match req.target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (req.target.as_str(), ""),
    };
    // 4. Đổi vé lấy cookie
    if is_get && path == "/" && query.split('&').any(|kv| kv.starts_with("t=")) {
        let t = parse_form(query).get("t").cloned().unwrap_or_default();
        if ct_eq(&t, &state.ticket)
            && state
                .ticket_used
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            let mut r = mk(303, "text/plain; charset=utf-8", Vec::new());
            r.headers.push(("Location".into(), "/".into()));
            r.headers.push((
                "Set-Cookie".into(),
                format!(
                    "{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/",
                    state.session
                ),
            ));
            return r;
        }
        return text(401, "Vé không đúng hoặc đã dùng");
    }
    // 5. Cookie phiên
    match cookie_value(req, COOKIE) {
        Some(v) if ct_eq(v, &state.session) => {}
        _ => return text(401, "Cần đăng nhập bằng vé"),
    }
    // 6. Định tuyến
    if !is_get {
        if req.method.eq_ignore_ascii_case("POST") {
            if let Some(id) = path
                .strip_prefix("/api/sessions/")
                .and_then(|r| r.strip_suffix("/send"))
            {
                return send_route(state, id, req);
            }
            if let Some(ten) = path
                .strip_prefix("/api/accounts/")
                .and_then(|r| r.strip_suffix("/lock"))
            {
                return lock_route(state, ten, req);
            }
            if path == "/api/accounts-page/open" {
                let guard = state.open_page_fn.read().unwrap_or_else(|e| e.into_inner());
                let Some(f) = guard.as_ref() else {
                    return err_json(503, "chưa cấu hình cửa mở trang tài khoản");
                };
                return match f() {
                    Ok(url) => json_resp(200, serde_json::json!({"data": {"url": url}})),
                    Err(e) => {
                        crate::logging::warn(
                            "ui_accounts_page_open_failed",
                            serde_json::json!({"err": e}),
                        );
                        err_json(502, &e)
                    }
                };
            }
            // K7.8 — phép dò DUY NHẤT của màn «Kết nối» đi ra mạng, và chỉ ở đây: sau Host + Origin + cookie, theo một cú
            // bấm. Telegram từ chối (`ok:false`) là một KẾT QUẢ đo ⟹ vẫn 200; chỉ thiếu cửa mới là lỗi máy chủ.
            if path == "/api/settings" {
                return settings_route(state, req);
            }
            if path == "/api/connections/telegram/check" {
                let guard = state
                    .telegram_check_fn
                    .read()
                    .unwrap_or_else(|e| e.into_inner());
                let Some(f) = guard.as_ref() else {
                    return err_json(503, "chưa cấu hình cửa kiểm Telegram");
                };
                let h = f();
                crate::logging::info(
                    "ui_telegram_checked",
                    serde_json::json!({ "ok": h.ok, "via": "ui" }),
                );
                return json_resp(
                    200,
                    serde_json::json!({ "data": { "ok": h.ok, "detail": h.detail } }),
                );
            }
            if let Some(ten) = path
                .strip_prefix("/api/accounts/")
                .and_then(|r| r.strip_suffix("/model"))
            {
                return model_route(state, ten, req);
            }
        }
        return text(405, "Không có thao tác ghi này");
    }
    if path == "/api/health" {
        return mk(200, "application/json", br#"{"ok":true}"#.to_vec());
    }
    if path == "/api/sessions" {
        return mk(
            200,
            "application/json",
            state.sessions_json().to_string().into_bytes(),
        );
    }
    if path == "/api/accounts" {
        return mk(
            200,
            "application/json",
            state.accounts_json().to_string().into_bytes(),
        );
    }
    if path == "/api/usage" {
        return mk(
            200,
            "application/json",
            state.usage_json().to_string().into_bytes(),
        );
    }
    if path == "/api/projects" {
        return mk(
            200,
            "application/json",
            state.projects_json().to_string().into_bytes(),
        );
    }
    if path == "/api/settings" {
        return mk(
            200,
            "application/json",
            state.settings_json().to_string().into_bytes(),
        );
    }
    if path == "/api/connections" {
        return mk(
            200,
            "application/json",
            state.connections_json().to_string().into_bytes(),
        );
    }
    if path == "/api/activity" {
        return mk(
            200,
            "application/json",
            state.activity_json().to_string().into_bytes(),
        );
    }
    if let Some(rest) = path.strip_prefix("/api/sessions/") {
        if let Some(id) = rest.strip_suffix("/stream") {
            return stream_route(state, id, query);
        }
    }
    if path.starts_with("/api/") {
        return text(404, "Không có đường API này");
    }
    serve_static(&state.ui_dir, path)
}

/// `POST /api/settings` thân `{"key": chuỗi, "value": bất kỳ, "revision": chuỗi}` (K7.12). Hàng rào (JSON · đủ ba trường)
/// chạy TRƯỚC cửa ghi. Revision lệch và lời từ chối đều là 409 nhưng mang `code` riêng: màn phải nạp lại ở ca đầu, và chỉ
/// hiện lời ở ca sau. Thành công ⟹ thay bản đệm NGAY bằng bản đọc lại từ tệp.
fn settings_route(state: &UiState, req: &Req) -> Resp {
    let is_json = req
        .headers
        .get("content-type")
        .map(|c| {
            c.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
        .unwrap_or(false);
    if !is_json {
        return err_json(415, "Chỉ nhận application/json");
    }
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
        return err_json(400, "Thân không phải JSON");
    };
    let key = body
        .get("key")
        .and_then(|k| k.as_str())
        .unwrap_or("")
        .trim();
    let revision = body.get("revision").and_then(|r| r.as_str()).unwrap_or("");
    let Some(value) = body.get("value") else {
        return err_json(400, "thiếu «value»");
    };
    if key.is_empty() || key.len() > 200 {
        return err_json(400, "thiếu «key»");
    }
    if revision.is_empty() {
        return err_json(
            400,
            "thiếu «revision» — màn phải gửi lại vân tay tệp nó đã đọc",
        );
    }
    let guard = state.settings_fn.read().unwrap_or_else(|e| e.into_inner());
    let Some(f) = guard.as_ref() else {
        return err_json(503, "chưa cấu hình cửa sửa cấu hình");
    };
    match f(key, value, revision) {
        Ok((msg, moi)) => {
            if let Some(v) = &moi {
                state.put_settings(Ok(v.clone()), now_ms());
            }
            json_resp(
                200,
                serde_json::json!({ "data": { "msg": msg, "settings": moi } }),
            )
        }
        Err(crate::ui_settings::Loi::LechRevision(hien)) => json_resp(
            409,
            serde_json::json!({
                "error": "tệp cấu hình đã đổi từ lúc màn đọc — chưa ghi gì",
                "code": "lech_revision",
                "revision": hien,
                "data": null,
            }),
        ),
        Err(crate::ui_settings::Loi::TuChoi(loi)) => {
            crate::logging::warn(
                "ui_settings_refused",
                serde_json::json!({ "key": key, "err": loi, "via": "ui" }),
            );
            json_resp(
                409,
                serde_json::json!({ "error": loi, "code": "tu_choi", "data": null }),
            )
        }
    }
}

fn json_resp(status: u16, v: serde_json::Value) -> Resp {
    mk(status, "application/json", v.to_string().into_bytes())
}

/// Id phiên đi vào việc tìm TỆP nhật ký / khoá sổ ⟹ chỉ nhận [A-Za-z0-9_-]{1,80}.
fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn err_json(status: u16, msg: &str) -> Resp {
    json_resp(status, serde_json::json!({ "error": msg, "data": null }))
}

/// `POST /api/sessions/<id>/send` (K4) — gõ một tin vào phiên. Thứ tự: kiểu nội dung JSON (chặn biểu mẫu `text/plain`
/// không cần preflight) → thân → id phiên → phiên có trong bản đệm → có nhà cung cấp → CHỐNG GÕ HAI LẦN → gửi.
///
/// Chống gõ hai lần: `client_id` do trang sinh MỖI lần bấm. Đã có kết quả ⟹ trả lại đúng kết quả ấy (`replayed`), KHÔNG
/// gõ nữa — kể cả kết quả mơ hồ; đang gửi ⟹ 409; cùng phiên đang được gửi tin khác ⟹ 409 (hai tin không gõ chồng nhau).
/// Mọi kết cục tới được nhà cung cấp đều trả 200 kèm `result` để trang hiển thị; chỉ lỗi đầu vào/hàng rào mới là mã khác.
/// `POST /api/accounts/<tên>/lock` thân `{"locked": bool}` (K6.3). Hàng rào chạy TRƯỚC cửa ghi; cửa ghi từ chối ⟹ 409 kèm
/// lời nguyên văn; thành công ⟹ thay bản đệm tài khoản NGAY (không đợi lượt làm mới 15 giây).
/// Hàng rào chung của các cửa GHI tài khoản: tên hợp lệ + thân JSON. `Err` là câu trả lời (400/415) — gọi trước cửa ghi.
fn acc_body(raw: &str, req: &Req) -> Result<(String, serde_json::Value), Resp> {
    let ten = percent_decode(raw);
    let ten_ok = (1..=64).contains(&ten.len())
        && ten
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ten_ok {
        return Err(err_json(400, "tên tài khoản không hợp lệ"));
    }
    let is_json = req
        .headers
        .get("content-type")
        .map(|c| {
            c.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
        .unwrap_or(false);
    if !is_json {
        return Err(err_json(415, "Chỉ nhận application/json"));
    }
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
        return Err(err_json(400, "Thân không phải JSON"));
    };
    Ok((ten, body))
}

/// Kết quả của một cửa ghi tài khoản ⟹ câu trả lời; thành công thì thay bản đệm tài khoản NGAY.
fn acc_ket_qua(
    state: &UiState,
    ten: &str,
    su_kien: &str,
    r: Result<(String, Option<serde_json::Value>), String>,
) -> Resp {
    match r {
        Ok((msg, moi)) => {
            if let Some(v) = moi {
                state.put_accounts(Ok(v), now_ms());
            }
            json_resp(
                200,
                serde_json::json!({"data": {"message": msg, "account": ten}}),
            )
        }
        Err(e) => {
            crate::logging::warn(su_kien, serde_json::json!({"account": ten, "err": e}));
            err_json(409, &e)
        }
    }
}

/// `POST /api/accounts/<tên>/model` thân `{"model": chuỗi|null, "effort": chuỗi|null}` (K6.4). Thiếu trường = null.
fn model_route(state: &UiState, raw: &str, req: &Req) -> Resp {
    let (ten, body) = match acc_body(raw, req) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let chuoi = |k: &str| -> Result<Option<String>, Resp> {
        match body.get(k) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(err_json(
                400,
                &format!("trường {k} phải là chuỗi hoặc null"),
            )),
        }
    };
    let model = match chuoi("model") {
        Ok(v) => v,
        Err(r) => return r,
    };
    let effort = match chuoi("effort") {
        Ok(v) => v,
        Err(r) => return r,
    };
    let guard = state.model_fn.read().unwrap_or_else(|e| e.into_inner());
    let Some(f) = guard.as_ref() else {
        return err_json(503, "chưa cấu hình cửa đổi model");
    };
    acc_ket_qua(
        state,
        &ten,
        "ui_account_model_refused",
        f(&ten, model, effort),
    )
}

fn lock_route(state: &UiState, raw: &str, req: &Req) -> Resp {
    let (ten, body) = match acc_body(raw, req) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let Some(khoa) = body.get("locked").and_then(|v| v.as_bool()) else {
        return err_json(400, "thiếu trường locked (true/false)");
    };
    let guard = state.lock_fn.read().unwrap_or_else(|e| e.into_inner());
    let Some(f) = guard.as_ref() else {
        return err_json(503, "chưa cấu hình cửa khoá tài khoản");
    };
    acc_ket_qua(state, &ten, "ui_account_lock_refused", f(&ten, khoa))
}

fn send_route(state: &UiState, raw_id: &str, req: &Req) -> Resp {
    let id = percent_decode(raw_id);
    if !valid_session_id(&id) {
        return err_json(400, "id phiên không hợp lệ");
    }
    let is_json = req
        .headers
        .get("content-type")
        .map(|c| {
            c.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
        .unwrap_or(false);
    if !is_json {
        return err_json(415, "Chỉ nhận application/json");
    }
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
        return err_json(400, "Thân không phải JSON");
    };
    let client_id = body.get("client_id").and_then(|v| v.as_str()).unwrap_or("");
    let valid_client = (8..=64).contains(&client_id.len())
        && client_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid_client {
        return err_json(400, "client_id phải là 8–64 ký tự [A-Za-z0-9_-]");
    }
    let Some(text) = body.get("text").and_then(|v| v.as_str()) else {
        return err_json(400, "thiếu trường text (chuỗi)");
    };
    let Some(row) = state.session_row(&id) else {
        return err_json(404, "không có phiên này trong danh sách");
    };
    let guard = state.send_fn.read().unwrap_or_else(|e| e.into_inner());
    let Some(f) = guard.as_ref() else {
        return err_json(503, "chưa cấu hình đường gửi tin vào phiên");
    };
    {
        let mut b = state.sends.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, v)) = b.done.iter().find(|(c, _)| c == client_id) {
            let mut v = v.clone();
            v["data"]["replayed"] = serde_json::json!(true);
            return json_resp(200, v);
        }
        if b.in_flight.contains(client_id) {
            return err_json(409, "tin này đang được gửi");
        }
        if b.busy_sessions.contains(&id) {
            return err_json(409, "phiên đang nhận một tin khác — chờ xong rồi gửi tiếp");
        }
        b.in_flight.insert(client_id.to_string());
        b.busy_sessions.insert(id.clone());
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&row, text)))
        .unwrap_or_else(|_| crate::ui_send::SendResult {
            outcome: crate::ui_send::Outcome::Failed,
            message: "việc gửi bị lỗi nội bộ (panic) — xem phiên trước khi gửi lại".into(),
        });
    let resp = serde_json::json!({
        "data": { "result": r.outcome.as_str(), "message": r.message, "replayed": false },
        "now_ms": now_ms(),
        "error": null,
    });
    {
        let mut b = state.sends.lock().unwrap_or_else(|e| e.into_inner());
        b.in_flight.remove(client_id);
        b.busy_sessions.remove(&id);
        b.done.push_back((client_id.to_string(), resp.clone()));
        while b.done.len() > SEND_REMEMBER {
            b.done.pop_front();
        }
    }
    json_resp(200, resp)
}

/// `GET /api/sessions/<id>/stream[?limit=N]`. `<id>` đi vào việc tìm TỆP nhật ký ⟹ chỉ nhận [A-Za-z0-9_-]{1,80} (sai ⟹ 400,
/// không phải 404: không cho thử dò); id phải CÓ trong bản đệm (lạ ⟹ 404, không chạm nhà cung cấp); `limit` kẹp trong [1, 300].
fn stream_route(state: &UiState, raw_id: &str, query: &str) -> Resp {
    let id = percent_decode(raw_id);
    if !valid_session_id(&id) {
        return json_resp(
            400,
            serde_json::json!({ "error": "id phiên không hợp lệ", "data": null }),
        );
    }
    let limit = parse_form(query)
        .get("limit")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|n| *n >= 0)
        .map(|n| (n as usize).clamp(1, STREAM_MAX))
        .unwrap_or(STREAM_DEFAULT);
    let Some(row) = state.session_row(&id) else {
        return json_resp(
            404,
            serde_json::json!({ "error": "không có phiên này trong danh sách", "data": null }),
        );
    };
    let guard = state.stream_fn.read().unwrap_or_else(|e| e.into_inner());
    let Some(f) = guard.as_ref() else {
        return json_resp(
            503,
            serde_json::json!({ "error": "chưa cấu hình nguồn nội dung phiên", "data": null }),
        );
    };
    match f(&row, limit) {
        Ok(v) => json_resp(
            200,
            serde_json::json!({ "data": v, "now_ms": now_ms(), "error": null }),
        ),
        Err(e) => {
            crate::logging::warn(
                "ui_stream_failed",
                serde_json::json!({ "session": id, "err": e }),
            );
            json_resp(500, serde_json::json!({ "error": e, "data": null }))
        }
    }
}

/// Tệp tĩnh dưới `ui_dir`. `400` cho đường dẫn dị dạng, `404` cho không thấy HOẶC thoát khỏi `ui_dir`.
fn serve_static(ui_dir: &Path, path: &str) -> Resp {
    let decoded = percent_decode(path);
    if decoded.contains('\0') || decoded.contains('\\') || !decoded.starts_with('/') {
        return text(400, "Đường dẫn không hợp lệ");
    }
    let rel = decoded.trim_start_matches('/');
    let segs: Vec<&str> = if rel.is_empty() {
        vec!["index.html"]
    } else {
        rel.split('/').collect()
    };
    // `trim_start_matches('/')` đã nuốt MỌI dấu `/` đầu ⟹ `//etc/passwd` thành `etc/passwd`; vì vậy kiểm lại bản gốc.
    if decoded.starts_with("//") || segs.iter().any(|s| s.is_empty() || *s == "." || *s == "..") {
        return text(400, "Đường dẫn không hợp lệ");
    }
    let mut target = ui_dir.to_path_buf();
    for s in &segs {
        target.push(s);
    }
    let (Ok(root), Ok(file)) = (ui_dir.canonicalize(), target.canonicalize()) else {
        return text(404, "Không thấy");
    };
    if !file.starts_with(&root) || !file.is_file() {
        return text(404, "Không thấy");
    }
    match std::fs::read(&file) {
        Ok(bytes) => mk(200, ctype_of(&file), bytes),
        Err(_) => text(404, "Không thấy"),
    }
}

fn ctype_of(p: &Path) -> &'static str {
    match p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("txt") | Some("md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

// ── Vòng lắng nghe thật (W1.8) ─────────────────────────────────────────────────────────────────

/// Số kết nối xử lý cùng lúc tối đa: một máy một chủ nhân, 32 là thừa; trần này chỉ để một vòng lặp lỗi/kẻ lạ không đẻ
/// thread vô hạn.
const MAX_CONN: usize = 32;
/// Quá hạn đọc/ghi một kết nối: không để một ổ cắm treo giữ thread mãi.
const IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Thư mục giao diện mặc định: env `HUBA_UI_DIR` → `<thư mục chứa huba>/ui` (gói cài) → `<hub_home>/ui` → `<hub_home>/docs/ui`
/// (cây mã). Chỉ nhận thư mục CÓ `index.html`.
pub fn default_ui_dir(hub_home: &Path) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(d) = std::env::var("HUBA_UI_DIR") {
        if !d.trim().is_empty() {
            cands.push(PathBuf::from(d));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("ui"));
        }
    }
    cands.push(hub_home.join("ui"));
    cands.push(hub_home.join("docs").join("ui"));
    cands.into_iter().find(|d| d.join("index.html").is_file())
}

/// Chạy vòng nhận kết nối trên `listener` (chặn mãi mãi). Mỗi kết nối một thread, có hạn đọc/ghi và trần số kết nối.
pub fn serve_loop(listener: std::net::TcpListener, state: std::sync::Arc<UiState>) {
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;
    let live = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(s) => s,
            Err(e) => {
                crate::logging::warn(
                    "ui_accept_failed",
                    serde_json::json!({ "err": e.to_string() }),
                );
                continue;
            }
        };
        if live.fetch_add(1, Ordering::SeqCst) >= MAX_CONN {
            live.fetch_sub(1, Ordering::SeqCst);
            let _ = write_out(&mut stream, finish(text(503, "Quá nhiều kết nối")));
            continue;
        }
        let (state, live) = (Arc::clone(&state), Arc::clone(&live));
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
            let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
            let resp = match crate::localserver::read_request(&mut stream) {
                Ok(req) => handle(&state, &req),
                Err(e) => {
                    let m = e.to_string();
                    let code = if m.contains("body_too_large") {
                        413
                    } else if m.contains("headers_too_large") {
                        431
                    } else {
                        400
                    };
                    // Lỗi đọc thường là kẻ lạ gửi rác hoặc hết hạn — ghi để truy, không ồn.
                    crate::logging::info(
                        "ui_bad_request",
                        serde_json::json!({ "why": m, "status": code }),
                    );
                    finish(text(code, "Yêu cầu không hợp lệ"))
                }
            };
            if let Err(e) = write_out(&mut stream, resp) {
                crate::logging::info(
                    "ui_write_failed",
                    serde_json::json!({ "err": e.to_string() }),
                );
            }
            live.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn write_out(stream: &mut std::net::TcpStream, r: Resp) -> anyhow::Result<()> {
    let status = match r.status {
        200 => "200 OK",
        303 => "303 See Other",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        405 => "405 Method Not Allowed",
        409 => "409 Conflict",
        413 => "413 Payload Too Large",
        415 => "415 Unsupported Media Type",
        431 => "431 Request Header Fields Too Large",
        503 => "503 Service Unavailable",
        _ => "500 Internal Server Error",
    };
    let hs: Vec<(&str, String)> = r
        .headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    crate::localserver::write_resp(stream, status, &r.ctype, &hs, &r.body)
}

/// Thread làm mới danh sách phiên: gọi `produce` mỗi `every`, ghi vào bản đệm. `produce` panic cũng chỉ thành một lỗi được ghi,
/// không làm chết thread (không thì bản đệm đứng im mà không ai biết).
pub fn spawn_refresher<F>(state: std::sync::Arc<UiState>, every: std::time::Duration, produce: F)
where
    F: Fn() -> Result<serde_json::Value, String> + Send + 'static,
{
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&produce))
            .unwrap_or_else(|_| Err("việc đọc danh sách phiên bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn(
                "ui_sessions_refresh_failed",
                serde_json::json!({ "err": e }),
            );
        }
        state.put_sessions(r, now_ms());
        std::thread::sleep(every);
    });
}

/// Thread làm mới thống kê token (K5): như `spawn_refresher` nhưng ghi vào ô `usage`.
pub fn spawn_usage_refresher<F>(
    state: std::sync::Arc<UiState>,
    every: std::time::Duration,
    produce: F,
) where
    F: FnMut() -> Result<serde_json::Value, String> + Send + 'static,
{
    let mut produce = produce;
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut produce))
            .unwrap_or_else(|_| Err("việc đọc thống kê token bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn("ui_usage_refresh_failed", serde_json::json!({ "err": e }));
        }
        state.put_usage(r, now_ms());
        std::thread::sleep(every);
    });
}

/// Bật `huba accounts --no-open` làm tiến trình CON (K6.5) và trả URL có vé nó in ra. Mỗi lúc MỘT trang: bấm lại ⟹ dừng trang
/// cũ (vé cũ đã dùng hoặc bỏ). Khai `HUBA_CHA_PID` ⟹ `huba ui` tắt thì trang tự thoát (`accounts_page::cha_con_song`), không
/// mồ côi giữ cổng. Không thấy URL sau 15 giây ⟹ dừng con + lỗi (không để tiến trình treo mà màn tưởng đã mở).
pub fn bat_trang_tai_khoan(
    cfg: &crate::config::Config,
    con: &std::sync::Mutex<Option<std::process::Child>>,
) -> Result<String, String> {
    use std::io::BufRead;
    let mut g = con.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut cu) = g.take() {
        let _ = cu.kill();
        let _ = cu.wait();
    }
    let exe =
        std::env::current_exe().map_err(|e| format!("không biết đường chạy của huba: {e}"))?;
    let mut child = std::process::Command::new(exe)
        .args(["accounts", "--no-open"])
        .env("HUB_CONFIG", &cfg.config_file)
        .env("HUBA_CHA_PID", std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("không bật được `huba accounts`: {e}"))?;
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        return Err("không đọc được đầu ra của `huba accounts`".into());
    };
    let (tx, rx) = std::sync::mpsc::channel();
    // Rút HẾT đầu ra tới khi con thoát: thôi đọc sau dòng URL thì ống đầy/đóng ⟹ `println!` của con gặp EPIPE và nó chết.
    std::thread::spawn(move || {
        let mut da_gui = false;
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if da_gui {
                continue;
            }
            if let Some(i) = line.find("http://127.0.0.1:") {
                let url: String = line[i..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let _ = tx.send(url);
                da_gui = true;
            }
        }
    });
    match rx.recv_timeout(std::time::Duration::from_secs(15)) {
        Ok(url) if url.contains("?t=") => {
            crate::logging::info(
                "ui_accounts_page_opened",
                serde_json::json!({"pid": child.id()}),
            );
            *g = Some(child);
            Ok(url)
        }
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            Err("`huba accounts` không in URL sau 15 giây — đã dừng nó".into())
        }
    }
}

/// Cấu hình HIỆN TẠI trên đĩa. 🔴 Đo 30/11: `huba ui` từng chụp cấu hình MỘT lần lúc khởi động ⟹ khoá/thêm tài khoản bằng
/// `huba accounts` hay Telegram không hiện trên màn tới khi chạy lại `huba ui` (hubd thì nạp lại theo mtime). Mỗi lượt làm
/// mới đọc lại; tệp hỏng giữa chừng ⟹ lỗi (bản đệm GIỮ số cũ và nói lỗi), không lẳng lặng dùng bản chụp.
fn cfg_hien_tai(base: &crate::config::Config) -> Result<crate::config::Config, String> {
    crate::config::load(Some(&base.config_file)).map_err(|e| {
        format!(
            "không đọc lại được cấu hình {}: {e}",
            base.config_file.display()
        )
    })
}

/// Dữ liệu màn «Tài khoản & model» (K6) trên cấu hình đọc lại từ đĩa.
pub fn produce_accounts(base: &crate::config::Config) -> Result<serde_json::Value, String> {
    let cfg = cfg_hien_tai(base)?;
    Ok(crate::ui_accounts::accounts_json(&cfg))
}

/// Thống kê token THẬT từ nhật ký Claude (`usage::BoNho` — chỉ đọc lại tệp đổi).
fn produce_usage(
    base: &crate::config::Config,
    bo_nho: &mut crate::usage::BoNho,
) -> Result<serde_json::Value, String> {
    let cfg = &cfg_hien_tai(base)?;
    let root = cfg.claude_transcript_root().join("projects");
    let mut scan = bo_nho
        .quet(&root)
        .map_err(|e| format!("không đọc được thư mục nhật ký {}: {e}", root.display()))?;
    // opencode: mỗi tài khoản một kho riêng ⟹ quy thuộc được. Kho chưa có = acc chưa từng chạy, không phải lỗi.
    let mut oc = Vec::new();
    for acc in cfg.claude_accounts.iter().filter(|a| a.is_opencode()) {
        let db = crate::opencode::db_path(acc);
        if db.is_file() {
            oc.push(crate::usage::quet_opencode(&db, &acc.name, &mut scan));
        }
    }
    let accs: Vec<(String, std::path::PathBuf)> = cfg
        .claude_accounts
        .iter()
        .filter(|a| !a.is_opencode())
        .map(|a| (a.name.clone(), crate::sessions::account_config_dir(a)))
        .collect();
    let qt = crate::usage::quy_thuoc_claude(&mut scan, &accs);
    let goc =
        std::fs::canonicalize(&cfg.workspace_root).unwrap_or_else(|_| cfg.workspace_root.clone());
    Ok(crate::usage::tong_hop(
        &scan,
        &goc,
        &cfg.project_roots,
        &oc,
        Some(&qt),
    ))
}

/// Danh sách phiên THẬT: cùng nguồn với `huba sessions --json` (snapshot + đánh dấu phiên do huba mở).
fn produce_sessions(base: &crate::config::Config) -> Result<serde_json::Value, String> {
    let cfg = &cfg_hien_tai(base)?;
    let mut snap = crate::sessions::snapshot(cfg);
    let db =
        crate::db::Db::open(&cfg.db).map_err(|e| format!("không mở được cơ sở dữ liệu: {e}"))?;
    crate::pipeline::mark_started_by_hub(&db, &mut snap);
    serde_json::to_value(&snap).map_err(|e| format!("không mã hoá được snapshot: {e}"))
}

/// Nội dung MỘT phiên từ nhật ký của CLI. Hiện chỉ Claude có nguồn (`sessions::stream`); phiên khác trả ghi chú thật thà thay vì
/// một khung chat rỗng (rỗng = nói dối rằng phiên chưa nói gì).
fn produce_stream(
    cfg: &crate::config::Config,
    row: &serde_json::Value,
    limit: usize,
) -> Result<serde_json::Value, String> {
    let id = row.get("session_id").and_then(|v| v.as_str()).unwrap_or("");
    let cwd = row.get("cwd").and_then(|v| v.as_str()).unwrap_or("");
    let kind = row.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    if kind != "interactive" {
        return Ok(serde_json::json!({
            "session_id": id,
            "events": [],
            "older_hidden": 0,
            "note": format!("Giao diện chưa đọc được nội dung phiên loại «{kind}» (hiện chỉ Claude). Xem bằng Telegram /shot hoặc terminal.")
        }));
    }
    let st = crate::sessions::stream(cfg, id, cwd, limit);
    serde_json::to_value(&st).map_err(|e| format!("không mã hoá được nội dung phiên: {e}"))
}

/// Gửi MỘT tin vào phiên THẬT (K4). Hàng phiên trong bản đệm là chính `LiveSession` đã mã hoá — đọc ngược lại, không dựng
/// lại ảnh chụp (4,7 s). Không đọc ngược được ⟹ từ chối, không đoán.
fn produce_send(
    cfg: &crate::config::Config,
    row: &serde_json::Value,
    text: &str,
) -> crate::ui_send::SendResult {
    match serde_json::from_value::<crate::sessions::LiveSession>(row.clone()) {
        Ok(s) => crate::ui_send::send(cfg, &s, text),
        Err(e) => {
            crate::logging::warn(
                "ui_send_row_unreadable",
                serde_json::json!({ "err": e.to_string() }),
            );
            crate::ui_send::SendResult {
                outcome: crate::ui_send::Outcome::Refused,
                message: format!("Không đọc được hàng phiên trong bản đệm ({e}) nên không gõ."),
            }
        }
    }
}

/// `huba ui`: mở cổng 127.0.0.1, in URL (có vé), tuỳ chọn mở cửa sổ, rồi phục vụ mãi.
pub fn serve(cfg: crate::config::Config, ui_dir: PathBuf, open: bool) -> anyhow::Result<()> {
    if !ui_dir.join("index.html").is_file() {
        anyhow::bail!(
            "thư mục giao diện «{}» không có index.html — đặt HUBA_UI_DIR hoặc --dir",
            ui_dir.display()
        );
    }
    let (listener, port) = crate::localserver::bind_loopback()?;
    let state = UiState::try_new(port, ui_dir).map_err(|e| anyhow::anyhow!(e))?;
    let url = format!("http://127.0.0.1:{port}/?t={}", state.ticket());
    crate::logging::info("ui_started", serde_json::json!({ "port": port }));
    println!("\n  Giao diện huba:\n\n    {url}\n");
    println!("  (chỉ máy này vào được; vé trên URL dùng MỘT lần — Ctrl-C để đóng)\n");
    if open {
        crate::localserver::open_window(&url, "ui");
    }
    let cfg_stream = cfg.clone();
    state.set_stream_provider(Box::new(move |row, limit| {
        produce_stream(&cfg_stream, row, limit)
    }));
    let cfg_send = cfg.clone();
    state.set_send_provider(Box::new(move |row, text| {
        produce_send(&cfg_send, row, text)
    }));
    let state = std::sync::Arc::new(state);
    let cfg_dem = cfg.clone();
    spawn_refresher(
        std::sync::Arc::clone(&state),
        std::time::Duration::from_secs(10),
        move || produce_sessions(&cfg_dem),
    );
    let cfg_khoa = cfg.clone();
    state.set_lock_provider(Box::new(move |ten, khoa| {
        let hien_tai = cfg_hien_tai(&cfg_khoa)?;
        let msg =
            crate::accounts::set_locked(&hien_tai, ten, khoa, "ui").map_err(|e| e.to_string())?;
        // Đọc lại SAU khi ghi: màn thấy đúng trạng thái tệp, không phải điều mình vừa định ghi.
        Ok((msg, produce_accounts(&cfg_khoa).ok()))
    }));
    let cfg_trang = cfg.clone();
    let con_trang = std::sync::Mutex::new(None);
    state.set_open_page_provider(Box::new(move || {
        let hien_tai = cfg_hien_tai(&cfg_trang)?;
        bat_trang_tai_khoan(&hien_tai, &con_trang)
    }));
    let cfg_model = cfg.clone();
    state.set_model_provider(Box::new(move |ten, model, effort| {
        let hien_tai = cfg_hien_tai(&cfg_model)?;
        let msg = crate::accounts::doi_model_effort(
            &hien_tai,
            ten,
            model.as_deref(),
            effort.as_deref(),
            "ui",
        )?;
        Ok((msg, produce_accounts(&cfg_model).ok()))
    }));
    let cfg_acc = cfg.clone();
    let st_acc = std::sync::Arc::clone(&state);
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(|| produce_accounts(&cfg_acc))
            .unwrap_or_else(|_| Err("việc đọc danh sách tài khoản bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn(
                "ui_accounts_refresh_failed",
                serde_json::json!({ "err": e }),
            );
        }
        st_acc.put_accounts(r, now_ms());
        std::thread::sleep(std::time::Duration::from_secs(15));
    });
    // K7.1 màn «Hoạt động»: đuôi nhật ký + tin đến + lượt hỏng, đọc lại mỗi 15 giây. Từng nguồn tự khai đọc được hay không
    // (`ui_activity`), nên chỉ «không đọc lại được cấu hình» và panic mới là lỗi của cả lượt.
    let cfg_hd = cfg.clone();
    let st_hd = std::sync::Arc::clone(&state);
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(|| {
            cfg_hien_tai(&cfg_hd).map(|c| crate::ui_activity::activity_json(&c))
        })
        .unwrap_or_else(|_| Err("việc đọc dữ liệu hoạt động bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn(
                "ui_activity_refresh_failed",
                serde_json::json!({ "err": e }),
            );
        }
        st_hd.put_activity(r, now_ms());
        std::thread::sleep(std::time::Duration::from_secs(15));
    });
    // K7.4 màn «Dự án»: quét lại thư mục mỗi 30 giây (dự án mới là một `mkdir` + `git init` ngoài tầm mắt huba).
    let cfg_da = cfg.clone();
    let st_da = std::sync::Arc::clone(&state);
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(|| {
            cfg_hien_tai(&cfg_da).map(|c| crate::ui_projects::projects_json(&c))
        })
        .unwrap_or_else(|_| Err("việc đọc danh sách dự án bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn(
                "ui_projects_refresh_failed",
                serde_json::json!({ "err": e }),
            );
        }
        st_da.put_projects(r, now_ms());
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
    // K7.11 màn «Cài đặt»: đọc lại tệp cấu hình mỗi 15 giây (ai đó `/set` từ Telegram thì màn thấy, kèm revision mới).
    let cfg_cd = cfg.clone();
    let st_cd = std::sync::Arc::clone(&state);
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(|| {
            cfg_hien_tai(&cfg_cd).and_then(|c| crate::ui_settings::settings_json(&c))
        })
        .unwrap_or_else(|_| Err("việc đọc cấu hình bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn(
                "ui_settings_refresh_failed",
                serde_json::json!({ "err": e }),
            );
        }
        st_cd.put_settings(r, now_ms());
        std::thread::sleep(std::time::Duration::from_secs(15));
    });
    // K7.12: sửa một trường — đọc lại cấu hình LÚC BẤM, ghi qua `set_config_field` (via = "ui"), rồi đọc LẠI tệp cho màn.
    let cfg_sua = cfg.clone();
    // Hai cú bấm cùng lúc (hai tab) không được cùng qua bước so revision rồi ghi chồng lên nhau: so + ghi đi trong MỘT khoá.
    let khoa_sua = std::sync::Mutex::new(());
    state.set_settings_provider(Box::new(move |key, value, revision| {
        let _giu = khoa_sua.lock().unwrap_or_else(|e| e.into_inner());
        let hien_tai = cfg_hien_tai(&cfg_sua).map_err(crate::ui_settings::Loi::TuChoi)?;
        let msg = crate::ui_settings::sua(&hien_tai, key, value, revision)?;
        let moi = cfg_hien_tai(&cfg_sua)
            .and_then(|c| crate::ui_settings::settings_json(&c))
            .ok();
        Ok((msg, moi))
    }));
    // K7.8: cấu hình đọc lại LÚC BẤM (token/chat vừa đổi trong huba.config.json thì kiểm đúng cái mới).
    let cfg_tg = cfg.clone();
    state.set_telegram_check_provider(Box::new(move || match cfg_hien_tai(&cfg_tg) {
        Ok(c) => crate::telegram::health(&c),
        Err(e) => crate::adapters::Health {
            ok: false,
            detail: format!("chưa kiểm được — không đọc lại được cấu hình: {e}"),
        },
    }));
    // K7.7 màn «Kết nối»: hubd sống/chết, Telegram, MCP — đọc lại mỗi 15 giây, KHÔNG gọi mạng (từng khối tự khai «chưa đo»).
    let cfg_kn = cfg.clone();
    let st_kn = std::sync::Arc::clone(&state);
    std::thread::spawn(move || loop {
        let r = std::panic::catch_unwind(|| {
            cfg_hien_tai(&cfg_kn).map(|c| crate::ui_connections::connections_json(&c))
        })
        .unwrap_or_else(|_| Err("việc đọc trạng thái kết nối bị panic".to_string()));
        if let Err(e) = &r {
            crate::logging::warn(
                "ui_connections_refresh_failed",
                serde_json::json!({ "err": e }),
            );
        }
        st_kn.put_connections(r, now_ms());
        std::thread::sleep(std::time::Duration::from_secs(15));
    });
    let cfg_usage = cfg.clone();
    let mut bo_nho = crate::usage::BoNho::default();
    spawn_usage_refresher(
        std::sync::Arc::clone(&state),
        std::time::Duration::from_secs(60),
        move || produce_usage(&cfg_usage, &mut bo_nho),
    );
    serve_loop(listener, state);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_compare_agrees_with_equality() {
        assert!(ct_eq("abc", "abc"));
        assert!(!ct_eq("abc", "abd"));
        assert!(!ct_eq("abc", "ab"));
        assert!(!ct_eq("", "a"));
        assert!(ct_eq("", ""));
    }
}
