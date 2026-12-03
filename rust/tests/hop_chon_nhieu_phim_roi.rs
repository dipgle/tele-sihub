//! Hộp CHỌN NHIỀU trên nền PHÍM RỜI (tmux · console Windows): bấm một ô thì
//! đúng MỘT ô đổi dấu.
//!
//! 🔴 Hà 2026-12-03 18:59 (phiên `zkey`, máy Ubuntu): *"bấm 4 mà mục 1 vẫn bị
//! tích"*. Nhật ký `~/huba/logs/huba.log` 11:57–11:58Z, năm cú bấm liền, cả năm
//! cùng một hình dạng:
//!     keys_checkbox_plan n=1 plan=[["enter"],["up","up"],["enter"]]
//!     keys_multi_toggle  flipped=[1,3]
//!     keys_checkbox_plan n=4 plan=[["enter"],["down","down","down"],["enter"]]
//!     keys_multi_toggle  flipped=[1,4]
//!
//! Gốc: kế hoạch BA LƯỢT của `nav_plan` được xếp cho macOS, nơi mỗi lượt
//! `do script` tự kèm một CR (lượt 1 lật ô đang đứng, lượt 2 lật nó LẠI rồi
//! dời đi). `keys_tmux::press_writes` gửi phím rời, KHÔNG kèm CR — nên lượt 2
//! chỉ dời, cú lật ở lượt 1 không ai trả lại: ô con trỏ vừa đứng mất/được dấu
//! oan. Hai ô đổi = đúng hai cú `enter` trong kế hoạch.
//!
//! Bài kiểm đo KẾT QUẢ trên hộp (ô nào đổi dấu), không đo hình dạng kế hoạch:
//! chạy kế hoạch qua một bộ mô phỏng giữ ĐÚNG luật phím đã đo của từng nền.
//! Luật nền ở đây tự khai (`KEM_CR`), KHÔNG đọc hằng của thư viện — nếu thư viện
//! khai sai nền thì bài này phải đỏ, không đỏ theo được.

use huba::keys::{checkbox_plan, checkbox_plan_for, submit_plan_for, tick_marks};

/// Màn THẬT: `/shot` phiên `zkey` lúc 2026-12-03T11:57Z, giữa hai cú bấm hỏng
/// (dòng 492567 của nhật ký). Con trỏ ở mục 3, ô 1 và 3 đang tích — chính là
/// dấu vết của cú bấm `n=3` trước đó.
const MAN_THAT: &str = include_str!("fixtures/hop-chon-nhieu-tmux-2026-12-03.txt");

/// Nền đang chạy có kèm CR mỗi lượt ghi không — khai độc lập với thư viện.
/// macOS: `do script` (luật 13 trong CLAUDE.md). Linux: `tmux send-keys`.
/// Windows: `WriteConsoleInput`. Hai nền sau gửi phím rời.
const KEM_CR: bool = cfg!(target_os = "macos");

/// Chạy một kế hoạch lên hộp `(con trỏ, dấu tích theo mục)`; trả ô đã đổi.
///
/// Luật đã đo:
/// · kèm CR (macOS, `keys::press_writes` — năm phép đo 2026-08-17): mỗi lượt ghi
///   = ĐÚNG MỘT cú lật vào ô con trỏ đang đứng LÚC BẮT ĐẦU lượt (hai CR trong
///   một lượt gộp làm một), rồi mũi tên trong lượt dời con trỏ;
/// · phím rời (tmux/console): `enter` lật ô đang đứng, `up`/`down` chỉ dời —
///   khớp nhật ký 03/12: hai `down` + hai `enter` ⟹ đúng hai ô đổi, không ba.
fn chay(man: &str, plan: &[Vec<String>], kem_cr: bool) -> Vec<usize> {
    let muc: Vec<usize> = tick_marks(man).iter().map(|(n, _)| *n).collect();
    let mut dau: Vec<bool> = tick_marks(man).iter().map(|(_, on)| *on).collect();
    let mut tro = man
        .lines()
        .find_map(|l| {
            let t = l.trim_start().strip_prefix('\u{276f}')?.trim();
            let (n, rest) = t.split_once('.')?;
            rest.trim_start()
                .starts_with('[')
                .then(|| n.trim().parse::<usize>().ok())?
        })
        .and_then(|n| muc.iter().position(|m| *m == n))
        .expect("màn phải có con trỏ đứng trên một mục");
    let truoc = dau.clone();
    let doi = |tro: &mut usize, k: &str| match k {
        "down" => *tro = (*tro + 1).min(muc.len() - 1),
        "up" => *tro = tro.saturating_sub(1),
        _ => {}
    };
    for luot in plan {
        if kem_cr {
            dau[tro] = !dau[tro];
            for k in luot {
                doi(&mut tro, k);
            }
        } else {
            for k in luot {
                if k == "enter" {
                    dau[tro] = !dau[tro];
                } else {
                    doi(&mut tro, k);
                }
            }
        }
    }
    muc.iter()
        .zip(truoc.iter().zip(dau.iter()))
        .filter(|(_, (a, b))| a != b)
        .map(|(n, _)| *n)
        .collect()
}

/// Dời `❯` sang mục `n` trên màn thật — để thử mọi điểm xuất phát.
fn tro_o(n: usize) -> String {
    MAN_THAT
        .lines()
        .map(|l| {
            let t = l.trim_start();
            let bo = t.strip_prefix('\u{276f}').map(str::trim_start).unwrap_or(t);
            let la_muc = bo.split_once('.').is_some_and(|(s, r)| {
                s.trim().parse::<usize>().is_ok() && r.trim_start().starts_with('[')
            });
            if !la_muc {
                return l.to_string();
            }
            let so: usize = bo.split_once('.').unwrap().0.trim().parse().unwrap();
            if so == n {
                format!("\u{276f} {bo}")
            } else {
                format!("  {bo}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 🔴 CA CỦA HÀ, đúng nền đang chạy: từ màn thật (con trỏ ở mục 3), bấm mục
/// nào cũng chỉ đúng mục ấy đổi dấu. Trước bản sửa, trên Linux: bấm 1 ⟹ [1,3].
#[test]
fn man_that_bam_muc_nao_chi_muc_ay_doi_dau() {
    for n in 1..=5 {
        let plan = checkbox_plan(MAN_THAT, n).expect("màn thật phải dựng được kế hoạch");
        let doi = chay(MAN_THAT, &plan, KEM_CR);
        assert_eq!(doi, vec![n], "bấm mục {n}: kế hoạch {plan:?} lật {doi:?}");
    }
}

/// Mọi cặp (con trỏ, đích) trên CẢ HAI luật nền — kế hoạch mỗi nền phải lành
/// trên chính luật của nó, kể cả khi máy chạy bài kiểm là nền kia.
#[test]
fn moi_cap_tro_dich_tren_ca_hai_nen() {
    for kem_cr in [true, false] {
        for tu in 1..=5 {
            let man = tro_o(tu);
            for den in 1..=5 {
                let plan = checkbox_plan_for(&man, den, kem_cr).expect("phải dựng được");
                let doi = chay(&man, &plan, kem_cr);
                assert_eq!(
                    doi,
                    vec![den],
                    "kem_cr={kem_cr} {tu}→{den}: {plan:?} lật {doi:?}"
                );
            }
        }
    }
}

/// ĐỐI CHỨNG NGƯỢC: kế hoạch của nền này chạy trên luật nền kia phải HỎNG —
/// không thì bộ mô phỏng không phân biệt được hai nền và mọi màu xanh ở trên mù.
#[test]
fn doi_chung_nguoc_ke_hoach_sai_nen_thi_lat_hai_o() {
    let man = tro_o(3);
    let mac = checkbox_plan_for(&man, 1, true).unwrap();
    assert_eq!(
        chay(&man, &mac, false),
        vec![1, 3],
        "đúng hình dạng nhật ký 03/12"
    );
    let roi = checkbox_plan_for(&man, 1, false).unwrap();
    assert_ne!(
        chay(&man, &roi, true),
        vec![1],
        "phím rời chạy trên luật CR phải hỏng"
    );
}

/// Đứng sẵn ở đích: một cú `enter` trên cả hai nền.
#[test]
fn dung_san_o_dich_mot_cu_enter() {
    for kem_cr in [true, false] {
        let plan = checkbox_plan_for(&tro_o(4), 4, kem_cr).unwrap();
        assert_eq!(plan, vec![vec!["enter".to_string()]], "kem_cr={kem_cr}");
    }
}

/// Gửi bảng trên nền phím rời: không `enter` nào trước mũi tên — một cú `enter`
/// tại chỗ là LẬT ô đang đứng (không CR nào ở lượt sau trả nó lại), rồi mới gửi.
#[test]
fn gui_bang_phim_roi_khong_lat_o_truoc_khi_gui() {
    let man = "  1. [✔] A\n\u{276f} 2. [ ] B\n     Submit\nEnter to select · ↑/↓ to navigate · Esc to cancel\n";
    let Some(plan) = submit_plan_for(man, 0, false) else {
        return; // màn này không có Submit kiểu ấy thì không có gì để gửi
    };
    let phang: Vec<&str> = plan.iter().flatten().map(String::as_str).collect();
    assert_eq!(
        phang.last(),
        Some(&"enter"),
        "phải kết bằng enter: {plan:?}"
    );
    assert!(
        !phang[..phang.len() - 1].contains(&"enter"),
        "enter trước mũi tên = lật ô đang đứng: {plan:?}"
    );
    // Bản macOS giữ nguyên ba lượt đã đo.
    let mac = submit_plan_for(man, 0, true).unwrap();
    assert_eq!(mac.len(), 3, "{mac:?}");
}
