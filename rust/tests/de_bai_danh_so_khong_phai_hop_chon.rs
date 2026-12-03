//! Đề bài đánh số 1-2-3 của CHỦ MÁY nằm trên màn KHÔNG phải một hộp chọn.
//!
//! Hà 2026-12-03 18:51: *«rõ ràng không có hộp chọn mà lại không gửi được tin từ tele»*. Log hubd 11:48:56Z:
//! `keys_text_held_dialog … so_lua_chon: 3` — huba giữ câu anh gõ và trả «đang mở một HỘP CHỌN, nên tôi CHƯA gõ gì cả».
//! Màn lúc ấy (nguyên văn, lấy từ tin `/shot` huba gửi 22 giây sau — `fixtures/man-de-bai-danh-so-20261203.txt`):
//!
//! ```text
//! ❯ 1. Kéo huba về (máy tự cài lại).
//!   2. Kéo kho chung về, rồi kiểm gui-tele.py --thu x in ra ~/huba.
//!   3. Xoá ~/projects/hub/.env và ~/projects/hub/huba.env chép từ Mac nếu còn.»
//!   ⎿  2 skills available
//! ● Kho huba đã lấy được tin mới…
//! …
//! ❯            ← ô nhập đang sống ở đáy màn
//! ```
//!
//! CLI vẽ lại đề bài của người dùng với dấu `❯` ở đầu. Đề bài mở đầu bằng `1.` ⟹ dòng ấy mang đủ «con trỏ `❯` + dòng
//! đánh số», ba dòng ngắn liền nhau, bắt đầu từ 1 — qua hết mọi cửa của nhánh KHÔNG có dòng chân trong `parse_choices`.
//!
//! Thứ phân biệt là CẤU TRÚC: hộp chọn đang mở CHIẾM đáy màn — nó thay ô nhập. Phía dưới nó không thể còn một dấu nhắc
//! `❯` nào khác. Còn đề bài cũ thì luôn có ô nhập (và thường cả đề bài sau) nằm dưới.

use huba::keys::parse_choices;

const MAN_THAT: &str = include_str!("fixtures/man-de-bai-danh-so-20261203.txt");

#[test]
fn man_that_03_12_de_bai_danh_so_khong_phai_hop_chon() {
    // Tệp mẫu phải ĐÚNG là màn gây lỗi — không thì ca này xanh vì đo nhầm thứ.
    assert!(MAN_THAT.starts_with("❯ 1. Kéo huba về"), "tệp mẫu đổi rồi?");
    assert!(
        MAN_THAT.contains("\n  2. Kéo kho chung về")
            && MAN_THAT.contains("\n  3. Xoá ~/projects/hub/.env")
    );
    assert!(
        MAN_THAT.lines().any(|l| l.trim() == "❯"),
        "màn thật có ô nhập RỖNG đang sống ở đáy — đó là bằng chứng không có hộp nào mở"
    );
    let hop = parse_choices(MAN_THAT);
    assert!(
        hop.is_empty(),
        "đề bài đánh số của chủ máy bị đọc thành hộp chọn {} lựa chọn ⟹ mọi câu gõ từ Telegram bị giữ lại: {hop:?}",
        hop.len()
    );
}

#[test]
fn de_bai_danh_so_vua_go_xong_phien_chua_tra_loi() {
    // Hình dạng tối giản của cùng lỗi: đề bài vừa gửi, phiên chưa in gì, ô nhập đã vẽ lại bên dưới.
    let man = "❯ 1. Kéo huba về\n  2. Kéo kho chung\n  3. Xoá env cũ\n\n────────────\n❯ \n────────────\n  ⏵⏵ auto mode on\n";
    assert!(parse_choices(man).is_empty(), "{:?}", parse_choices(man));
    // …và khi chủ máy đã gõ dở câu kế vào ô nhập.
    let man = "❯ 1. Kéo huba về\n  2. Kéo kho chung\n  3. Xoá env cũ\n● Đang làm.\n────────────\n❯ câu đang gõ dở\n────────────\n";
    assert!(parse_choices(man).is_empty(), "{:?}", parse_choices(man));
}

#[test]
fn hop_that_mat_dong_chan_van_la_hop() {
    // ĐỐI CHỨNG NGƯỢC — cửa mới không được giết hộp thật. Hộp hỏi quyền mà dòng chân bị mép dưới màn cắt (21/214 màn
    // trong lần đo 21/08): con trỏ `❯` trên một lựa chọn, KHÔNG có gì bên dưới. Đề bài cũ của chủ máy (cũng mang `❯`)
    // nằm PHÍA TRÊN hộp thì không cản.
    let man = "❯ làm tiếp đi\n● Bash(cargo build)\n\n Do you want to proceed?\n❯ 1. Yes\n  2. Yes, and don't ask again\n  3. No\n";
    let hop = parse_choices(man);
    assert_eq!(hop.len(), 3, "{hop:?}");
    assert_eq!(hop[0], (1, "Yes".to_string()));
    // Con trỏ đứng ở lựa chọn 2 vẫn là hộp.
    let man = " Do you want to proceed?\n  1. Yes\n❯ 2. Yes, and don't ask again\n  3. No\n";
    assert_eq!(parse_choices(man).len(), 3);
}

#[test]
fn de_bai_mot_dong_danh_so_khong_bao_lanh_cho_doan_van_ben_duoi() {
    // KHOÁ hành vi (xanh cả trước lẫn sau lượt sửa 03/12 — nhờ luật «số liên tiếp», không nhờ cửa mới): đề bài `❯ 1. …`
    // ở trên + một đoạn văn 1-2-3 của phiên ở dưới không ghép thành hộp. Giữ để lần sau nới luật số thì ca này đỏ.
    let man = "❯ 1. việc đầu tiên trong đề bài một dòng\n● Tôi sẽ làm ba bước:\n  1. Đọc mã\n  2. Viết bài kiểm\n  3. Sửa\n";
    assert!(parse_choices(man).is_empty(), "{:?}", parse_choices(man));
}
