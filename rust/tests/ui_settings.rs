//! K7.11–K7.12 — `GET /api/settings` (từng trường lá của cấu hình đang chạy) và cửa sửa MỘT trường có so revision.
//!
//! Hai chỗ dễ nói dối: «đã lưu» khi tệp không đổi, và ghi đè lên một thay đổi mình chưa nhìn thấy. Nên mọi ca ghi đều so
//! BYTE của tệp trước/sau, không tin câu trả lời.

use huba::config::Config;
use huba::ui_settings::{
    ap_dung, revision, settings_json, settings_tu_bytes, sua, truong, Loi, KHONG_GHI_DUOC,
};
use serde_json::{json, Value};

mod common;

/// Cấu hình thật trên đĩa (qua `config::save` — đúng hình dạng hubd ghi) trong thư mục tạm.
fn cfg_tren_dia() -> (Config, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let mut c = common::cfg_for_tests();
    c.hub_home = d.path().to_path_buf();
    c.config_file = d.path().join("huba.config.json");
    c.db = d.path().join("data").join("huba.sqlite");
    c.log_file = d.path().join("logs").join("huba.log");
    c.workspace_root = d.path().to_path_buf();
    huba::config::save(&c).expect("ghi cấu hình thử");
    (c, d)
}

fn mac_dinh() -> Value {
    serde_json::to_value(Config::default()).unwrap()
}

/// Đi bộ ĐỘC LẬP qua JSON của tệp: mọi lá (object rỗng tính là một lá), bỏ `claude_accounts`.
fn la_doc_lap(v: &Value, tien_to: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, con) in m {
                if tien_to.is_empty() && k == "claude_accounts" {
                    continue;
                }
                let key = if tien_to.is_empty() {
                    k.clone()
                } else {
                    format!("{tien_to}.{k}")
                };
                la_doc_lap(con, &key, out);
            }
        }
        _ => out.push((tien_to.to_string(), v.clone())),
    }
}

fn hang<'a>(v: &'a Value, key: &str) -> &'a Value {
    v["truong"]
        .as_array()
        .and_then(|a| a.iter().find(|d| d["key"] == key))
        .unwrap_or_else(|| panic!("không có trường {key}: {v}"))
}

// ── K7.11 đọc ──────────────────────────────────────────────────────────────

#[test]
fn moi_truong_la_cua_tep_co_mat_voi_dung_gia_tri() {
    let (c, _d) = cfg_tren_dia();
    let v = settings_json(&c).expect("đọc");
    let tep: Value = serde_json::from_slice(&std::fs::read(&c.config_file).unwrap()).unwrap();
    let mut la = Vec::new();
    la_doc_lap(&tep, "", &mut la);
    assert!(
        la.len() >= 20,
        "tệp thử phải có đủ trường để phép so có nghĩa: {}",
        la.len()
    );
    for (k, gia_tri) in &la {
        let h = hang(&v, k);
        assert_eq!(&h["value"], gia_tri, "trường {k}");
        assert_eq!(h["trong_tep"], true);
    }
    let trong_tep = v["truong"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["trong_tep"] == true)
        .count();
    assert_eq!(
        trong_tep,
        la.len(),
        "không thừa không thiếu trường nào của tệp"
    );
    assert!(
        !v["truong"].as_array().unwrap().iter().any(|d| d["key"]
            .as_str()
            .unwrap_or("")
            .starts_with("claude_accounts")),
        "claude_accounts thuộc màn Tài khoản & model"
    );
}

#[test]
fn truong_khac_mac_dinh_duoc_danh_dau_kem_mac_dinh() {
    let md = mac_dinh();
    let mut tep = md.clone();
    let cu = md["auto_handover"]["at_percent"]
        .as_i64()
        .expect("mặc định là số");
    tep["auto_handover"]["at_percent"] = json!(cu + 7);
    let v = settings_tu_bytes(tep.to_string().as_bytes(), &md).unwrap();
    let h = hang(&v, "auto_handover.at_percent");
    assert_eq!(h["khac_mac_dinh"], true, "{h}");
    assert_eq!(h["mac_dinh"], json!(cu));
    assert_eq!(h["value"], json!(cu + 7));
    assert_eq!(h["muc"], "auto_handover");
    assert_eq!(hang(&v, "auto_handover.enabled")["khac_mac_dinh"], false);
    assert_eq!(
        hang(&v, "poll_interval_sec")["muc"],
        "",
        "trường lẻ không thuộc mục nào"
    );
}

#[test]
fn truong_ma_co_ma_tep_chua_co_van_hien_va_khong_sua_duoc() {
    let md = mac_dinh();
    let mut tep = md.clone();
    tep.as_object_mut().unwrap().remove("pin_following");
    tep["auto_handover"]
        .as_object_mut()
        .unwrap()
        .remove("idle_sec");
    let ds = truong(&tep, &md);
    for k in ["pin_following", "auto_handover.idle_sec"] {
        let h = ds
            .iter()
            .find(|d| d["key"] == k)
            .unwrap_or_else(|| panic!("thiếu {k}"));
        assert_eq!(h["trong_tep"], false, "{h}");
        assert_eq!(
            h["sua_duoc"], false,
            "set_config_field từ chối trường không có trong tệp"
        );
        assert!(h["ly_do_khong_sua"]
            .as_str()
            .unwrap_or("")
            .contains("chưa có trong tệp"));
    }
    assert_eq!(
        ds.iter()
            .filter(|d| d["key"] == "auto_handover.enabled")
            .count(),
        1,
        "không lặp trường đã có trong tệp"
    );
}

#[test]
fn revision_la_sha256_cua_byte_tep_va_doi_khi_tep_doi() {
    // Giá trị độc lập: `printf 'abc' | sha256sum`.
    assert_eq!(
        revision(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let (c, _d) = cfg_tren_dia();
    let a = settings_json(&c).unwrap()["revision"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(a, revision(&std::fs::read(&c.config_file).unwrap()));
    let mut b = std::fs::read(&c.config_file).unwrap();
    b.push(b'\n');
    std::fs::write(&c.config_file, &b).unwrap();
    assert_ne!(
        settings_json(&c).unwrap()["revision"],
        json!(a),
        "thêm một byte ⟹ revision khác"
    );
}

#[test]
fn chi_ten_bien_env_khong_bao_gio_gia_tri() {
    const BI_MAT: &str = "8123456789:AAH-BI-MAT-CAI-DAT-KHONG-LO_k711";
    let (mut c, _d) = cfg_tren_dia();
    c.confirm.bot_token_env = "HUBA_TEST_K711_TOKEN".into();
    huba::config::save(&c).unwrap();
    std::env::set_var("HUBA_TEST_K711_TOKEN", BI_MAT);
    let v = settings_json(&c).unwrap();
    assert_eq!(
        hang(&v, "confirm.bot_token_env")["value"],
        "HUBA_TEST_K711_TOKEN",
        "TÊN biến có mặt"
    );
    assert!(
        !v.to_string().contains("AAH-BI-MAT"),
        "giá trị biến env lọt ra: {v}"
    );
}

#[test]
fn tep_hong_la_loi_noi_duoc_khong_phai_danh_sach_rong() {
    let (c, _d) = cfg_tren_dia();
    std::fs::write(&c.config_file, "{ hỏng").unwrap();
    let e = settings_json(&c).expect_err("JSON hỏng phải là lỗi");
    assert!(e.contains("JSON"), "{e}");
    std::fs::remove_file(&c.config_file).unwrap();
    assert!(settings_json(&c)
        .expect_err("mất tệp phải là lỗi")
        .contains("không đọc được"));
}

#[test]
fn bang_ap_dung_co_can_cu_va_truong_la_khong_doan() {
    assert_eq!(ap_dung("auto_handover.at_percent").0, "ngay");
    assert_eq!(ap_dung("new_in_terminal").0, "phien_moi");
    assert_eq!(ap_dung("confirm.bot_token_env").0, "khoi_dong_lai");
    assert_eq!(
        ap_dung("confirm.timeout_sec").0,
        "ngay",
        "khớp khoá đủ trước, không bị mục confirm nuốt"
    );
    assert_eq!(ap_dung("truong_khong_ai_biet"), ("chua_do", ""));
    assert_eq!(
        ap_dung("dbx").0,
        "chua_do",
        "khoá lẻ khớp NGUYÊN, không theo tiền tố"
    );
    // Mọi dòng đã phân loại phải kèm chỗ đọc trong mã.
    let (c, _d) = cfg_tren_dia();
    for d in settings_json(&c).unwrap()["truong"].as_array().unwrap() {
        if d["ap_dung"] != "chua_do" {
            assert!(
                d["ap_dung_nguon"].as_str().unwrap_or("").contains(".rs:"),
                "{d}"
            );
        }
    }
}

#[test]
fn bang_ap_dung_tro_dung_dong_ma_dang_doc_truong_ay() {
    // Bảng mang `file:line` viết tay — nhãn TĨNH. Mã dịch chuyển vài dòng là căn cứ trỏ vào chỗ không liên quan mà không gì
    // đỏ. Ca này mở đúng tệp, đúng dòng: dòng ấy phải nhắc tên trường (khoá mục `x.` ⟹ nhắc `x.`).
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    assert!(
        huba::ui_settings::BANG_AP_DUNG.len() >= 20,
        "bảng phải có nội dung để ca này đo được gì"
    );
    for (key, _, nguon) in huba::ui_settings::BANG_AP_DUNG {
        let (tep, dong) = nguon
            .rsplit_once(':')
            .unwrap_or_else(|| panic!("{key}: căn cứ «{nguon}» không có dạng tệp:dòng"));
        let n: usize = dong
            .parse()
            .unwrap_or_else(|_| panic!("{key}: «{dong}» không phải số dòng"));
        let chu = std::fs::read_to_string(src.join(tep))
            .unwrap_or_else(|e| panic!("{key}: không đọc được src/{tep}: {e}"));
        let d = chu
            .lines()
            .nth(n - 1)
            .unwrap_or_else(|| panic!("{key}: src/{tep} không có dòng {n}"));
        let can = if key.ends_with('.') {
            key.to_string()
        } else {
            key.rsplit('.').next().unwrap_or(key).to_string()
        };
        assert!(
            d.contains(&can),
            "{key}: src/{tep}:{n} phải nhắc «{can}», nhưng dòng ấy là: {}",
            d.trim()
        );
    }
}

// ── K7.12 sửa một trường ───────────────────────────────────────────────────

fn rev(c: &Config) -> String {
    revision(&std::fs::read(&c.config_file).unwrap())
}

#[test]
fn sua_dung_revision_thi_tep_doi_dung_mot_truong() {
    let (c, _d) = cfg_tren_dia();
    let truoc: Value = serde_json::from_slice(&std::fs::read(&c.config_file).unwrap()).unwrap();
    let moi = truoc["auto_handover"]["at_percent"].as_i64().unwrap() - 5;
    let msg = sua(&c, "auto_handover.at_percent", &json!(moi), &rev(&c)).expect("ghi được");
    assert!(msg.contains("auto_handover.at_percent"), "{msg}");
    let sau: Value = serde_json::from_slice(&std::fs::read(&c.config_file).unwrap()).unwrap();
    assert_eq!(sau["auto_handover"]["at_percent"], json!(moi));
    let (mut a, mut b) = (truoc.clone(), sau.clone());
    a["auto_handover"]["at_percent"] = Value::Null;
    b["auto_handover"]["at_percent"] = Value::Null;
    assert_eq!(a, b, "ngoài trường vừa sửa, không gì khác đổi");
    // bool và danh sách đi cùng một cửa
    sua(
        &c,
        "pin_following",
        &json!(!truoc["pin_following"].as_bool().unwrap()),
        &rev(&c),
    )
    .expect("bool");
    sua(&c, "project_roots", &json!(["AI", "khac"]), &rev(&c)).expect("danh sách");
    let sau: Value = serde_json::from_slice(&std::fs::read(&c.config_file).unwrap()).unwrap();
    assert_eq!(
        sau["pin_following"],
        json!(!truoc["pin_following"].as_bool().unwrap())
    );
    assert_eq!(sau["project_roots"], json!(["AI", "khac"]));
}

#[test]
fn revision_cu_thi_tu_choi_va_tep_khong_doi_mot_byte() {
    let (c, _d) = cfg_tren_dia();
    let cu = rev(&c);
    let dang: Value = serde_json::from_slice(&std::fs::read(&c.config_file).unwrap()).unwrap();
    let nguoc = !dang["pin_following"].as_bool().unwrap();
    sua(&c, "pin_following", &json!(nguoc), &cu).expect("lần đầu ghi được");
    let byte = std::fs::read(&c.config_file).unwrap();
    assert_ne!(
        revision(&byte),
        cu,
        "lần ghi đầu phải làm tệp đổi — nếu không thì ca này không đo gì"
    );
    match sua(&c, "auto_run.enabled", &json!(false), &cu) {
        Err(Loi::LechRevision(hien)) => assert_eq!(
            hien,
            revision(&byte),
            "trả revision HIỆN TẠI để màn nạp lại"
        ),
        khac => panic!("revision cũ phải bị từ chối, được {khac:?}"),
    }
    assert_eq!(
        std::fs::read(&c.config_file).unwrap(),
        byte,
        "bị từ chối ⟹ tệp không đổi một byte"
    );
}

#[test]
fn sai_kieu_khoa_cam_khoa_la_deu_tu_choi_nguyen_van_va_khong_ghi() {
    let (c, _d) = cfg_tren_dia();
    let byte = std::fs::read(&c.config_file).unwrap();
    let r = rev(&c);
    let ca: Vec<(&str, Value, &str)> = vec![
        (
            "auto_handover.at_percent",
            json!("sáu mươi"),
            "không phải số",
        ),
        ("auto_handover.at_percent", json!(100000), "không hợp lệ"),
        ("pin_following", json!("có lẽ"), "true/false"),
        ("khong_co_truong_nay", json!(1), "không có trường"),
        ("claude_accounts", json!(["x"]), "Tài khoản & model"),
        ("claude_accounts.0.name", json!("x"), "Tài khoản & model"),
        ("project_roots", json!(["a,b"]), "dấu phẩy"),
        ("poll_interval_sec", json!({ "a": 1 }), "chưa sửa được"),
    ];
    for (key, value, mong) in ca {
        match sua(&c, key, &value, &r) {
            Err(Loi::TuChoi(loi)) => assert!(
                loi.contains(mong),
                "{key} = {value}: lời từ chối «{loi}» phải chứa «{mong}»"
            ),
            khac => panic!("{key} = {value} phải bị từ chối, được {khac:?}"),
        }
        assert_eq!(
            std::fs::read(&c.config_file).unwrap(),
            byte,
            "{key}: bị từ chối ⟹ tệp không đổi một byte"
        );
    }
    for key in KHONG_GHI_DUOC {
        match sua(&c, key, &json!("/tmp/x"), &r) {
            Err(Loi::TuChoi(loi)) => assert!(loi.contains("suy ra lúc chạy"), "{key}: {loi}"),
            khac => panic!("{key} phải bị từ chối (save_edited chép đè nó), được {khac:?}"),
        }
        assert_eq!(std::fs::read(&c.config_file).unwrap(), byte);
    }
}

#[test]
fn set_tu_telegram_cung_tu_choi_duong_dan_khong_ghi_duoc() {
    // Trước 30/11: `/set db /x` trả «⚙ đã đặt db = …» trong khi `save_edited` chép đè lại giá trị cũ — «đã đặt» mà tệp không đổi.
    let (c, _d) = cfg_tren_dia();
    let byte = std::fs::read(&c.config_file).unwrap();
    for key in KHONG_GHI_DUOC {
        let e = huba::pipeline::set_config_field(&c, key, "/tmp/k712-khong-ghi", "chat")
            .expect_err("phải từ chối");
        assert!(e.to_string().contains("suy ra lúc chạy"), "{key}: {e}");
    }
    assert_eq!(std::fs::read(&c.config_file).unwrap(), byte);
}

// ── cửa HTTP: `GET /api/settings` + `POST /api/settings {key, value, revision}` ──

mod http {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use huba::localserver::Req;
    use huba::ui_settings::Loi;
    use huba::uiserver::{handle, UiState, COOKIE};
    use serde_json::{json, Value};

    const PORT: u16 = 45879;
    const ORIGIN: &str = "http://127.0.0.1:45879";
    const JSON: &str = "application/json";

    fn state() -> (UiState, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        let ui = d.path().join("ui");
        std::fs::create_dir_all(&ui).unwrap();
        std::fs::write(ui.join("index.html"), "x").unwrap();
        (UiState::new(PORT, ui), d)
    }

    fn goi(
        s: &UiState,
        method: &str,
        body: &str,
        origin: Option<&str>,
        ctype: &str,
        co_cookie: bool,
    ) -> (u16, Value) {
        let mut h = BTreeMap::new();
        h.insert("host".to_string(), format!("127.0.0.1:{PORT}"));
        if let Some(o) = origin {
            h.insert("origin".to_string(), o.to_string());
        }
        h.insert("content-type".to_string(), ctype.to_string());
        if co_cookie {
            h.insert("cookie".to_string(), format!("{COOKIE}={}", s.session()));
        }
        let r = handle(
            s,
            &Req {
                method: method.into(),
                target: "/api/settings".into(),
                headers: h,
                body: body.as_bytes().to_vec(),
            },
        );
        let txt = String::from_utf8_lossy(&r.body).to_string();
        (r.status, serde_json::from_str(&txt).unwrap_or(Value::Null))
    }

    #[test]
    fn get_can_cookie_va_loi_thi_giu_ban_cu() {
        let (s, _d) = state();
        assert_eq!(goi(&s, "GET", "", None, JSON, false).0, 401);
        let (st, v) = goi(&s, "GET", "", None, JSON, true);
        assert_eq!(st, 200);
        assert_eq!(v["loading"], true);
        s.put_settings(Ok(json!({ "revision": "r1", "truong": [] })), 10);
        assert_eq!(
            goi(&s, "GET", "", None, JSON, true).1["data"]["revision"],
            "r1"
        );
        s.put_settings(Err("đọc hỏng thử".into()), 20);
        let (_, v) = goi(&s, "GET", "", None, JSON, true);
        assert_eq!(v["error"], "đọc hỏng thử");
        assert_eq!(v["data"]["revision"], "r1", "lỗi GIỮ bản cũ");
    }

    type Goi = Arc<Mutex<Vec<(String, Value, String)>>>;

    fn gan(
        s: &UiState,
        tra: impl Fn() -> Result<(String, Option<Value>), Loi> + Send + Sync + 'static,
    ) -> Goi {
        let so: Goi = Arc::new(Mutex::new(Vec::new()));
        let so2 = Arc::clone(&so);
        s.set_settings_provider(Box::new(move |key, value, rev| {
            so2.lock()
                .unwrap()
                .push((key.to_string(), value.clone(), rev.to_string()));
            tra()
        }));
        so
    }

    #[test]
    fn post_bi_chan_o_hang_rao_thi_khong_goi_cua_ghi() {
        let (s, _d) = state();
        let than = r#"{"key":"pin_following","value":true,"revision":"r1"}"#;
        assert_eq!(
            goi(&s, "POST", than, Some(ORIGIN), JSON, true).0,
            503,
            "chưa gắn cửa ghi"
        );
        let so = gan(&s, || Ok(("⚙ đã đặt".into(), None)));
        let ca: Vec<(&str, Option<&str>, &str, bool, u16)> = vec![
            (than, Some(ORIGIN), JSON, false, 401),
            (than, None, JSON, true, 403),
            (than, Some("http://evil.test"), JSON, true, 403),
            (
                than,
                Some(ORIGIN),
                "application/x-www-form-urlencoded",
                true,
                415,
            ),
            ("không phải json", Some(ORIGIN), JSON, true, 400),
            (
                r#"{"value":true,"revision":"r1"}"#,
                Some(ORIGIN),
                JSON,
                true,
                400,
            ),
            (
                r#"{"key":"","value":true,"revision":"r1"}"#,
                Some(ORIGIN),
                JSON,
                true,
                400,
            ),
            (
                r#"{"key":"pin_following","revision":"r1"}"#,
                Some(ORIGIN),
                JSON,
                true,
                400,
            ),
            (
                r#"{"key":"pin_following","value":true}"#,
                Some(ORIGIN),
                JSON,
                true,
                400,
            ),
            (
                r#"{"key":"pin_following","value":true,"revision":7}"#,
                Some(ORIGIN),
                JSON,
                true,
                400,
            ),
        ];
        for (body, origin, ctype, cookie, mong) in ca {
            let (st, v) = goi(&s, "POST", body, origin, ctype, cookie);
            assert_eq!(st, mong, "thân {body} · origin {origin:?} · {ctype}: {v}");
        }
        assert!(
            so.lock().unwrap().is_empty(),
            "bị chặn ở hàng rào ⟹ cửa ghi KHÔNG được gọi lần nào"
        );
    }

    #[test]
    fn post_dung_goi_cua_ghi_mot_lan_va_thay_ban_dem_ngay() {
        let (s, _d) = state();
        s.put_settings(Ok(json!({ "revision": "r1" })), 10);
        let so = gan(&s, || {
            Ok((
                "⚙ đã đặt auto_handover.at_percent = 55".into(),
                Some(json!({ "revision": "r2" })),
            ))
        });
        let (st, v) = goi(
            &s,
            "POST",
            r#"{"key":"auto_handover.at_percent","value":55,"revision":"r1"}"#,
            Some(ORIGIN),
            JSON,
            true,
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["data"]["msg"], "⚙ đã đặt auto_handover.at_percent = 55");
        assert_eq!(v["data"]["settings"]["revision"], "r2");
        assert_eq!(
            *so.lock().unwrap(),
            vec![(
                "auto_handover.at_percent".to_string(),
                json!(55),
                "r1".to_string()
            )],
            "đúng một lần, đúng ba thứ màn gửi"
        );
        assert_eq!(
            goi(&s, "GET", "", None, JSON, true).1["data"]["revision"],
            "r2",
            "bản đệm thay NGAY, không đợi 15 giây"
        );
    }

    #[test]
    fn lech_revision_va_tu_choi_la_409_co_ma_rieng() {
        let (s, _d) = state();
        s.put_settings(Ok(json!({ "revision": "r1" })), 10);
        let than = r#"{"key":"pin_following","value":true,"revision":"r1"}"#;
        gan(&s, || Err(Loi::LechRevision("r9".into())));
        let (st, v) = goi(&s, "POST", than, Some(ORIGIN), JSON, true);
        assert_eq!(st, 409, "{v}");
        assert_eq!(v["code"], "lech_revision");
        assert_eq!(v["revision"], "r9", "trả revision hiện tại");
        assert!(v["data"].is_null());
        gan(&s, || {
            Err(Loi::TuChoi("'có lẽ' không phải true/false".into()))
        });
        let (st, v) = goi(&s, "POST", than, Some(ORIGIN), JSON, true);
        assert_eq!(st, 409);
        assert_eq!(v["code"], "tu_choi");
        assert_eq!(
            v["error"], "'có lẽ' không phải true/false",
            "lời từ chối nguyên văn"
        );
        assert_eq!(
            goi(&s, "GET", "", None, JSON, true).1["data"]["revision"],
            "r1",
            "bị từ chối ⟹ bản đệm không đổi"
        );
    }
}
