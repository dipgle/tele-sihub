//! Khoá bot Telegram KHÔNG được lọt ra qua câu lỗi — `http_tele.rs`.
//!
//! Ca thật 02/12: một lần gửi Telegram hỏng mạng, câu lỗi in nguyên `https://api.telegram.org/bot<khoá>/…`
//! ra phiên gọi (lời nhờ của tfl5/may-chu, Quang duyệt vá 03/12). Hai bài:
//! 1. lỗi mạng THẬT (cổng đóng trên 127.0.0.1) với URL mang khoá giả ⟹ chuỗi lỗi của `Khach` không còn khoá —
//!    kèm phép kiểm rằng chính `reqwest::Error` thô CÓ mang khoá (không thì bài 1 đo mù);
//! 2. `telegram.rs` · `confirm.rs` không cầm `reqwest::blocking::Client` trần — mọi lỗi của hai tệp đều đi
//!    qua `LoiMang` (chỗ duy nhất được nhắc tên kiểu ấy là dòng DỰNG `Client::builder()`).
//!
//! (Lỗi ĐỌC THÂN của reqwest 0.12.28 không gắn URL — bài kiểm cho nó không bao giờ đỏ được nên KHÔNG viết;
//! xem chú thích `PhanHoi` trong `http_tele.rs`.)

use huba::http_tele::Khach;

const KHOA: &str = "123456789:AAH-khoa-gia-KHONG-DUOC-LO";

/// Một cổng loopback chắc chắn ĐÓNG: mở rồi đóng ngay để lấy số cổng.
fn cong_dong() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let p = l.local_addr().unwrap().port();
    drop(l);
    p
}

#[test]
fn loi_gui_khong_mang_khoa() {
    let url = format!("http://127.0.0.1:{}/bot{KHOA}/sendMessage", cong_dong());
    // Đối chứng nguồn: lỗi THÔ của reqwest có mang khoá — nếu không, bài này không đo được gì.
    let tho = reqwest::blocking::Client::new()
        .post(&url)
        .send()
        .expect_err("cổng đóng phải lỗi");
    assert!(
        tho.to_string().contains(KHOA),
        "fixture hỏng: lỗi thô không mang khoá — `{tho}`"
    );

    let e = match Khach::new()
        .post(&url)
        .json(&serde_json::json!({"text": "x"}))
        .send()
    {
        Err(e) => e,
        Ok(_) => panic!("cổng đóng phải lỗi"),
    };
    let chu = e.to_string();
    assert!(!chu.is_empty(), "câu lỗi rỗng — mất lý do");
    assert!(!chu.contains(KHOA), "khoá lọt qua LoiMang: `{chu}`");
    assert!(!chu.contains("AAH-khoa"), "một phần khoá lọt: `{chu}`");
    assert!(e.is_connect(), "phải giữ được câu hỏi «lỗi kết nối?»");
    // Chuỗi `Err(String)` mà `confirm::tell` / `post_retry` trả ra và `huba gui` in ra stderr
    // đều dựng từ chính `to_string()` này.
    let qua_format = format!("⚠ không báo được Telegram: {e}");
    assert!(!qua_format.contains(KHOA));
}

#[test]
fn telegram_va_confirm_khong_cam_client_tran() {
    let goc = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sai = Vec::new();
    for tep in ["telegram.rs", "confirm.rs"] {
        let s = std::fs::read_to_string(goc.join(tep)).expect("đọc nguồn");
        for (i, dong) in s.lines().enumerate() {
            let d = dong.trim_start();
            if d.starts_with("//") {
                continue;
            }
            if d.contains("reqwest::blocking::Client")
                && !d.contains("reqwest::blocking::Client::builder()")
            {
                sai.push(format!("{tep}:{} {}", i + 1, d));
            }
            if d.contains("reqwest::Error") {
                sai.push(format!("{tep}:{} {}", i + 1, d));
            }
        }
    }
    assert!(
        sai.is_empty(),
        "client/lỗi reqwest TRẦN trong tệp nói chuyện với Telegram — đi qua http_tele::Khach:\n{}",
        sai.join("\n")
    );
}
