//! Hòm thư của phiên: phiên tự xếp lệnh, huba đọc id TỪ ĐƯỜNG DẪN.
//!
//! 🔴 Hà 2026-08-24: *"Phiên a nhận được lệnh chạy → gửi lệnh runin cho huba →
//! huba đẩy vào hàng chờ để chạy → chạy xong lấy kết quả dán vào hàng chờ của
//! phiên a"*, sau khi hỏi *"phải có hướng dẫn để phiên tự lấy đúng id mà huba
//! đang quản lý nó gửi kèm"*.
//!
//! 📌 Không phiên nào phải khai id, và đó là cả thiết kế. Hai ràng buộc có sẵn
//! ghép đúng vào nhau:
//! ① luật workspace — một phiên chỉ được GHI trong thư mục của chính nó, nên
//!    hòm thư không thể nằm trong cây của huba;
//! ② scratchpad của mỗi phiên **mang sẵn id trong đường dẫn**
//!    (`…/claude-501/<slug>/<id phiên>/scratchpad`) — đo 2026-08-24: 4/4 thư
//!    mục lấy mẫu đều có nhật ký `.jsonl` trùng tên.
//!
//! Phiên ghi vào đúng chỗ nó được phép ghi, và chính chỗ ấy khai hộ nó là ai.
//! Một id gõ tay thì gõ sai được; một id đọc từ đường dẫn thì không.

use huba::pipeline::{
    scan_session_inboxes, scan_session_inboxes_with, session_owning_scratchpad, RUNIN_INBOX_NAME,
};
use std::fs;
use std::path::{Path, PathBuf};

const SID: &str = "14b6b4b4-8886-4e56-868f-b1e878dde69d";

/// Dựng đúng hình dạng thật: `<gốc>/claude-501/<slug>/<id>/scratchpad/<tệp>`.
fn put(root: &Path, uid_dir: &str, slug: &str, sid: &str, body: &str) -> PathBuf {
    let dir = root.join(uid_dir).join(slug).join(sid).join("scratchpad");
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join(RUNIN_INBOX_NAME);
    fs::write(&f, body).unwrap();
    f
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("huba-inbox-test-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_command_is_read_and_the_session_id_comes_from_the_path() {
    let root = tmp("basic");
    put(
        &root,
        "claude-501",
        "-Users-username-projects",
        SID,
        "cd ~/projects/huba/rust && cargo test --offline\n",
    );
    let got = scan_session_inboxes(&root);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(got[0].0, SID, "id phải đọc từ ĐƯỜNG DẪN, không từ nội dung");
    assert_eq!(got[0].1, "cd ~/projects/huba/rust && cargo test --offline");
}

/// Phiên **opencode** cũng có hòm thư: id `ses_…` phải lọt phép thử.
///
/// 🔴 Đo 2026-11-12: `looks_like_uuid` đòi uuid 4 gạch ⇒ hòm thư của phiên
/// `ses_e346a315…` **vô hình**, nên phiên ấy không có đường đẩy lệnh bị chặn
/// (`git push`) cho huba chạy hộ. Cùng hình dạng lỗi với `s_`/`split_target`:
/// một hàm nhận dạng chỉ biết MỘT trong hai loại id đang sống trên máy.
#[test]
fn an_opencode_session_id_has_an_inbox_too() {
    const OC: &str = "ses_e349d2d17ffebjGNQ1kW7qVsnK";
    let root = tmp("opencode");
    put(
        &root,
        "claude-501",
        "-Users-username-projects",
        OC,
        "git -C ~/projects/huba push origin main\n",
    );
    let got = scan_session_inboxes(&root);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(got[0].0, OC, "id phải đọc từ đường dẫn");
}

/// 🔴 07/12 — opencode 2.x ghi scratchpad vào `<TMPDIR>/opencode`; huba nay đặt
/// `TMPDIR` RIÊNG theo id phiên (`pipeline::thu_muc_tam_phien`) nên đường dẫn
/// thành `<gốc>/claude-<uid>/<slug>/<id>/opencode/`. Cùng một id trong đường
/// dẫn thì chủ đã rõ — phải đọc y như `<id>/scratchpad/`.
#[test]
fn an_opencode_scratchpad_in_a_session_dir_has_an_inbox_too() {
    const OC: &str = "ses_db05b1ae9ffex0F73q5yCfwuK3";
    let root = tmp("opencode-tmpdir");
    // ĐO 08/12: công cụ Bash của opencode thấy ĐÚNG `$TMPDIR` (huba đặt riêng),
    // nên hòm thư rơi THẲNG vào thư mục phiên — không có tầng `opencode/`.
    let dir = root
        .join("claude-501")
        .join("-Users-username-projects")
        .join(OC);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(RUNIN_INBOX_NAME),
        "git -C ~/projects/huba push origin main\n",
    )
    .unwrap();
    let got = scan_session_inboxes(&root);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(got[0].0, OC, "id phải đọc từ đường dẫn");

    // ĐỐI CHỨNG NGƯỢC: thư mục DÙNG CHUNG (không có id phiên ở trên) vẫn phải
    // vô hình — đó đúng là ca trước bản vá, và là lý do không dám chạy.
    let root2 = tmp("opencode-shared");
    let d2 = root2.join("claude-501").join("slug").join("opencode");
    fs::create_dir_all(&d2).unwrap();
    fs::write(d2.join(RUNIN_INBOX_NAME), "x\n").unwrap();
    assert!(
        scan_session_inboxes(&root2).is_empty(),
        "{:#?}",
        scan_session_inboxes(&root2)
    );
}

/// 🔴 Thư mục KHÔNG mang hình dạng uuid thì bỏ qua.
///
/// Nhận bừa là dán kết quả vào một phiên không tồn tại — và cái thư mục ấy có
/// thể do bất cứ thứ gì tạo ra dưới `/private/tmp`.
#[test]
fn a_directory_that_is_not_a_uuid_is_ignored() {
    let root = tmp("notuuid");
    for bad in ["scratch", "12345678", "not-a-uuid", ".."] {
        put(&root, "claude-501", "slug", bad, "rm -rf ~\n");
    }
    assert!(
        scan_session_inboxes(&root).is_empty(),
        "{:#?}",
        scan_session_inboxes(&root)
    );
}

/// Chỉ đi vào thư mục `claude-*` — không duyệt cả `/private/tmp`.
#[test]
fn only_claude_owned_directories_are_walked() {
    let root = tmp("scope");
    put(&root, "somebody-else", "slug", SID, "rm -rf ~\n");
    assert!(scan_session_inboxes(&root).is_empty());
    put(&root, "claude-501", "slug", SID, "ls\n");
    assert_eq!(scan_session_inboxes(&root).len(), 1);
}

/// Windows: gốc của Claude Code là `%TEMP%\claude` (không uid). Nhận đúng tên ấy — và CHỈ tên ấy:
/// `claudeX`/`my-claude` vẫn bị bỏ (đối chứng ngược).
#[test]
fn the_windows_shaped_root_without_uid_is_walked_too() {
    let root = tmp("win-shape");
    put(&root, "claudeX", "slug", SID, "rm -rf ~\n");
    put(&root, "my-claude", "slug", SID, "rm -rf ~\n");
    assert!(scan_session_inboxes(&root).is_empty());
    put(&root, "claude", "slug", SID, "git status\n");
    let got = scan_session_inboxes(&root);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(got[0].1, "git status");
}

/// Dòng đầu KHÔNG rỗng là lệnh; phần còn lại là ghi chú của phiên.
///
/// Lấy dòng đầu chứ không nối cả tệp: nối là tự dựng lại đúng phép đoán vừa bỏ.
#[test]
fn the_first_non_empty_line_is_the_command() {
    let root = tmp("firstline");
    put(
        &root,
        "claude-501",
        "slug",
        SID,
        "\n\n   \nls ~/projects\nghi chú: chạy hộ tôi rồi dán kết quả về\n",
    );
    let got = scan_session_inboxes(&root);
    assert_eq!(got[0].1, "ls ~/projects", "{got:#?}");
}

/// Tệp rỗng (hoặc toàn dòng trắng) không sinh ra lệnh nào.
#[test]
fn an_empty_file_asks_for_nothing() {
    let root = tmp("empty");
    put(&root, "claude-501", "slug", SID, "\n   \n\n");
    assert!(scan_session_inboxes(&root).is_empty());
}

/// Nhiều phiên thì mỗi phiên một lệnh, và id không lẫn sang nhau.
#[test]
fn two_sessions_keep_their_own_ids() {
    let root = tmp("two");
    let other = "98068e79-509c-4af6-99c1-aaa19a783230";
    put(&root, "claude-501", "slug-a", SID, "ls a\n");
    put(&root, "claude-501", "slug-b", other, "ls b\n");
    let mut got = scan_session_inboxes(&root);
    got.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(got.len(), 2, "{got:#?}");
    assert_eq!((got[0].0.as_str(), got[0].1.as_str()), (SID, "ls a"));
    assert_eq!((got[1].0.as_str(), got[1].1.as_str()), (other, "ls b"));
}

/// 🔴 CLI mới (đo 04/12) dựng scratchpad thành `…/claude-1000/s/<12 số>/scratchpad`
/// — số KHÔNG phải id phiên, nên đường dẫn không còn tự khai chủ. Hòm thư nằm
/// trong đó từng **vô hình**: 4 tệp `huba-run.txt` (03–05/12, có lệnh `git push`
/// của dwork) nằm im, huba chạy bình thường và không một dòng nào nói "có thư".
///
/// Luật cũ vẫn giữ: chủ phải CHỨNG MINH được, không đoán. Có cửa giải ⟹ đọc;
/// không có ⟹ bỏ qua (không bịa id để dán kết quả vào một phiên không tồn tại).
#[test]
fn a_numbered_scratchpad_is_read_only_when_its_owner_is_known() {
    let root = tmp("so-shape");
    let scratch = root
        .join("claude-1000")
        .join("s")
        .join("272610773441")
        .join("scratchpad");
    fs::create_dir_all(&scratch).unwrap();
    fs::write(
        scratch.join(RUNIN_INBOX_NAME),
        "git -C ~/projects/huba push origin main\n",
    )
    .unwrap();

    assert!(
        scan_session_inboxes(&root).is_empty(),
        "không có cửa giải chủ ⟹ KHÔNG được đoán id"
    );
    let want = fs::canonicalize(&scratch).unwrap();
    let got = scan_session_inboxes_with(&root, &|p| {
        (fs::canonicalize(p).ok().as_ref() == Some(&want)).then(|| SID.to_string())
    });
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(
        got[0].0, SID,
        "id phải do cửa giải trả, không đọc từ tên thư mục"
    );
    assert_eq!(got[0].1, "git -C ~/projects/huba push origin main");
}

/// Chủ của scratchpad số chỉ có MỘT chỗ khai: bản ghi `environment` trong
/// transcript (`attachment.snapshot.scratchpadDirectory`). Đây là phép thử của
/// chính cửa giải — sai chỗ này là dán kết quả vào nhầm phiên.
#[test]
fn the_owner_of_a_numbered_scratchpad_comes_from_the_environment_record() {
    let home = tmp("so-owner");
    let proj = home
        .join(".claude")
        .join("projects")
        .join("-mnt-data-projects");
    fs::create_dir_all(&proj).unwrap();
    let scratch = Path::new("/mnt/data/tmp/claude-1000/s/272610773441/scratchpad");
    let dong = format!(
        "{{\"type\":\"attachment\",\"attachment\":{{\"type\":\"environment\",\"snapshot\":\
         {{\"workingDirectory\":\"/mnt/data/projects\",\"scratchpadDirectory\":\"{}\"}}}}}}\n",
        scratch.display()
    );
    fs::write(
        proj.join(format!("{SID}.jsonl")),
        format!("{{\"type\":\"summary\"}}\n{dong}"),
    )
    .unwrap();
    // Phiên khác cùng thư mục: KHÔNG được nhận.
    let other = "98068e79-509c-4af6-99c1-aaa19a783230";
    fs::write(
        proj.join(format!("{other}.jsonl")),
        "{\"type\":\"summary\"}\n",
    )
    .unwrap();

    assert_eq!(
        session_owning_scratchpad(&[home.join(".claude")], scratch).as_deref(),
        Some(SID),
        "chủ phải là phiên có chính đường dẫn ấy trong bản ghi environment"
    );
    // Đối chứng ngược: một số khác không khớp bản ghi nào ⟹ None, không đoán.
    assert!(session_owning_scratchpad(
        &[home.join(".claude")],
        Path::new("/mnt/data/tmp/claude-1000/s/999999999999/scratchpad")
    )
    .is_none());
}

/// Gốc không tồn tại thì trả rỗng, không hoảng.
#[test]
fn a_missing_root_is_not_a_crash() {
    assert!(scan_session_inboxes(Path::new("/khong-co-thu-muc-nay-dau")).is_empty());
}
