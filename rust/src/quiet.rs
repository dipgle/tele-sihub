//! GIỜ YÊN — máy không tự gọi chủ máy dậy trong một khung giờ.
//!
//! Hà 12/12: *"cấu hình không gửi từ 22h tới 7h"*. Cấu hình nằm trong
//! `huba.config.json` (⇒ `Config::quiet_hours`), mỗi đầu là `HH:MM` giờ địa
//! phương; rỗng = tắt.
//!
//! 🔴 HAI LOẠI TIN, HAI LUẬT KHÁC NHAU — chỗ này là toàn bộ ý nghĩa của tệp:
//! · Tin **TỰ ĐỘNG** (vừa xong · vừa tắt · bàn giao · đóng hộ · cửa sổ mồ côi):
//!   máy nói khi không ai hỏi. Đêm thì GIỮ, và ghi log — không im lặng.
//! · Tin **TRẢ LỜI** (lệnh chủ máy vừa gõ, `/session`, `/shot`, hộp xác nhận):
//!   KHÔNG BAO GIỜ bị giữ. Anh gõ lúc 23 giờ nghĩa là anh đang thức và đang
//!   chờ câu trả lời; giữ nó lại là biến điện thoại thành một cái nút hỏng.
//!
//! Thứ bị giữ không được phát lại lúc 7 giờ: sổ canh (`watch`) vẫn cập nhật,
//! nên trạng thái vẫn đọc được ở tin ghim và `/session` — phát lại một tin
//! "vừa xong" của 23 giờ vào 7 giờ sáng là nói một câu sai thời điểm.

use crate::config::Config;
use serde_json::json;

/// `"HH:MM"` → phút trong ngày. Rỗng hoặc sai định dạng ⇒ `None` (tắt).
///
/// THUẦN, và chấp nhận `7:5` như `07:05`: người viết tay cấu hình không phải
/// người gõ đúng khuôn.
pub fn phut_tu_hhmm(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (h, m) = s.split_once(':')?;
    let h: u64 = h.trim().parse().ok()?;
    let m: u64 = m.trim().parse().ok()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Đang trong khung yên không. Khung QUA ĐÊM được tính đúng: `tu > den` nghĩa
/// là `[tu, 24h) ∪ [0, den)`. Hai đầu bằng nhau ⇒ không có khung (tắt), chứ
/// không phải "yên cả ngày" — một cấu hình gõ nhầm không được làm huba câm.
pub fn trong_khung(now_phut: u64, tu: Option<u64>, den: Option<u64>) -> bool {
    match (tu, den) {
        (Some(t), Some(d)) if t < d => now_phut >= t && now_phut < d,
        (Some(t), Some(d)) if t > d => now_phut >= t || now_phut < d,
        _ => false,
    }
}

/// Có được gửi một tin TỰ ĐỘNG bây giờ không.
///
/// Không được ⇒ trả `false` và GHI LOG đủ để truy được: việc gì, dài bao nhiêu,
/// mở đầu bằng gì, khung giờ nào. Không ghi là biến "chủ máy dặn im" thành
/// "huba nuốt tin" — hai chuyện khác hẳn nhau.
pub fn duoc_gui_tu_dong(cfg: &Config, viec: &str, text: &str, now_phut: u64) -> bool {
    let tu = phut_tu_hhmm(&cfg.quiet_hours.tu);
    let den = phut_tu_hhmm(&cfg.quiet_hours.den);
    if !trong_khung(now_phut, tu, den) {
        return true;
    }
    crate::logging::info(
        "quiet_hours_held",
        json!({
            "viec": viec, "now_phut": now_phut,
            "tu": cfg.quiet_hours.tu, "den": cfg.quiet_hours.den,
            "do_dai": text.chars().count(),
            "dau": crate::exec::truncate(text, 120),
            "effect": "tin TỰ ĐỘNG bị giữ trong giờ yên — sổ vẫn cập nhật, xem tin ghim / /session; \
                       tin TRẢ LỜI lệnh của chủ máy KHÔNG bị giữ"
        }),
    );
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_hhmm_va_tu_choi_rac() {
        assert_eq!(phut_tu_hhmm("22:00"), Some(1320));
        assert_eq!(phut_tu_hhmm("07:00"), Some(420));
        assert_eq!(phut_tu_hhmm(" 7:5 "), Some(425));
        assert_eq!(phut_tu_hhmm("24:00"), None);
        assert_eq!(phut_tu_hhmm("07:60"), None);
        assert_eq!(phut_tu_hhmm("tối"), None);
        assert_eq!(phut_tu_hhmm(""), None);
    }

    #[test]
    fn khung_qua_dem_tinh_ca_hai_dau() {
        let (tu, den) = (Some(1320), Some(420));
        assert!(trong_khung(1320, tu, den), "đúng 22:00 là đã yên");
        assert!(trong_khung(1380, tu, den), "23:00 yên");
        assert!(trong_khung(0, tu, den), "00:00 yên");
        assert!(trong_khung(419, tu, den), "06:59 yên");
        assert!(!trong_khung(420, tu, den), "07:00 hết yên");
        assert!(!trong_khung(720, tu, den), "12:00 không yên");
        assert!(!trong_khung(1319, tu, den), "21:59 chưa yên");
    }

    #[test]
    fn khung_trong_ngay_va_khung_tat() {
        let (tu, den) = (Some(60), Some(180));
        assert!(trong_khung(60, tu, den));
        assert!(trong_khung(179, tu, den));
        assert!(!trong_khung(180, tu, den));
        // Hai đầu bằng nhau / thiếu một đầu / sai định dạng ⟹ TẮT, không câm.
        assert!(!trong_khung(120, Some(60), Some(60)));
        assert!(!trong_khung(120, None, Some(420)));
        assert!(!trong_khung(120, Some(1320), None));
    }
}
