//! CỬA SỔ MỒ CÔI — phiên chết rồi, cửa sổ Terminal còn đứng đó.
//!
//! 🔴 Hà 2026-09-03: *"Đợi rất lâu nhưng cửa sổ terminal cũ không đóng mặc dù
//! cli thoát hết rồi, đang ở dấu nhắc lệnh của terminal"*.
//!
//! Đo ngay lúc ấy, và chỗ đo được mới là chỗ đáng vá: cửa sổ của lượt bàn giao
//! vừa xong (`1586`/`ttys007`) **đã đóng** lúc 16:40:07. Nhưng còn **hai** cửa
//! sổ khác đứng nguyên từ hôm trước — `1481`/`ttys008` (mở 01/09 19:05) và
//! `1786`/`ttys003` (mở 02/09 15:25) — cả hai chỉ còn `login` + `-zsh`,
//! `busy=false`, màn dừng ở dòng `claude --resume …`. huba **chỉ** dọn cửa sổ
//! của phiên nó đang bàn giao; cửa sổ có CLI tự chết thì không cuốn sổ nào biết.
//!
//! Hà chốt 03/09: **BÁO, KHÔNG TỰ ĐÓNG.** Quang 03/12 đổi: *«sau vài ngày lại còn phải đóng bằng
//! tay»* ⟹ **tự đóng sau N phút** (`orphan_auto_close_min`, 0 = chỉ báo), đồng hồ đặt lại khi màn đổi.
//! Vì thế phép NHẬN DẠNG giờ còn đắt hơn: nhận nhầm là ĐÓNG nhầm cửa sổ anh đang gõ.
//!
//! 🔴 03/12 — bộ dò chưa từng thấy gì (0 `orphan_windows_found` trong cả nhật ký): (a) tập «tty còn
//! phiên» chứa luôn hàng cửa sổ trần `win-<tty>` của chính cửa sổ mồ côi; (b) phiên bị GIẾT không in
//! `claude --resume`. Các bài cuối tệp khoá hai chỗ ấy.

use huba::keys::Tab;
use huba::pipeline::{
    bam_man, dau_cli_bi_giet, dong_ho_mo_coi, is_orphan_window, live_cli_ttys, MoCoi,
};
use huba::sessions::LiveSession;
use std::collections::BTreeSet;

/// Màn THẬT của cửa sổ `1786`/`ttys003`, chép từ ảnh chụp 03/09 16:45.
///
/// Giữ nguyên văn: đây là bằng chứng, không phải một chuỗi viết cho vừa bài
/// kiểm. Nó cũng ghi lại một chuyện khác đáng nhớ — lượt mở phiên ấy rơi vào
/// `cmdand quote>` (chuỗi nháy chưa đóng), nên cửa sổ này chứa cả một lượt khởi
/// động hỏng lẫn một lượt CLI thoát bình thường.
const MAN_THAT: &str = "\
Last login: Wed Sep  2 15:21:00 on ttys002
username@Own-MacBook-Pro ~ % cd '/Users/username/projects' && claude3 --permission-mode auto 'Tiếp quản phiên trước
cmdand quote>
cmdand quote> # BÀN GIAO — làn A-DESIGN (`dwork/dev-dsign`, `lan/a-dsign`)
cmdand quote>

Resume this session with:
  claude --resume 9ba80be4-4c34-4650-9e03-8556e61f480a
username@Own-MacBook-Pro projects % ";

fn tab(tty: &str, busy: bool, screen: Option<&str>) -> Tab {
    Tab {
        tty: tty.to_string(),
        busy,
        procs: vec!["login".into(), "-zsh".into()],
        screen: screen.map(str::to_string),
        title: "projects — -zsh".to_string(),
    }
}

fn khong_phien() -> BTreeSet<String> {
    BTreeSet::new()
}

/// Ca đã đo được trên máy thật: hai cửa sổ rác, và huba mù với cả hai.
#[test]
fn cua_so_con_dau_nhac_sau_khi_cli_thoat_la_mo_coi() {
    assert!(
        is_orphan_window(
            &tab("ttys003", false, Some(MAN_THAT)),
            &khong_phien(),
            false
        ),
        "đây đúng cửa sổ Hà nhìn thấy — không nhận ra nó thì cả bản vá chẳng đo gì"
    );
}

/// ĐỐI CHỨNG NGƯỢC ①: tab CÒN BẬN không phải rác — đó là việc của sổ đóng.
///
/// Thiếu bài này thì một phép nhận dạng trả `true` cứng cũng xanh.
#[test]
fn tab_con_ban_khong_phai_rac() {
    assert!(
        !is_orphan_window(&tab("ttys003", true, Some(MAN_THAT)), &khong_phien(), false),
        "còn bận ⟹ `close_pending_tick` lo, đừng gọi là rác"
    );
}

/// ĐỐI CHỨNG NGƯỢC ②: **một tty được DÙNG LẠI** (luật 11b).
///
/// Ca thật 2026-08-12: chủ máy thoát CLI rồi gõ `claude` lại trong CHÍNH cửa sổ
/// ấy; scrollback vẫn còn dòng `claude --resume` của phiên trước. Hỏi màn thì ra
/// "rác", hỏi sổ phiên thì ra "đang chạy" — và sổ phiên mới là câu trả lời.
#[test]
fn tty_dang_co_phien_song_thi_khong_bao_gio_la_rac() {
    let mut song = BTreeSet::new();
    song.insert("ttys003".to_string());
    assert!(
        !is_orphan_window(&tab("ttys003", false, Some(MAN_THAT)), &song, false),
        "cửa sổ đang có phiên sống mà bị gọi là rác ⟹ giục chủ máy đóng phiên đang chạy"
    );
}

/// ĐỐI CHỨNG NGƯỢC ③: cửa sổ CHỦ MÁY tự mở, chưa từng chạy phiên nào.
///
/// Đây là lý do phép đo bắt bằng BẰNG CHỨNG DƯƠNG (`claude --resume` trên màn)
/// chứ không bằng sự vắng mặt của tiến trình `claude`: hai cửa sổ dưới đây có
/// `procs` y hệt nhau, `busy` y hệt nhau, và chỉ khác nhau ở chỗ một cái đã
/// từng có phiên. Đo bằng sự vắng mặt thì cả hai đều "rác", và huba sẽ đi giục
/// chủ máy đóng cái cửa sổ anh vừa mở để gõ.
#[test]
fn cua_so_chu_may_vua_mo_khong_phai_rac() {
    let man = "Last login: Thu Sep  3 16:40:00 on ttys009\nusername@Own-MacBook-Pro ~ % ";
    assert!(
        !is_orphan_window(&tab("ttys009", false, Some(man)), &khong_phien(), false),
        "chưa từng có phiên nào ở đây ⟹ không phải việc của huba"
    );
}

/// ĐỐI CHỨNG NGƯỢC ④: `None` là **CHƯA ĐO ĐƯỢC**, không phải "màn sạch".
///
/// `Tab::screen` cố ý giữ hai chuyện khác nhau: `None` = lượt dò không xin chữ
/// (`terminal_tabs`), `Some("")` = xin rồi và màn thật sự trống. Gộp chúng lại
/// là dựng đúng cái bẫy `screen_of → None` của luật 13 — và ở đây nó fail-closed
/// đúng chiều: không đọc được thì KHÔNG kết luận, chứ không đoán bừa một hướng.
#[test]
fn khong_doc_duoc_man_thi_khong_ket_luan() {
    assert!(
        !is_orphan_window(&tab("ttys003", false, None), &khong_phien(), false),
        "`None` là chưa đo được — không được đọc thành 'có rác' hay 'không rác'"
    );
    assert!(
        !is_orphan_window(&tab("ttys003", false, Some("")), &khong_phien(), false),
        "màn trống thì không có bằng chứng nào cả"
    );
}

/// ĐỐI CHỨNG NGƯỢC ⑤ — CÁI BẪY THẬT: phiên đang **BÀN VỀ** lệnh khôi phục.
///
/// Cùng bài học với `keys::account_blocked_on_screen`: một phiên đang nói về
/// chuyện khôi phục phiên — **chính phiên viết bài kiểm này**, cả buổi chiều
/// 03/09 — chép nguyên văn `claude --resume <id>` vào giữa một câu tiếng Việt.
/// Màn dưới đây CHỨA đúng chuỗi ấy, nên một phép đo bằng `contains` sẽ xanh rồi
/// đi mách chủ máy đóng cửa sổ anh đang gõ.
///
/// Neo vào ĐẦU DÒNG thì cùng chuỗi ấy đứng giữa câu không còn khớp — và đó là
/// khác biệt duy nhất giữa bài này với bài đầu tiên.
#[test]
fn cau_van_nhac_toi_lenh_resume_khong_phai_bang_chung() {
    let man = "\
Nếu cửa sổ ấy chết thì mở lại bằng claude --resume 9ba80be4-4c34-4650 nhé anh.
Tôi đang chờ cổng chạy xong rồi báo lại.
❯ ";
    assert!(
        man.contains("claude --resume "),
        "bài kiểm này chỉ có nghĩa khi màn THẬT SỰ chứa chuỗi ấy — không thì nó \
         chẳng bẫy được phép đo nào"
    );
    assert!(
        !is_orphan_window(&tab("ttys003", false, Some(man)), &khong_phien(), false),
        "nhận theo `contains` ⟹ mách nhầm về đúng cửa sổ đang làm việc"
    );
}

/// Và vế còn lại của cùng cái neo: dấu THẬT bị thụt lề hai khoảng trắng
/// (`claude` in ra như thế), nên neo không được chặt tới mức đòi cột 0.
#[test]
fn dau_that_bi_thut_le_van_phai_bat_duoc() {
    assert!(
        MAN_THAT.contains("\n  claude --resume "),
        "bản chép phải giữ đúng hai khoảng trắng thụt lề của `claude`"
    );
    assert!(
        is_orphan_window(
            &tab("ttys003", false, Some(MAN_THAT)),
            &khong_phien(),
            false
        ),
        "neo chặt tới mức đòi cột 0 thì trượt đúng dấu thật"
    );
}

fn hang(id: &str, tty: &str) -> LiveSession {
    LiveSession {
        session_id: id.to_string(),
        tty: tty.to_string(),
        ..Default::default()
    }
}

/// 🔴 Gốc (a): hàng cửa sổ trần `win-ttys003` của CHÍNH cửa sổ mồ côi không được làm nó «có phiên».
/// Đối chứng ngược: tính tập tty trên MỌI hàng (như bản cũ) ⟹ bài này ĐỎ.
#[test]
fn hang_cua_so_tran_khong_lam_tty_thanh_co_phien() {
    let rows = vec![
        hang("win-ttys003", "ttys003"),
        hang("9ba80be4-4c34-4650-9e03-8556e61f480a", "ttys004"),
    ];
    let song = live_cli_ttys(&rows);
    assert!(
        !song.contains("ttys003"),
        "hàng win-<tty> bị tính là phiên sống"
    );
    assert!(song.contains("ttys004"), "phiên CLI thật phải được tính");
    assert!(
        is_orphan_window(&tab("ttys003", false, Some(MAN_THAT)), &song, false),
        "cửa sổ mồ côi bị chính hàng cửa sổ trần của nó che mất"
    );
}

/// Gốc (b): phiên bị `kill` (SIGTERM) — zsh in `zsh: terminated  claude …`, KHÔNG có `claude --resume`.
#[test]
fn phien_bi_kill_de_lai_dong_zsh_terminated() {
    let man = "\
⏺ Đã xong mạch, chờ lượt kế.
zsh: terminated  CLAUDE_CONFIG_DIR=/Users/x/.claude-acc3 claude --permission-mode auto
x@mac projects % ";
    assert!(
        is_orphan_window(&tab("ttys021", false, Some(man)), &khong_phien(), false),
        "phiên bị kill không được nhận ra ⟹ cửa sổ nằm đó tới khi đóng tay"
    );
    assert!(dau_cli_bi_giet("zsh: killed     opencode --session x"));
    // Đối chứng: chương trình KHÁC bị giết không phải dấu của phiên trợ lý.
    assert!(!dau_cli_bi_giet("zsh: terminated  python3 scripts/x.py"));
    // Đối chứng: câu văn nhắc tới dòng ấy giữa đoạn không phải bằng chứng.
    assert!(!dau_cli_bi_giet(
        "phiên cũ in ra zsh: terminated  claude khi bị kill"
    ));
}

/// Bằng chứng thứ ba: huba ĐÃ THẤY phiên CLI sống trên đúng tab này (sổ `orphan:host`).
#[test]
fn tung_co_phien_la_bang_chung_duong() {
    let man = "Last login: Wed Dec  3 09:00:00 on ttys016\nx@mac ~ % ";
    assert!(is_orphan_window(
        &tab("ttys016", false, Some(man)),
        &khong_phien(),
        true
    ));
    assert!(
        !is_orphan_window(&tab("ttys016", false, Some(man)), &khong_phien(), false),
        "không có bằng chứng nào thì cửa sổ chủ máy vừa mở KHÔNG phải rác"
    );
}

/// Tab còn một CLI (kể cả CLI huba đang mù — tài khoản không đọc được) thì KHÔNG phải rác, dù sổ nói gì.
#[test]
fn tab_con_cli_chay_khong_bao_gio_la_rac() {
    let mut t = tab("ttys016", false, Some(MAN_THAT));
    t.procs.push("claude".into());
    assert!(!is_orphan_window(&t, &khong_phien(), true));
}

/// Đồng hồ tự đóng: đếm từ lần đầu thấy · tới hạn sau N phút · màn ĐỔI thì đếm lại · N = 0 chỉ báo.
#[test]
fn dong_ho_tu_dong_dem_lai_khi_man_doi() {
    let h = bam_man(Some(MAN_THAT));
    let (m, toi) = dong_ho_mo_coi(None, h, 1000, 30);
    assert_eq!(m, MoCoi { t: 1000, h });
    assert!(!toi);
    let (_, toi) = dong_ho_mo_coi(Some(&m), h, 1000 + 29 * 60, 30);
    assert!(!toi, "chưa đủ 30 phút");
    let (_, toi) = dong_ho_mo_coi(Some(&m), h, 1000 + 30 * 60, 30);
    assert!(toi, "đủ 30 phút, màn không đổi ⟹ tới hạn");
    let h2 = bam_man(Some("x@mac ~ % ls\nREADME.md\nx@mac ~ % "));
    let (m2, toi) = dong_ho_mo_coi(Some(&m), h2, 1000 + 40 * 60, 30);
    assert!(!toi, "có người gõ vào cửa sổ ⟹ đếm lại, KHÔNG đóng");
    assert_eq!(m2.t, 1000 + 40 * 60);
    let (_, toi) = dong_ho_mo_coi(Some(&m), h, 1000 + 999 * 60, 0);
    assert!(
        !toi,
        "orphan_auto_close_min = 0 ⟹ chỉ báo, không bao giờ đóng"
    );
}

/// Màn THẬT của cửa sổ phiên thử bị `kill -TERM` (03/12, claude 2.1.x) — chỉ tẩy tên người dùng/máy.
/// claude bắt SIGTERM rồi in dòng resume KÈM CỜ ĐỨNG TRƯỚC `--resume` ⟹ không có `zsh: terminated`,
/// và dòng ấy KHÔNG mở đầu bằng `claude --resume ` — dấu cũ trượt cả ca này.
const MAN_SIGTERM_CLAUDE_MOI: &str = "\
username@Own-MacBook-Pro ~ % cd $HOME/projects && CLAUDE_CONFIG_DIR=/Users/username/.claude-acc3 CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0 claude --permission-mode auto --model opus
Resume this session with:
claude --permission-mode auto --model opus --resume 31d63d71-9978-4514-89b0-1d8d5bebde08
username@Own-MacBook-Pro projects % ";

#[test]
fn dong_resume_co_co_dung_truoc_van_la_dau_thoat() {
    assert!(
        is_orphan_window(
            &tab("ttys001", false, Some(MAN_SIGTERM_CLAUDE_MOI)),
            &khong_phien(),
            false
        ),
        "claude mới in `claude <cờ> --resume <id>` — dấu cũ chỉ nhận `claude --resume `"
    );
    // Đối chứng: dòng LỆNH MỞ (đầu màn) có `claude --permission-mode …` nhưng không có `--resume` ⟹ không tính.
    let chi_lenh_mo = "x@mac ~ % claude --permission-mode auto --model opus\nx@mac ~ % ";
    assert!(!is_orphan_window(
        &tab("ttys001", false, Some(chi_lenh_mo)),
        &khong_phien(),
        false
    ));
}
