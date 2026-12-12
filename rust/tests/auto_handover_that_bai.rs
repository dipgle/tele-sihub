//! Lượt bàn giao HỎNG phải tự phanh — nhánh `Err` từng thử lại MỖI VÒNG.
//!
//! 🔴 Số đo sinh ra tệp này, 06/12 trên `logs/hubd.err`: phiên `ses_dba156de`
//! (opencode, acc8 kịch trần tháng) làm `sessions::handover` trả `Err`; log có
//! **128 dòng `auto_handover_failed` trong 24 phút**, cách nhau ~11 giây, tới
//! khi phiên bị đóng. Mỗi lượt là một `fork_call` tính vào hạn mức.
//!
//! Vì sao sổ cũ không bắt được: `AUTO_DONE_KEY` chỉ ghi ở nhánh `Ok`. Nhánh
//! `Stalled`/`Failed` đi qua `ghi_so_ban_giao(mo_duoc=false)` nên chỉ hỏi lại
//! khi ngữ cảnh leo thêm 2 điểm — còn nhánh `Err` không có `pct` nào để làm cột
//! mốc, nên phanh của nó phải là THỜI GIAN.

use std::collections::BTreeMap;

use huba::pipeline::{auto_fail_backoff_sec, auto_fail_con_giu, MocThatBai};

/// Đường cong: 5 phút rồi ×2, trần 1 giờ. Không giảm, không vượt trần.
#[test]
fn backoff_grows_and_never_exceeds_one_hour() {
    assert_eq!(
        auto_fail_backoff_sec(0),
        0,
        "chưa hỏng lần nào thì không chờ"
    );
    assert_eq!(auto_fail_backoff_sec(1), 300);
    assert_eq!(auto_fail_backoff_sec(2), 600);
    assert_eq!(auto_fail_backoff_sec(3), 1_200);
    assert_eq!(auto_fail_backoff_sec(4), 2_400);
    assert_eq!(auto_fail_backoff_sec(5), 3_600, "bậc 5 phải chạm trần");
    for n in 5..=40u32 {
        assert_eq!(auto_fail_backoff_sec(n), 3_600, "bậc {n} vượt trần 1 giờ");
    }
    for n in 1..40u32 {
        assert!(
            auto_fail_backoff_sec(n) <= auto_fail_backoff_sec(n + 1),
            "bậc {n} dài hơn bậc {} — đường cong phải không giảm",
            n + 1
        );
    }
}

/// Vừa hỏng xong thì bị giữ; qua mốc thì được thử lại.
///
/// Con số phải ĐỔI ĐƯỢC TRẠNG THÁI (luật 13): cùng một sổ, cùng một phiên,
/// khác đồng hồ ⟹ khác phán quyết. Nếu hàm luôn trả `Some` thì đây là phép đo
/// mù, và bài kiểm này phải đỏ.
#[test]
fn a_failure_holds_the_session_then_releases_it() {
    let at = 1_800_000_000_000i64;
    let mut so = BTreeMap::new();
    so.insert("ses_hong".to_string(), MocThatBai { n: 1, at_ms: at });

    assert_eq!(
        auto_fail_con_giu(&so, "ses_hong", at + 1_000),
        Some(299),
        "1 giây sau khi hỏng, còn ~299 giây chờ"
    );
    assert_eq!(
        auto_fail_con_giu(&so, "ses_hong", at + 300_000),
        None,
        "đúng mốc 5 phút phải được thử lại"
    );
}

/// Hỏng nhiều lần liên tiếp thì chờ lâu hơn — nếu không, "backoff" chỉ là một
/// con số cố định đội lốt.
#[test]
fn more_failures_in_a_row_wait_longer() {
    let at = 1_800_000_000_000i64;
    let lan_1 = MocThatBai { n: 1, at_ms: at };
    let lan_4 = MocThatBai { n: 4, at_ms: at };
    let at_10_phut = at + 600_000;

    let mut so = BTreeMap::new();
    so.insert("a".to_string(), lan_1);
    so.insert("b".to_string(), lan_4);

    assert_eq!(
        auto_fail_con_giu(&so, "a", at_10_phut),
        None,
        "lượt hỏng đầu: 10 phút là quá đủ để thử lại"
    );
    assert!(
        auto_fail_con_giu(&so, "b", at_10_phut).is_some(),
        "lượt hỏng thứ 4 phải còn bị giữ ở phút thứ 10 (chờ 40 phút)"
    );
}

/// Sổ của phiên KHÁC không được giữ phiên này.
#[test]
fn another_sessions_failure_does_not_hold_this_one() {
    let at = 1_800_000_000_000i64;
    let mut so = BTreeMap::new();
    so.insert("ses_khac".to_string(), MocThatBai { n: 9, at_ms: at });
    assert_eq!(auto_fail_con_giu(&so, "ses_toi", at + 1_000), None);
}

/// DÂY NỐI — bài kiểm trên đo đường cong, không đo rằng vòng chạy CÓ dùng nó.
///
/// Hình dạng đã trả giá trong repo này (xem `rust/tests/cycle_wiring.rs`): hàm
/// đúng, xanh, mà không ai gọi. Ba vế phải cùng có mặt trong `auto_handover`:
/// ① cửa giữ đứng TRƯỚC lượt `sessions::handover` (chặn đúng cái tốn hạn mức,
///    không phải một cửa rẻ phía sau);
/// ② nhánh `Err` GHI sổ;
/// ③ nhánh `Ok` XOÁ dấu (nếu không, một lượt hỏng sẽ giữ phiên mãi mãi).
#[test]
fn the_retry_brake_is_wired_around_the_expensive_call() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/pipeline.rs"))
        .expect("đọc được src/pipeline.rs");

    let start = src
        .find("fn auto_handover(")
        .expect("không còn `fn auto_handover` — đổi tên thì sửa cả bài kiểm này");
    let rest = &src[start..];
    let end = rest[1..]
        .find("\npub fn ")
        .or_else(|| rest[1..].find("\nfn "))
        .map(|i| i + 1)
        .unwrap_or(rest.len());
    let body = &rest[..end];

    let cua = body
        .find("auto_fail_con_giu(")
        .expect("auto_handover không hỏi sổ lượt hỏng ⟹ nhánh Err thử lại mỗi vòng");
    let goi_handover = body
        .find("crate::sessions::handover(")
        .expect("không còn lượt gọi handover trong auto_handover — sửa cả bài kiểm này");
    assert!(
        cua < goi_handover,
        "cửa backoff đứng SAU lượt handover — nó không chặn được lượt fork tốn hạn mức"
    );

    let nhanh_err = body
        .find("\n            Err(e) =>")
        .expect("không thấy nhánh Err của lượt handover trong auto_handover");
    let ghi_so = body
        .find("ghi_so_that_bai(")
        .expect("nhánh Err không ghi sổ lượt hỏng ⟹ vòng sau thử lại ngay");
    assert!(
        nhanh_err < ghi_so,
        "có ghi sổ nhưng không ở nhánh Err của lượt handover"
    );
    assert!(
        body[nhanh_err..].contains("\"lan\""),
        "log lượt hỏng không mang số lần ⟹ không đọc được nó đang ở bậc nào"
    );

    let nhanh_ok = body
        .find("\n            Ok(h) =>")
        .expect("không thấy nhánh Ok của lượt handover trong auto_handover");
    let xoa_so = body
        .find("xoa_so_that_bai(")
        .expect("nhánh Ok không xoá dấu hỏng ⟹ phiên bị giữ oan sau khi đã bàn giao được");
    assert!(nhanh_ok < xoa_so, "có xoá dấu nhưng không ở nhánh Ok");
}
