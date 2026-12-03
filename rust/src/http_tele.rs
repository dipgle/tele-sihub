//! MỘT cửa HTTP tới Telegram — lỗi đi ra KHÔNG BAO GIỜ mang URL, vì URL mang KHOÁ BOT.
//!
//! 🔴 Ca thật 02/12 (phiên tfl5/may-chu, Quang duyệt vá 03/12): một lần gửi Telegram hỏng mạng, câu lỗi
//! in nguyên `https://api.telegram.org/bot<khoá>/…` ra phiên gọi. Gốc: `reqwest::Error` của lượt GỬI
//! (kết nối, hết giờ, chuyển hướng) hiển thị kèm ` for url (…)` — và `telegram.rs` có
//! 33 chỗ `e.to_string()` đưa câu ấy đi tiếp: vào nhật ký (đã che từ 08-11, `logging::redact`), vào
//! CHÍNH Telegram (`send_text` câu lỗi, vd `telegram_getfile_failed`), và vào chuỗi `Err` trả cho chỗ
//! gọi (stderr của `huba gui` qua `confirm::tell`).
//!
//! Vá ở NGUỒN, không vá từng dòng: `telegram.rs` và `confirm.rs` chỉ cầm [`Khach`] — cùng tên phương
//! thức với reqwest (`post`/`get`/`json`/`send`/`status`/`text`/`bytes`), nên chỗ gọi không đổi, nhưng
//! lỗi duy nhất có thể đi ra là [`LoiMang`]: dựng bằng `without_url()` rồi qua `logging::redact`. Không
//! còn con đường nào để một `reqwest::Error` thô thoát khỏi hai tệp ấy — bài `khoa_bot_khong_lo.rs`
//! canh cả hình dạng lỗi lẫn việc hai tệp không cầm `reqwest::blocking::Client` trần.

use std::fmt;
use std::time::Duration;

/// Lỗi mạng/HTTP tới Telegram, ĐÃ bỏ URL. Giữ các câu hỏi chỗ gọi cần (`is_timeout`, `is_connect`).
#[derive(Debug, Clone)]
pub struct LoiMang {
    chu: String,
    het_gio: bool,
    ket_noi: bool,
}

impl LoiMang {
    pub fn tu(e: reqwest::Error) -> Self {
        let het_gio = e.is_timeout();
        let ket_noi = e.is_connect();
        // `without_url` bỏ phần ` for url (…)`; `redact` là lưới thứ hai cho chuỗi nguồn (vd lỗi
        // hyper/IO) có lỡ nhắc lại đường dẫn `/bot<khoá>/`.
        let chu = crate::logging::redact(&e.without_url().to_string());
        LoiMang {
            chu,
            het_gio,
            ket_noi,
        }
    }
    pub fn is_timeout(&self) -> bool {
        self.het_gio
    }
    pub fn is_connect(&self) -> bool {
        self.ket_noi
    }
}

impl fmt::Display for LoiMang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.chu)
    }
}

impl std::error::Error for LoiMang {}

/// `reqwest::blocking::Client` bọc lại — nhân bản rẻ (bên trong là `Arc`), dùng chung giữa các luồng.
#[derive(Clone)]
pub struct Khach(reqwest::blocking::Client);

impl Khach {
    /// Bọc một client đã dựng (`Client::builder()…build()` — lỗi dựng không mang URL).
    pub fn boc(c: reqwest::blocking::Client) -> Self {
        Khach(c)
    }
    pub fn new() -> Self {
        Khach(reqwest::blocking::Client::new())
    }
    pub fn post(&self, url: impl AsRef<str>) -> YeuCau {
        YeuCau(self.0.post(url.as_ref()))
    }
    pub fn get(&self, url: impl AsRef<str>) -> YeuCau {
        YeuCau(self.0.get(url.as_ref()))
    }
}

impl Default for Khach {
    fn default() -> Self {
        Self::new()
    }
}

pub struct YeuCau(reqwest::blocking::RequestBuilder);

impl YeuCau {
    pub fn json<T: serde::Serialize + ?Sized>(self, v: &T) -> Self {
        YeuCau(self.0.json(v))
    }
    pub fn query<T: serde::Serialize + ?Sized>(self, v: &T) -> Self {
        YeuCau(self.0.query(v))
    }
    pub fn multipart(self, f: reqwest::blocking::multipart::Form) -> Self {
        YeuCau(self.0.multipart(f))
    }
    pub fn timeout(self, d: Duration) -> Self {
        YeuCau(self.0.timeout(d))
    }
    pub fn send(self) -> Result<PhanHoi, LoiMang> {
        self.0.send().map(PhanHoi).map_err(LoiMang::tu)
    }
}

/// Đọc thân cũng trả [`LoiMang`]. Đo 03/12 trên reqwest 0.12.28: lỗi đọc thân dựng bằng `error::decode`,
/// KHÔNG gắn URL (`blocking/response.rs:250`, `async_impl/response.rs:273`) — bọc vẫn giữ để một bản
/// reqwest sau có gắn thì cũng không lọt, và để hai tệp Telegram không cầm `reqwest::Error` nào.
pub struct PhanHoi(reqwest::blocking::Response);

impl PhanHoi {
    pub fn status(&self) -> reqwest::StatusCode {
        self.0.status()
    }
    pub fn json<T: serde::de::DeserializeOwned>(self) -> Result<T, LoiMang> {
        self.0.json().map_err(LoiMang::tu)
    }
    pub fn text(self) -> Result<String, LoiMang> {
        self.0.text().map_err(LoiMang::tu)
    }
    pub fn bytes(self) -> Result<Vec<u8>, LoiMang> {
        self.0.bytes().map(|b| b.to_vec()).map_err(LoiMang::tu)
    }
}
