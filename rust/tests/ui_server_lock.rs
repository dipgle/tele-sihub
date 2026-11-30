//! K6.3 — `POST /api/accounts/<tên>/lock` của `huba ui`: khoá / mở khoá MỘT tài khoản từ giao diện.
//!
//! Cửa ghi thật là `accounts::set_locked` (cửa DUY NHẤT, dùng chung Telegram + `huba accounts`; ở đây `via = "ui"`). Bài này
//! khoá phần MÁY CHỦ bằng nhà cung cấp giả: hàng rào (Origin · cookie · JSON · tên hợp lệ · `locked` là bool) chặn TRƯỚC khi
//! gọi cửa ghi; lời từ chối của cửa ghi được nói lại nguyên văn; thành công thì bản đệm tài khoản được thay NGAY (màn không
//! phải đợi 15 giây mới thấy ổ khoá). Ghi thật vào tệp cấu hình: `tests/ui_accounts.rs` + e2e trên BẢN SAO cấu hình.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use huba::localserver::Req;
use huba::uiserver::{handle, UiState, COOKIE};
use serde_json::{json, Value};

const PORT: u16 = 45875;
const ORIGIN: &str = "http://127.0.0.1:45875";

fn state() -> (UiState, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let ui = d.path().join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(ui.join("index.html"), "x").unwrap();
    let s = UiState::new(PORT, ui);
    s.put_accounts(Ok(json!({"accounts":[{"name":"acc3","locked":false}]})), 1);
    (s, d)
}

fn post(s: &UiState, target: &str, body: &str, origin: Option<&str>, ctype: &str) -> (u16, Value) {
    let mut h = BTreeMap::new();
    h.insert("host".to_string(), format!("127.0.0.1:{PORT}"));
    if let Some(o) = origin {
        h.insert("origin".to_string(), o.to_string());
    }
    h.insert("content-type".to_string(), ctype.to_string());
    h.insert("cookie".to_string(), format!("{COOKIE}={}", s.session()));
    let r = handle(
        s,
        &Req {
            method: "POST".into(),
            target: target.into(),
            headers: h,
            body: body.as_bytes().to_vec(),
        },
    );
    let txt = String::from_utf8_lossy(&r.body).to_string();
    (r.status, serde_json::from_str(&txt).unwrap_or(Value::Null))
}

type Goi = Arc<Mutex<Vec<(String, bool)>>>;

fn gan(s: &UiState, ket_qua: Result<String, String>) -> Goi {
    let log: Goi = Arc::new(Mutex::new(Vec::new()));
    let l2 = Arc::clone(&log);
    s.set_lock_provider(Box::new(move |ten, khoa| {
        l2.lock().unwrap().push((ten.to_string(), khoa));
        ket_qua
            .clone()
            .map(|m| (m, Some(json!({"accounts":[{"name": ten, "locked": khoa}]}))))
    }));
    log
}

const JSON: &str = "application/json";

#[test]
fn khoa_dung_cua_goi_mot_lan_va_thay_ban_dem_ngay() {
    let (s, _d) = state();
    let log = gan(&s, Ok("🔒 acc3 đã KHOÁ".into()));
    let (st, v) = post(
        &s,
        "/api/accounts/acc3/lock",
        r#"{"locked":true}"#,
        Some(ORIGIN),
        JSON,
    );
    assert!(st == 200, "{st} {v}");
    assert_eq!(v["data"]["message"], "🔒 acc3 đã KHOÁ");
    assert_eq!(*log.lock().unwrap(), vec![("acc3".to_string(), true)]);
    // Bản đệm thay NGAY: GET /api/accounts nói khoá rồi.
    let mut h = BTreeMap::new();
    h.insert("host".to_string(), format!("127.0.0.1:{PORT}"));
    h.insert("cookie".to_string(), format!("{COOKIE}={}", s.session()));
    let r = handle(
        &s,
        &Req {
            method: "GET".into(),
            target: "/api/accounts".into(),
            headers: h,
            body: vec![],
        },
    );
    let g: Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(g["data"]["accounts"][0]["locked"], true);
}

#[test]
fn hang_rao_chan_truoc_khi_goi_cua_ghi() {
    let (s, _d) = state();
    let log = gan(&s, Ok("x".into()));
    let ca: [(&str, &str, Option<&str>, &str, u16); 6] = [
        (
            "/api/accounts/acc3/lock",
            r#"{"locked":true}"#,
            Some("http://evil.test"),
            JSON,
            403,
        ),
        (
            "/api/accounts/acc3/lock",
            r#"{"locked":true}"#,
            None,
            JSON,
            403,
        ),
        (
            "/api/accounts/acc3/lock",
            "locked=1",
            Some(ORIGIN),
            "application/x-www-form-urlencoded",
            415,
        ),
        (
            "/api/accounts/acc3/lock",
            r#"{"locked":"yes"}"#,
            Some(ORIGIN),
            JSON,
            400,
        ),
        ("/api/accounts/acc3/lock", r#"{}"#, Some(ORIGIN), JSON, 400),
        (
            "/api/accounts/..%2Fx/lock",
            r#"{"locked":true}"#,
            Some(ORIGIN),
            JSON,
            400,
        ),
    ];
    for (t, b, o, c, want) in ca {
        let (st, _) = post(&s, t, b, o, c);
        assert!(st == want, "{t} {b} {o:?} {c} ⟹ {st}, muốn {want}");
    }
    assert!(
        log.lock().unwrap().is_empty(),
        "hàng rào phải chặn TRƯỚC cửa ghi: {:?}",
        log.lock().unwrap()
    );
}

#[test]
fn cua_ghi_tu_choi_thi_noi_nguyen_van_va_giu_ban_dem() {
    let (s, _d) = state();
    gan(
        &s,
        Err("không có tài khoản 'accX'. Máy này khai: acc3".into()),
    );
    let (st, v) = post(
        &s,
        "/api/accounts/accX/lock",
        r#"{"locked":true}"#,
        Some(ORIGIN),
        JSON,
    );
    assert!(st == 409, "{st}");
    assert!(
        v["error"]
            .as_str()
            .unwrap_or("")
            .contains("không có tài khoản 'accX'"),
        "{v}"
    );
}

#[test]
fn chua_gan_cua_ghi_thi_503_khong_gia_vo_thanh_cong() {
    let (s, _d) = state();
    let (st, _) = post(
        &s,
        "/api/accounts/acc3/lock",
        r#"{"locked":true}"#,
        Some(ORIGIN),
        JSON,
    );
    assert!(st == 503, "{st}");
}

// ── K6.4 `POST /api/accounts/<tên>/model` {model: chuỗi|null, effort: chuỗi|null} ──

type GoiModel = Arc<Mutex<Vec<(String, Option<String>, Option<String>)>>>;

fn gan_model(s: &UiState, ket_qua: Result<String, String>) -> GoiModel {
    let log: GoiModel = Arc::new(Mutex::new(Vec::new()));
    let l2 = Arc::clone(&log);
    s.set_model_provider(Box::new(move |ten, model, effort| {
        l2.lock()
            .unwrap()
            .push((ten.to_string(), model.clone(), effort.clone()));
        ket_qua.clone().map(|m| {
            (
                m,
                Some(json!({"accounts":[{"name": ten, "model": model, "effort": effort}]})),
            )
        })
    }));
    log
}

#[test]
fn doi_model_goi_cua_ghi_mot_lan_null_la_mac_dinh() {
    let (s, _d) = state();
    let log = gan_model(&s, Ok("acc3: model m · effort high".into()));
    let (st, v) = post(
        &s,
        "/api/accounts/acc3/model",
        r#"{"model":"m","effort":"high"}"#,
        Some(ORIGIN),
        JSON,
    );
    assert_eq!(st, 200, "{v}");
    let (st, _) = post(
        &s,
        "/api/accounts/acc3/model",
        r#"{"model":null}"#,
        Some(ORIGIN),
        JSON,
    );
    assert_eq!(st, 200);
    assert_eq!(
        *log.lock().unwrap(),
        vec![
            (
                "acc3".to_string(),
                Some("m".to_string()),
                Some("high".to_string())
            ),
            ("acc3".to_string(), None, None)
        ]
    );
}

#[test]
fn doi_model_hang_rao_va_tu_choi() {
    let (s, _d) = state();
    let log = gan_model(
        &s,
        Err("mức 'x' không có — chọn một trong: low · medium · high · xhigh · max".into()),
    );
    for (b, o, want) in [
        (r#"{"model":"m"}"#, Some("http://evil.test"), 403),
        (r#"{"model":5}"#, Some(ORIGIN), 400),
        (r#"{"effort":true}"#, Some(ORIGIN), 400),
        ("khong-phai-json", Some(ORIGIN), 400),
    ] {
        let (st, _) = post(&s, "/api/accounts/acc3/model", b, o, JSON);
        assert_eq!(st, want, "{b} {o:?}");
    }
    assert!(
        log.lock().unwrap().is_empty(),
        "hàng rào phải chặn trước cửa ghi"
    );
    let (st, v) = post(
        &s,
        "/api/accounts/acc3/model",
        r#"{"effort":"x"}"#,
        Some(ORIGIN),
        JSON,
    );
    assert_eq!(st, 409);
    assert!(v["error"].as_str().unwrap_or("").contains("xhigh"), "{v}");
}

// ── K6.5 `POST /api/accounts-page/open` — bật trang `huba accounts` (thêm tài khoản · đăng nhập), trả URL có vé ──

#[test]
fn mo_trang_tai_khoan_tra_url_va_noi_loi() {
    let (s, _d) = state();
    s.set_open_page_provider(Box::new(|| Ok("http://127.0.0.1:5555/?t=abc".to_string())));
    let (st, v) = post(&s, "/api/accounts-page/open", "{}", Some(ORIGIN), JSON);
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["data"]["url"], "http://127.0.0.1:5555/?t=abc");
    let (st, _) = post(
        &s,
        "/api/accounts-page/open",
        "{}",
        Some("http://evil.test"),
        JSON,
    );
    assert_eq!(
        st, 403,
        "Origin lạ phải bị chặn — nút này BẬT một tiến trình"
    );
    s.set_open_page_provider(Box::new(|| Err("không thấy URL sau 15 giây".to_string())));
    let (st, v) = post(&s, "/api/accounts-page/open", "{}", Some(ORIGIN), JSON);
    assert_eq!(st, 502);
    assert!(v["error"].as_str().unwrap_or("").contains("15 giây"), "{v}");
}

#[test]
fn cha_mat_thi_trang_tai_khoan_tu_thoat() {
    use huba::accounts_page::cha_con_song;
    assert!(
        cha_con_song(None, 1),
        "không khai cha ⟹ không canh (chạy tay từ terminal)"
    );
    assert!(cha_con_song(Some(4242), 4242));
    assert!(
        !cha_con_song(Some(4242), 1),
        "cha mất ⟹ bị nhận nuôi ⟹ phải thoát"
    );
}
