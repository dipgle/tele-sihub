//! Config loading + validation.
//!
//! Secrets NEVER live in the config file — only the NAME of the env var that
//! holds them (`confirm.bot_token_env`, `confirm.chat_id_env`). Charter DoD #8.
//!
//! `#[serde(default)]` on every struct reproduces the prototype's deep-merge:
//! a key absent from huba.config.json falls back to the default, and sibling
//! keys inside a partially-specified table keep theirs.

use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// `TIERS` and `ALWAYS_HUMAN_ACTIONS` lived here until 2026-08-08. They were the
// vocabulary of `policy.rs` — how much the robot could do unattended, and the
// five things it could never do at any tier. With no robot deciding anything,
// there is no tier to set: huba does exactly what the owner typed, and the wall
// that matters now is `sessions::DENIED_TOOLS`, which is enforced on the CLI
// call itself rather than described in a config file.

/// Tự đóng sổ khi ngữ cảnh đầy.
///
/// Hà chốt bật 2026-08-10, kèm điều kiện: *"phải đảm bảo đã chạy hết chỗ dở"*.
/// Đó là ràng buộc quan trọng hơn cái ngưỡng — cắt ngang một phiên đang làm là
/// mất đúng thứ nó đang làm.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AutoHandoverCfg {
    pub enabled: bool,
    /// Ngưỡng ngữ cảnh (%) để bắt đầu nghĩ tới việc đóng sổ. Mặc định 60 (Quang 12/11 «xuống 60%»):
    /// đây là giá trị mà `huba init` ghi cho MÁY MỚI — gói cài không mang `huba.config.json`, nên con số
    /// trong tệp của repo không đi theo gói. Phiên tự chuyển sớm hơn ở 50 % nhờ hook `nhac-chuyen-phien.py`;
    /// mốc này là lưới đỡ khi phiên không tự chuyển.
    pub at_percent: u8,
    /// Phải đứng yên bao lâu mới coi là "đã chạy hết chỗ dở".
    ///
    /// Chỉ nhìn màn hình là chưa đủ: giữa hai lệnh, màn cũng không có đồng hồ
    /// trong tích tắc. Đòi thêm nhật ký im lặng đủ lâu thì mới chắc.
    pub idle_sec: u64,
    /// 🔴 Hết hạn mức thì TỰ chuyển tài khoản — Hà 2026-09-01: *"Tại sao acc bị
    /// limit không tự chuyển mà bắt tôi gõ lệnh"*.
    ///
    /// Cờ RIÊNG, không nằm dưới `enabled`, vì hai nhánh trả lời hai câu khác
    /// nhau: `enabled` gác việc đóng sổ khi **ngữ cảnh đầy** (huba cắt ngang một
    /// phiên đang sống), còn cờ này gác việc chuyển tài khoản khi phiên **đã
    /// chết đứng** — không còn gì để cắt ngang. Gộp làm một thì tắt cái nọ là
    /// tắt luôn cái kia mà không ai cố ý.
    pub on_limit: bool,
    /// Đồng hồ mở lại còn dưới chừng này PHÚT thì CHỜ, đừng đốt một cửa sổ.
    ///
    /// Hạn mức 5 giờ hay tự mở lại sau ít phút; thay cửa sổ lúc ấy là mất phiên
    /// cũ để đổi lấy vài phút. Mốc còn hơn 24 giờ thì CLI in NGÀY (`resets Sep 1
    /// at 1pm`), không đọc ra phút nào, và đó đúng là ca phải chuyển. ⚠ Hạn mức
    /// tuần KHÔNG phải lúc nào cũng in ngày: còn ≤ 24 giờ thì nó in đồng hồ y như
    /// hạn mức 5 giờ — xem [`crate::pipeline::read_reset`].
    pub on_limit_wait_min: u64,
}

impl Default for AutoHandoverCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            at_percent: 60,
            idle_sec: 120,
            on_limit: true,
            on_limit_wait_min: 30,
        }
    }
}

/// Tự chạy hộ lệnh mà một phiên ĐANG ĐỨNG CHỜ nhờ chủ máy chạy.
///
/// 🔴 Hà 2026-08-23: *"luồng kiểm tra phiên dừng lại chờ sẽ quét nội dung trả về
/// có lệnh cần tôi chạy thì sẽ chạy luôn lệnh đó, kết quả chạy được sẽ gửi vào
/// hàng chờ của phiên đó luôn"*.
///
/// Đây là cái nút `▶️` tự bấm. Và chính vì thế nó phải có một cổng KHÁC với
/// cổng của cái nút: `keys::commands_in_report` trả lời *"đây có phải một lệnh
/// không"* — đủ để BÀY một cái nút, vì còn một ngón tay người quyết định. Bỏ
/// ngón tay ấy đi thì câu phải trả lời là *"lệnh này chạy được khi KHÔNG AI
/// NHÌN không"*, và không bộ nhận-dạng-hình-dạng nào trả lời được câu đó.
///
/// Bằng chứng có sẵn trong chính tệp này: 13/08 một bộ gác từ chối
/// `git filter-branch` rồi in ra câu giải thích CHỨA lệnh ấy; huba thấy hình
/// dạng một lệnh và bày nút `▶ git filter-branch --force`. Cái nút ấy còn cần
/// người bấm. Bản tự chạy thì không.
///
/// 🔴 ĐỔI NGUỒN 2026-08-24, sau khi Hà hỏi *"Tại sao lại cần allow làm gì
/// vậy?"* rồi chốt *"Chỉ dấu, bỏ allow"*.
///
/// Bản đầu có một danh sách cho phép, và nó cần thiết vì `auto_run` **đoán**
/// theo hình dạng — nên phải tự chặn lại thứ chính nó đoán bừa. Nay nguồn khác
/// hẳn: chỉ chạy dòng phiên **CỐ Ý đánh dấu** bằng `keys::RUN_MARK`
/// (`#huba-run` chiếm trọn một dòng, ngay trên dòng lệnh). Hết đoán thì hết thứ
/// để chặn.
///
/// ⚠ Cái dấu nói *"mô hình cố ý bảo chạy"*, KHÔNG nói *"chủ máy cho phép"*. Hà
/// biết rủi ro ấy và chọn thế; đừng lặng lẽ dựng lại một danh sách ở đây.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AutoRunCfg {
    pub enabled: bool,
}

impl Default for AutoRunCfg {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Tự bấm Enter khi chữ đứng ổn định trong ô nhập của một phiên bất kỳ — bù
/// cho những nguồn không đi qua `do script`/`cgkeys` của huba (ví dụ
/// `SendMessage` giữa hai phiên Claude Code), nên chưa từng chạm safety-net
/// gõ-xong-kiểm-lại của `keys::type_and_send`. Xem
/// [`crate::pipeline::auto_unstick_box`].
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AutoUnstickCfg {
    pub enabled: bool,
}

impl Default for AutoUnstickCfg {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Xác nhận lần hai qua Telegram cho những lệnh KHÔNG lùi lại được.
///
/// Hà 2026-08-10: *"riêng một số lệnh dừng hoặc tắt phiên cần có xác thực qua
/// tele"*. Đây không phải kênh hộp thư quay lại — nó không đọc gì, không tạo
/// việc, không tiêu hạn mức. Nó chỉ hỏi đúng một câu và chờ một cái bấm.
///
/// Vì sao là kênh KHÁC: nút "Dừng" nằm ngay trên danh sách phiên, một ngón tay
/// chạm nhầm là mất tiến trình đang chạy. Hỏi lại trên cùng cái điện thoại ấy
/// chỉ chặn được tay nhầm; hỏi qua Telegram còn chặn được cả trường hợp mất
/// máy — người cầm điện thoại vẫn phải mở được hòm Telegram của chủ.
///
/// Theo luật §4: ở đây chỉ có TÊN biến môi trường, không bao giờ có giá trị.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ConfirmCfg {
    /// Tắt thì lệnh huỷ chạy thẳng như trước. Bật mà thiếu khoá thì huba TỪ
    /// CHỐI lệnh chứ không lặng lẽ bỏ qua chốt chặn — xem `confirm.rs`.
    pub enabled: bool,
    pub bot_token_env: String,
    pub chat_id_env: String,
    /// Chờ bấm nút bao lâu rồi coi như không đồng ý.
    pub timeout_sec: u64,
    /// Tin huba gửi sang Telegram sống bao lâu rồi tự xoá. `0` = không xoá.
    ///
    /// Hà 2026-08-12: *"đã có cơ chế tự xóa tin nhắn cũ hơn 1.5 ngày chưa"* —
    /// chưa, không chỗ nào. Mặc định **36 giờ** đúng bằng con số ấy.
    ///
    /// 🔴 Trần CỨNG của Telegram là **48 giờ**: quá đó bot không xoá được tin
    /// của chính nó nữa, vĩnh viễn. Nên con số này phải nằm dưới 48 một khoảng
    /// đủ cho một lần huba nằm im (mất mạng, máy ngủ) mà vẫn kịp quay lại xoá.
    /// Đặt 47 là tự dựng một cái bẫy: huba tỉnh dậy sau một giấc là cả loạt tin
    /// rơi ra ngoài cửa.
    #[serde(default = "default_delete_after_hours")]
    pub delete_after_hours: u64,
}

fn default_delete_after_hours() -> u64 {
    36
}

impl Default for ConfirmCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            bot_token_env: "HUB_TELEGRAM_BOT_TOKEN".to_string(),
            chat_id_env: "HUB_TELEGRAM_CHAT_ID".to_string(),
            timeout_sec: 90,
            delete_after_hours: default_delete_after_hours(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct CallCfg {
    /// Ceiling for ONE `claude` call huba makes on the owner's behalf, and a
    /// floor under the measured per-call estimate (`sessions::fork_call`).
    ///
    /// Was `triage.max_budget_usd`, the guard on a robot classifying an inbox.
    /// The inbox is gone; what is left are calls a person pressed a button for,
    /// so this is not a spending policy — it is a stop on one call running away.
    #[serde(default = "default_call_budget")]
    pub max_budget_usd: f64,
    /// Wall-clock stop for the same call.
    #[serde(default = "default_call_timeout")]
    pub timeout_sec: u64,
}

impl Default for CallCfg {
    fn default() -> Self {
        Self {
            max_budget_usd: default_call_budget(),
            timeout_sec: default_call_timeout(),
        }
    }
}

pub fn default_call_budget() -> f64 {
    0.5
}

pub fn default_call_timeout() -> u64 {
    240
}

// 🔴 ĐÃ BỎ `Tfl5Cfg`, `Adapters` và `Trust`, 2026-08-14, cùng lượt gỡ tfl5 theo
// lời Hà: *"tạm thời không dùng tfl5 để xem cứ xóa hết đi"*.
//
// `adapters.tfl5` khai một KÊNH không còn tồn tại: máy chủ, phòng, hai tên biến
// môi trường, trần thời gian chờ tiếng vọng. Kênh đi rồi thì mọi ô ấy chỉ còn là
// chỗ để gõ vào cho vui.
//
// `trust` thì đáng nói kỹ hơn, vì nó nghe như một cái cổng bảo mật:
//
// * `trusted_sources` **chưa bao giờ được đọc** — khai trong cấu hình, đặt trong
//   test, không một chỗ nào hỏi tới nó. Một hàng rào không ai đi qua.
// * `tfl5_user_tids` là cổng THẬT của phòng chat, nhưng sau khi phòng đóng thì
//   `pipeline` phải tự bịa ra người gõ để đi qua chính nó: lấy `first()` của
//   danh sách rồi đem so với danh sách ấy. Một cổng cấu tạo sao cho không bao
//   giờ từ chối được — trừ đúng một trường hợp: danh sách RỖNG, và khi ấy nó từ
//   chối **mọi** mệnh lệnh, im lặng, chỉ để lại một dòng `command_from_non_owner`
//   trong nhật ký. Tức là gỡ tfl5 khỏi `huba.config.json` mà giữ cổng này lại thì
//   Telegram câm hẳn, không ai hiểu vì sao.
//
// Cổng người thật nay ở đúng chỗ nó thuộc về — KÊNH: `telegram.rs` chỉ nhận tin
// từ `chat_id` của chủ máy (`telegram.rs:1326` cho chữ, `:1731` cho nút), khoá
// lấy từ `huba.env`. Xem `verbs::parse_command` để biết vì sao bộ phân tích lệnh
// không còn nhận tham số "ai đang gõ".

/// One project, registered under its FOLDER NAME — which is also the name
/// `/project` and `/new` accept.
///
/// It used to carry `repos` (the GitHub repositories that routed mail to this
/// project) and `tier` (how much the robot could answer on its own). Both were
/// answers to questions the inbox asked. A project is now just a folder huba can
/// open a session in, so the only thing left worth storing is a note for a
/// person — and even that, huba never reads.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ProjectCfg {
    /// Free note for humans; huba never reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct NotifyCfg {
    pub file: PathBuf,
    pub macos_notification: bool,
}

impl Default for NotifyCfg {
    fn default() -> Self {
        Self {
            file: PathBuf::from("logs/notify.log"),
            macos_notification: true,
        }
    }
}

/// Giờ YÊN: máy KHÔNG tự gửi tin Telegram trong khung này — xem `quiet.rs`.
///
/// Hà 12/12: *"cấu hình không gửi từ 22h tới 7h"*. Mỗi chuỗi là `HH:MM` theo
/// giờ địa phương; chuỗi rỗng (hoặc sai) = tắt. Khung QUA ĐÊM (`22:00`→`07:00`)
/// là trường hợp thật, không phải ngoại lệ — hàm tính xử đúng.
///
/// 🔴 Tin TRẢ LỜI LỆNH của chủ máy KHÔNG bị giữ: anh gõ lúc 23 giờ thì anh đang
/// thức và đang chờ câu trả lời. Chỉ tin máy TỰ NÓI (vừa xong · vừa tắt · bàn
/// giao · đóng hộ · mở cửa sổ mồ côi) đi qua cửa này.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct QuietCfg {
    pub tu: String,
    pub den: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub db: PathBuf,
    pub log_file: PathBuf,
    /// Empty = derive from the huba directory (`<workspace>/AI/huba` → workspace).
    #[serde(skip_serializing_if = "is_empty_path")]
    pub workspace_root: PathBuf,
    /// Folders under `workspace_root` that hold projects, searched in order.
    /// `""` means the workspace root itself, and it comes first: the root is
    /// the base, `AI/` is just one folder in it.
    #[serde(default = "default_project_roots")]
    pub project_roots: Vec<String>,
    pub poll_interval_sec: u64,
    /// Ceiling + timeout for ONE `claude` call the owner asked for.
    ///
    /// Everything else that used to live here — `max_triage_per_cycle`,
    /// `coalesce_hours`, `daily_budget_usd`, the per-source ceilings, `act`,
    /// `autonomy`, `routing`, `leak_patterns`, `web` — belonged to the inbox and
    /// went with it on 2026-08-08. An unknown key in an existing file is ignored
    /// by serde, so an old `huba.config.json` still loads; the next save drops it.
    pub call: CallCfg,
    /// Tự đóng sổ khi ngữ cảnh đầy — xem [`AutoHandoverCfg`].
    pub auto_handover: AutoHandoverCfg,
    pub auto_run: AutoRunCfg,
    #[serde(default)]
    pub auto_unstick: AutoUnstickCfg,
    /// Xác nhận lần hai cho lệnh không lùi lại được — xem [`ConfirmCfg`].
    #[serde(default)]
    pub confirm: ConfirmCfg,
    /// THE project registry, keyed by folder name under `project_roots`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<String, ProjectCfg>,
    pub notify: NotifyCfg,
    /// Giờ yên — xem [`QuietCfg`]. Thiếu trong config cũ ⟹ TẮT.
    #[serde(default)]
    pub quiet_hours: QuietCfg,
    /// The `claude` executable used to LIST sessions (`sessions.rs`).
    #[serde(default = "default_claude_cli")]
    pub claude_cli: String,
    /// The `opencode` executable used by accounts whose `cli` is `opencode`.
    ///
    /// A path, not a bare name: `hubad` runs under launchd, whose PATH is the
    /// short system one — `~/.opencode/bin` is not in it. `$HOME/...` is
    /// expanded by the shell that runs the launch line.
    #[serde(default = "default_opencode_cli")]
    pub opencode_cli: String,
    /// Accounts to enumerate. Empty = just the ambient account, which is the
    /// only thing true on a fresh machine; this Mac has three, declared in
    /// `huba.config.json`. Mechanism, not policy — the code must not know a
    /// particular person's setup.
    #[serde(default)]
    pub claude_accounts: Vec<ClaudeAccountCfg>,
    /// Where `projects/<slug>/<session>.jsonl` lives. Empty = `~/.claude`.
    /// One root covers every account while their `projects` dirs are symlinked
    /// together (true here since 2026-08-06).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub claude_transcript_root: String,
    /// `/new` mở một CỬA SỔ Terminal thật (mặc định), thay vì phiên `--bg`.
    ///
    /// Mặc định BẬT vì phiên có cửa sổ mới là thứ chủ máy tự tạo khi ngồi trước
    /// máy — và chỉ trên đó thì màn sống, `/btw`, dòng "đang làm gì" mới chạy.
    /// Tắt cờ này ⟹ quay về `--bg`: không cửa sổ, nhưng sống sót khi đóng
    /// Terminal, và không cần quyền Automation.
    #[serde(default = "default_true")]
    pub new_in_terminal: bool,

    /// MÁY tin gốc workspace — một lời khai cho MỌI tài khoản / mọi CLI.
    ///
    /// Quang 17/11: *"nó phải là chung trên cả máy tính"* · *"cần cấu hình chung
    /// chứ sao mỗi acc một kiểu"* · *"chỉnh cho xong đi"*. Bật ⟹ trước MỖI lượt mở
    /// phiên, huba ghi «đã tin `workspace_root`» xuống sổ của tài khoản sắp mở
    /// (`accounts::tin_thu_muc`) — hộp «Do you trust this folder» không còn chặn
    /// một màn không ai ngồi. Tắt ⟹ không ghi, log `dir_trust_off` mỗi lượt mở.
    /// Tường quyền của phiên huba mở (`--disallowedTools`) không đổi.
    #[serde(default = "default_true")]
    pub tin_goc_workspace: bool,

    /// Cửa sổ Terminal mà phiên CLI trong đó ĐÃ CHẾT (chỉ còn shell ở dấu nhắc) — huba TỰ ĐÓNG
    /// sau bấy nhiêu phút đứng im. `0` = chỉ báo một lần, không đóng (luật cũ 03/09).
    ///
    /// Quang 03/12: *«tại sao rất nhiều cửa sổ terminal còn nguyên khi đã đóng phiên tự động»* ·
    /// *«sau vài ngày lại còn phải đóng bằng tay»* — chọn «tự đóng sau N phút». Đồng hồ đặt lại mỗi
    /// khi chữ trên màn cửa sổ ấy ĐỔI (có người đang dùng nó). Xem `pipeline::orphan_windows_tick`.
    #[serde(default = "default_orphan_auto_close_min")]
    pub orphan_auto_close_min: u64,

    /// Chuyển phiên qua `acc-mo-vai.sh` (khai bằng `huba ke-nhiem`) ⟹ huba TỰ ĐÓNG phiên CŨ khi phiên
    /// kế nhiệm đã chạy và phiên cũ rảnh. `false` = không đóng (phiên kế nhiệm tự lo như luật cũ).
    ///
    /// Quang 03/12 chọn «huba tự đóng phiên cũ»: đo cùng ngày, sdvi và ido-pm mỗi dự án còn HAI phiên
    /// sống — phiên cũ bị bỏ lại 9–15 ngày. Xem `pipeline::ke_nhiem_tick`.
    #[serde(default = "default_true")]
    pub ke_nhiem_dong_phien_cu: bool,

    /// `host` → TÊN biến môi trường giữ mật khẩu `sudo` cho host ấy.
    ///
    /// Khoá `""` là **máy này**; các khoá còn lại khớp với host trong lệnh `ssh`.
    /// Bảng rỗng, hoặc host không có trong bảng ⟹ tính năng TẮT cho host ấy.
    ///
    /// 🔴 BẢNG chứ không phải MỘT khoá — Hà 2026-08-26 đặt tên
    /// `HUB_VPS_A_SUDO_PASSWORD`, và chính cái tên ấy lộ ra rằng mật khẩu sudo
    /// thuộc về **từng máy**, không phải một giá trị dùng chung. Bản đầu của tôi
    /// khai một `String` duy nhất; nó đúng cho tới lúc có `vps-b`.
    ///
    /// 🔴 Hà 2026-08-25: *"trường hợp chạy ssh xong có yc mật khẩu thì với lệnh
    /// chạy từ tele sẽ làm thế nào?"* → *"ừ làm đi, tôi sẽ tự thêm vào huba.env"*.
    ///
    /// Đo được cái đang xảy ra: `hubad` chạy với tty `??`, và một tiến trình
    /// không có terminal điều khiển thì mở `/dev/tty` ra `Errno 6`. Mà `/dev/tty`
    /// đúng là chỗ `sudo` mở để hỏi. Nên nút ▶️ gặp `sudo` là **hỏng ngay** —
    /// tin tốt (không treo câm), nhưng vẫn là một việc không làm được từ xa,
    /// tức một lỗ hổng của cây cầu theo đúng phép thử một câu của huba.
    ///
    /// `sudo -S` đọc mật khẩu từ **stdin**, không cần tty — và `exec::RunOpts`
    /// đã có sẵn đường bơm stdin. Nên chỗ này chỉ giữ TÊN khoá; giá trị nằm
    /// trong `huba.env` (chmod 600), đúng luật 4.
    ///
    /// ⚠ Giá trị KHÔNG BAO GIỜ đi vào dòng lệnh. huba hiện dòng lệnh ra
    /// Telegram, đặt nó làm nhãn nút và ghi vào sổ (`remember_quick`) — mật khẩu
    /// trong `argv` là mật khẩu đi ra kèm cả cách dùng. Xem [`with_sudo_stdin`].
    #[serde(default)]
    pub sudo_password_env: BTreeMap<String, String>,

    /// Gim câu `👁 Đang theo …` lên đỉnh buồng chat Telegram.
    ///
    /// 🔴 Hà 2026-08-25: *"bật gim tin nhắn thông tin phiên đang đứng trước đi"*
    /// — nên mặc định BẬT, khác với `sudo_password_env` (mặc định tắt vì nó mở
    /// một đường chạy `sudo` từ xa).
    ///
    /// Luôn đúng MỘT tin được gim: gỡ cái cũ rồi mới gim cái mới. Buồng chat
    /// cuộn rất nhanh trên điện thoại, nên đỉnh buồng là chỗ duy nhất luôn thấy
    /// được câu trả lời cho *"tôi đang đứng ở phiên nào"*.
    #[serde(default = "default_true")]
    pub pin_following: bool,

    /// Làm mới tin ghim sau bao nhiêu giờ, KỂ CẢ khi buồng chat không đặt đồng hồ
    /// tự xoá. `0` = tắt (chỉ làm mới theo đồng hồ của buồng).
    ///
    /// 🔴 Hà 2026-12-11: *"trên tele mới cần chứ ở máy thì giải quyết được gì"* ·
    /// *"ko có tele thì cần gì huba nữa"*. Tin ghim bị chủ máy xoá (hoặc xoá lịch
    /// sử) thì Bot API KHÔNG báo cho bot, `getChat` vẫn trả tin cũ ⟹ không có sự
    /// kiện nào để dựng lại (đo 16/10). Cách DUY NHẤT để nó tự hiện lại TRÊN
    /// TELEGRAM là định kỳ gửi tin ghim MỚI (im lặng) rồi xoá tin cũ — buồng chat
    /// không mọc thêm dòng, mà mất ghim thì tự có lại trong `pin_renew_hours`.
    #[serde(default = "default_pin_renew_hours")]
    pub pin_renew_hours: u64,

    #[serde(skip)]
    pub config_file: PathBuf,
    #[serde(skip)]
    pub hub_home: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            db: PathBuf::from("data/huba.sqlite"),
            log_file: PathBuf::from("logs/huba.log"),
            workspace_root: PathBuf::new(),
            project_roots: default_project_roots(), // filled in by load(): <hub_home>/../..
            poll_interval_sec: 120,
            call: CallCfg::default(),
            auto_handover: AutoHandoverCfg::default(),
            auto_run: AutoRunCfg::default(),
            auto_unstick: AutoUnstickCfg::default(),
            confirm: ConfirmCfg::default(),
            projects: BTreeMap::new(),
            notify: NotifyCfg::default(),
            quiet_hours: QuietCfg::default(),
            claude_cli: default_claude_cli(),
            opencode_cli: default_opencode_cli(),
            claude_accounts: vec![],
            claude_transcript_root: String::new(),
            new_in_terminal: true,
            tin_goc_workspace: true,
            orphan_auto_close_min: default_orphan_auto_close_min(),
            ke_nhiem_dong_phien_cu: true,
            // Rỗng = TẮT. Mặc định phải là tắt: bật một đường chạy `sudo` từ xa
            // là chuyện chủ máy phải cố ý khai, không phải thứ mọc sẵn.
            sudo_password_env: BTreeMap::new(),
            pin_following: true,
            pin_renew_hours: default_pin_renew_hours(),
            config_file: PathBuf::new(),
            hub_home: PathBuf::new(),
        }
    }
}

/// Thư mục nhà của chủ máy — `HOME`, rồi `USERPROFILE`.
///
/// 🔴 Windows KHÔNG đặt `HOME` (chỉ Git Bash/MSYS tự đặt); thư mục nhà ở đó là
/// `USERPROFILE`. Trước 30/09 huba đọc thẳng `HOME` ở sáu chỗ — trên Windows cả
/// sáu rơi về đường TƯƠNG ĐỐI (`.claude`, `.claude.json`): danh sách phiên rỗng,
/// sổ hạn mức "chưa đăng nhập", mà không một dòng lỗi nào. MỘT chỗ hỏi, để chỗ
/// thứ bảy không quên.
pub fn home_dir() -> Option<PathBuf> {
    home_from(env::var_os("HOME"), env::var_os("USERPROFILE"))
}

/// Phần thuần của [`home_dir`] — bài kiểm khỏi phải sửa biến môi trường của
/// cả tiến trình (các bài chạy song song thì sửa biến chung là tự bắn nhau).
pub fn home_from(
    home: Option<std::ffi::OsString>,
    userprofile: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    home.filter(|h| !h.is_empty())
        .or(userprofile.filter(|h| !h.is_empty()))
        .map(PathBuf::from)
}

pub fn expand_home(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    // `~\` cho đường dẫn chủ máy gõ trên Windows (`~\.claude-acc2`).
    if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    p.to_path_buf()
}

fn absolutize(p: &Path, base: &Path) -> PathBuf {
    let e = expand_home(p);
    if e.is_absolute() {
        e
    } else {
        base.join(e)
    }
}

/// Walk up from `start` looking for huba.config.json; the huba directory is
/// wherever that file lives (falls back to `start`).
pub fn find_hub_home(start: &Path) -> PathBuf {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join("huba.config.json").is_file() {
            return dir.to_path_buf();
        }
        cur = dir.parent();
    }
    start.to_path_buf()
}

/// Throws on invalid config — a huba that starts with a broken policy is worse
/// than one that refuses to start.
pub fn validate(cfg: &Config) -> Result<()> {
    let mut problems: Vec<String> = vec![];
    if cfg.poll_interval_sec < 10 {
        problems.push("poll_interval_sec must be >= 10".into());
    }
    // A per-call ceiling of 0 does not mean "unlimited" to the CLI — it means
    // the call dies immediately and is still billed for what it loaded.
    if cfg.call.max_budget_usd <= 0.0 {
        problems.push("call.max_budget_usd must be > 0".into());
    }
    if cfg.call.timeout_sec < 10 {
        problems.push("call.timeout_sec must be >= 10".into());
    }
    if cfg.opencode_cli.trim().is_empty() {
        problems.push("opencode_cli must not be empty".into());
    }
    for a in &cfg.claude_accounts {
        if let Some(Value::Object(_)) = &a.opencode_config {
            // ổn
        } else if a.opencode_config.is_some() {
            problems.push(format!(
                "tài khoản `{}`: opencode_config phải là một object JSON",
                a.name
            ));
        }
        if a.is_opencode() {
            if let Some(m) = a.model.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
                if !m.contains('/') {
                    problems.push(format!(
                        "tài khoản `{}`: model `{m}` phải có dạng `provider/model` cho opencode",
                        a.name
                    ));
                }
            }
        }
    }
    // 🔴 Hai luật của phòng chat tfl5 (`app_tid` phải có, `trust.tfl5_user_tids`
    // không được rỗng) đã đi theo cái kênh, 2026-08-14. Cổng của Telegram không
    // kiểm được ở đây: khoá của nó là BÍ MẬT (`huba.env`), không phải một trường
    // trong tệp cấu hình — `telegram::Inbox::start` tự bỏ qua CÓ LOG khi thiếu
    // khoá, đúng luật #4 (thiếu bí mật là SKIP-WITH-LOG, không phải chết máy).
    if !problems.is_empty() {
        bail!("invalid huba config:\n  - {}", problems.join("\n  - "));
    }
    Ok(())
}

/// Where `huba.config.json` lives when nobody named it: walking up from `cwd`
/// first (unchanged), then from the running binary.
///
/// 🔴 The second leg exists because `huba` is called from OTHER trees —
/// `~/.local/bin/huba` is a symlink into this repo's `target/release/`, and
/// sessions run it from wherever they work. Walking up from `cwd` alone found
/// nothing there, fell back to `Config::default` without a word, and left an
/// empty `data/huba.sqlite` + a stray `logs/huba.log` in six dwork trees
/// (measured 2026-10-01).
pub fn find_config(cwd: &Path, exe: Option<&Path>) -> Option<PathBuf> {
    let up = |start: &Path| {
        start
            .ancestors()
            .map(|d| d.join("huba.config.json"))
            .find(|f| f.is_file())
    };
    up(cwd).or_else(|| exe.and_then(Path::parent).and_then(up))
}

/// Load config: explicit path → `HUB_CONFIG` → [`find_config`]. Missing file =
/// defaults.
pub fn load(explicit: Option<&Path>) -> Result<Config> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let file = match explicit {
        Some(p) => expand_home(p),
        None => match env::var_os("HUB_CONFIG") {
            Some(v) => expand_home(Path::new(&v)),
            None => {
                let exe = env::current_exe().ok().and_then(|e| e.canonicalize().ok());
                find_config(&cwd, exe.as_deref()).unwrap_or_else(|| cwd.join("huba.config.json"))
            }
        },
    };

    let mut cfg: Config = if file.is_file() {
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("cannot read config {}", file.display()))?;
        serde_json::from_str(&text)
            .with_context(|| format!("cannot parse config {}", file.display()))?
    } else {
        crate::logging::warn(
            "config_missing_using_defaults",
            serde_json::json!({ "file": file.display().to_string() }),
        );
        Config::default()
    };

    let home = file.parent().map(|p| p.to_path_buf()).unwrap_or(cwd);
    cfg.config_file = file.clone();
    cfg.hub_home = home.clone();

    // BEFORE validate(): some rules read the environment (a non-loopback
    // web.bind requires a password), and under launchd those values live in
    // huba.env. Validating first made a documented setup crash-loop with
    // exit 70 forever.
    let loaded = load_env_file(&home);
    if !loaded.is_empty() {
        crate::logging::info("hub_env_loaded", serde_json::json!({ "keys": loaded }));
    }
    cfg.db = absolutize(&cfg.db.clone(), &home);
    cfg.log_file = absolutize(&cfg.log_file.clone(), &home);
    cfg.notify.file = absolutize(&cfg.notify.file.clone(), &home);
    cfg.workspace_root = if cfg.workspace_root.as_os_str().is_empty() {
        find_workspace_root(&home, &cfg.project_roots)
    } else {
        absolutize(&cfg.workspace_root.clone(), &home)
    };

    validate(&cfg)?;
    Ok(cfg)
}

/// Gốc workspace: **đi ngược lên tìm**, đừng đếm số bậc.
///
/// 🔴 Dòng cũ là `home.parent().parent()` — hai bậc, gõ cứng đúng hình dạng
/// `<workspace>/AI/huba`. Nó đúng cho tới đúng ngày huba không nằm ở đó nữa, và
/// nó sai **không kêu một tiếng**: `workspace_root` trỏ nhầm ⟹ danh sách dự án
/// rỗng, `/new` mở phiên ở nhầm thư mục, bảng sức khoẻ thôi so được cây mã.
/// Cùng một họ với `runtime.rs` từng so bản cài với `~/Documents/projects` sau
/// khi gốc dời đi (2026-08-12): một con số viết sẵn thay cho một phép đo.
///
/// Hà 2026-08-13: *"chuyển ra ngoài thư mục gốc đi"* — huba rời `AI/huba` sang
/// `<workspace>/huba`. Thay vì sửa `2` thành `1` (đổi một hằng số sai lấy một
/// hằng số sai khác), hỏi thẳng câu cần hỏi: **thư mục nào là gốc?** Gốc là
/// thư mục có chứa các NGĂN KÉO dự án mà cấu hình đã khai (`project_roots`,
/// ở máy này là `["", "AI"]`). Đo được, và đúng cho cả hai chỗ huba từng nằm —
/// tức lần chuyển sau nữa cũng không phải đụng vào dòng nào.
///
/// Không có ngăn kéo nào tên tuổi (`project_roots` chỉ có `""`, ca của người
/// mới kéo repo về) thì lấy thư mục cha — huba nằm thẳng trong chỗ làm việc.
/// Trèo tối đa 4 bậc: không tìm thấy thì dừng, đừng leo tới `/`.
fn find_workspace_root(home: &Path, project_roots: &[String]) -> PathBuf {
    let drawers: Vec<&str> = project_roots
        .iter()
        .map(|r| r.trim().trim_matches('/'))
        .filter(|r| !r.is_empty())
        .collect();
    let fallback = home.parent().unwrap_or(home).to_path_buf();
    if drawers.is_empty() {
        return fallback;
    }
    let mut dir = home;
    for _ in 0..4 {
        let Some(parent) = dir.parent() else { break };
        if drawers.iter().any(|d| parent.join(d).is_dir()) {
            return parent.to_path_buf();
        }
        dir = parent;
    }
    fallback
}

// `&Path` would be the better Rust, but serde's `skip_serializing_if` calls
// this with `&PathBuf` and will not compile against the slice.
#[allow(clippy::ptr_arg)]
fn is_empty_path(p: &PathBuf) -> bool {
    p.as_os_str().is_empty()
}

fn relativize(p: &Path, base: &Path) -> PathBuf {
    p.strip_prefix(base)
        .map(|r| r.to_path_buf())
        .unwrap_or_else(|_| p.to_path_buf())
}

/// Persist a config back to its file. Validates first (a UI must not be able to
/// write a config the binary would then refuse to load), keeps one `.bak`, and
/// writes through a temp file + rename so a crash cannot leave a half file.
pub fn save(cfg: &Config) -> Result<()> {
    validate(cfg)?;

    // Paths inside the huba directory go back as relative, so the file stays
    // portable instead of being rewritten full of absolute paths.
    let mut out = cfg.clone();
    out.db = relativize(&cfg.db, &cfg.hub_home);
    out.log_file = relativize(&cfg.log_file, &cfg.hub_home);
    out.notify.file = relativize(&cfg.notify.file, &cfg.hub_home);
    if cfg.workspace_root
        == cfg
            .hub_home
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or(&cfg.hub_home)
    {
        out.workspace_root = PathBuf::new(); // default: derived from hub_home
    }

    let text = serde_json::to_string_pretty(&out).context("serialize config")? + "\n";
    if cfg.config_file.as_os_str().is_empty() {
        bail!("config has no file path to save to");
    }
    // 🔴 GHI VÀO TỆP THẬT, không vào liên kết mềm (vá 2026-09-29). hubd nạp
    // `~/projects/hub/hub.config.json` — hai lớp liên kết (`hub → huba`,
    // `hub.config.json → huba.config.json`, cả hai dựng 20/08) — trong khi
    // `huba` CLI, `them-tai-khoan.sh` và `acc-mo-vai.sh` đọc `huba.config.json`.
    // `rename` đè lên một liên kết thì THAY CHÍNH LIÊN KẾT bằng một tệp thường:
    // lượt `/set` (hay `/accounts khoa`) đầu tiên sẽ tách hai tệp làm đôi, hubd
    // thấy khoá còn CLI thì không, và không dòng lỗi nào nói ra. Chưa nổ chỉ vì
    // `/set` chạy lần cuối ngày 10/08, trước khi có liên kết.
    // Tệp chưa tồn tại (lần ghi đầu) thì `canonicalize` hỏng ⟹ ghi đúng đường
    // đã khai, như trước.
    let real = std::fs::canonicalize(&cfg.config_file).ok();
    let target = real.as_ref().unwrap_or(&cfg.config_file);
    if target.is_file() {
        std::fs::copy(target, target.with_extension("json.bak"))
            .with_context(|| format!("backup {}", target.display()))?;
    }
    let tmp = target.with_extension("json.tmp");
    std::fs::write(&tmp, text).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, target).with_context(|| format!("rename into {}", target.display()))?;
    Ok(())
}

// ── Cửa GHI cấu hình (GĐ 3 `huba accounts`) ────────────────────────────────
//
// Ba hàm dưới đây từng nằm rải trong `pipeline.rs` (`/set`, `/accounts khoa`).
// GĐ 3 gom về MỘT chỗ vì trang quản lý tài khoản là chủ thể GHI thứ hai, và hai
// bản sao của "đọc tệp → sửa → ghi" là hai chỗ để lệch nhau.

/// Đọc tệp cấu hình ĐANG NẰM TRÊN ĐĨA thành `Value` — bản trên đĩa, không phải
/// bản `cfg` trong bộ nhớ: một lượt sửa không được đè mất thứ ai đó vừa ghi tay.
pub fn read_raw(cfg: &Config) -> Result<serde_json::Value> {
    let path = &cfg.config_file;
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("config file is not valid JSON: {}", path.display()))
}

/// Ghi lại một bản cấu hình đã sửa — MỘT đường cho mọi lượt sửa từ buồng chat
/// (`/set`) và từ trang quản lý tài khoản.
///
/// Đường dẫn suy ra lúc chạy KHÔNG bao giờ lấy từ bản đã sửa: hubd và CLI nạp
/// tệp khác nhau, và một đường dẫn tương đối đi vào tệp là lần ghi sau rơi vào
/// thư mục của tiến trình nào gọi `save`.
pub fn save_edited(cfg: &Config, root: serde_json::Value) -> Result<()> {
    let mut incoming: Config = serde_json::from_value(root)
        .map_err(|e| anyhow::anyhow!("cấu hình sau khi sửa không hợp lệ: {e}"))?;
    incoming.config_file = cfg.config_file.clone();
    incoming.hub_home = cfg.hub_home.clone();
    incoming.db = cfg.db.clone();
    incoming.log_file = cfg.log_file.clone();
    incoming.notify.file = cfg.notify.file.clone();
    save(&incoming)
}

/// MỘT cửa ghi cho `claude_accounts[]`: đọc tệp trên đĩa, cho `f` sửa DANH
/// SÁCH hàng tài khoản, rồi [`save_edited`] (validate + sao lưu + đổi tên tạm).
///
/// ⛔ Không có hàm xoá tài khoản: chủ máy chốt 09/11 — *"xoá = chỉ khoá"*.
/// `f` nhận `&mut Vec` nên về mặt kiểu nó XOÁ ĐƯỢC; đường duy nhất đi qua đây
/// là [`crate::accounts::upsert_account`] và [`crate::accounts::set_locked`],
/// cả hai chỉ thêm/sửa hàng.
pub fn edit_accounts<F>(cfg: &Config, f: F) -> Result<()>
where
    F: FnOnce(&mut Vec<ClaudeAccountCfg>) -> Result<()>,
{
    let root = read_raw(cfg)?;
    let mut incoming: Config = serde_json::from_value(root)
        .map_err(|e| anyhow::anyhow!("cấu hình sau khi sửa không hợp lệ: {e}"))?;
    f(&mut incoming.claude_accounts)?;
    incoming.config_file = cfg.config_file.clone();
    incoming.hub_home = cfg.hub_home.clone();
    incoming.db = cfg.db.clone();
    incoming.log_file = cfg.log_file.clone();
    incoming.notify.file = cfg.notify.file.clone();
    save(&incoming)
}

/// Where a project lives. Most sit under AI/, some (dwork, social, sso-user,
/// uiux, video) sit directly in the workspace root — never hardcode `AI/<name>`.
/// Is this a plausible project NAME, as opposed to a path?
///
/// Load-bearing, not defensive typing. `project` reaches here from the model's
/// structured output (`decision.project`), and `act.rs` feeds the resolved
/// directory to `git worktree add`. Without this, a value like `../../elsewhere`
/// would walk straight out of the workspace and point the act stage at a repo
/// nobody chose. Names are single path segments; anything else is refused.
/// Root first, then `AI/` — see `project_dir`.
/// 30 phút: đủ để chủ máy kịp thấy dòng báo và giữ cửa sổ lại (gõ vào là đồng hồ đặt lại), đủ ngắn để
/// không còn cảnh «sau vài ngày phải đóng bằng tay» (Quang 03/12).
pub fn default_orphan_auto_close_min() -> u64 {
    // 🔴 Hà 12/12: *"Sao vẫn còn rất nhiều cửa sổ terminal không đóng khi đã
    // đóng phiên"*. Bản cũ 30 phút + dò mỗi 5 phút ⟹ cửa sổ nằm lại tới ~35
    // phút. Với tab KHÔNG còn CLI thì 2 phút là đủ (gõ gì vào tab là đồng hồ
    // đếm lại — `bam_man`), và cửa sổ `/terminal` chưa từng chạy CLI không bị
    // đụng (`tung_co_phien`). Muốn giữ lâu hơn: `/set orphan_auto_close_min`.
    2
}

fn default_true() -> bool {
    true
}

/// 2 giờ — xem [`Config::pin_renew_hours`]: mất ghim phía chủ máy thì tự hiện lại
/// trong tối đa 2 giờ, không cần ai gõ gì trên Telegram.
fn default_pin_renew_hours() -> u64 {
    2
}

pub fn default_project_roots() -> Vec<String> {
    vec![String::new(), "AI".into()]
}

pub fn default_claude_cli() -> String {
    "claude".into()
}

pub fn default_opencode_cli() -> String {
    "$HOME/.opencode/bin/opencode".into()
}
/// One Claude CLI account. `config_dir` empty/absent means the AMBIENT account:
/// the CLI selects it by `CLAUDE_CONFIG_DIR` being unset, and setting the
/// variable to the default directory reports "not logged in" — so this is a
/// real distinction, not a formatting choice.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct ClaudeAccountCfg {
    /// Label shown in the UI. Not a credential and not an email address.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_dir: Option<String>,
    /// TỪ chủ máy gõ ở terminal để vào tài khoản này — `claude`, `claude2`,
    /// `claude3`.
    ///
    /// 🔴 Hà 2026-08-15: *"tôi có 3 tài khoản và trên terminal tôi gõ 'claude'
    /// 'claude2' 'claude3' sẽ tương ứng dùng các tài khoản khác nhau"*. Đo trên
    /// máy (`~/.zshrc:51-52`): `alias claude3='CLAUDE_CONFIG_DIR=$HOME/.claude-acc3
    /// claude'` — tức alias giãn ra ĐÚNG thứ huba vẫn tự dựng lấy.
    ///
    /// Vậy vì sao vẫn khai? Vì phép thử CẦU NỐI: ngồi ở máy thì chủ máy gõ
    /// `claude3`, nên cửa sổ huba mở phải mang đúng dòng ấy — anh nhìn vào là
    /// đọc được, và **một nguồn duy nhất** quyết tài khoản. Hôm nay có hai bản
    /// chép: alias trong `.zshrc` và `config_dir` trong `huba.config.json`; hai
    /// bản y hệt nhau cho tới ngày một bên đổi.
    ///
    /// Không khai thì rơi về cách cũ (`CLAUDE_CONFIG_DIR=<dir> claude`) — cùng
    /// kết quả, chỉ khác chỗ đọc. KHÔNG đoán tên alias theo `accN`: đoán tên
    /// một lệnh sắp chạy trên máy người khác là đúng thứ tệp này cấm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    // ── Trường CẤU TRÚC (2026-11-09, `huba accounts`) ────────────────────────
    //
    // Nguồn sự thật của một tài khoản. `launch` ở trên là dòng shell viết tay
    // của thời chưa có trang quản lý; khi nó có mặt thì nó THẮNG (di trú từ từ,
    // xem `accounts::effective_launch`). Tệp cấu hình cũ đọc vào y nguyên vì cả
    // 8 trường đều optional + `skip_serializing_if`.
    //
    // 🔴 Luật 4 vẫn đứng: ở đây chỉ có ĐƯỜNG DẪN và TÊN biến, không giá trị.
    /// Máy chủ API của tài khoản (`ANTHROPIC_BASE_URL`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Tệp env (chmod 600) chứa `KEY=VALUE`; huba chỉ giữ ĐƯỜNG DẪN.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env_file: Option<String>,
    /// TÊN biến giữ khoá trong `env_file` — không phải giá trị.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    /// Đổi tên biến ấy lúc nạp env (cơ chế acc8: `OPENCODE_API_KEY` →
    /// `ANTHROPIC_API_KEY`). Không khai thì nạp nguyên tên.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_as: Option<String>,
    /// `--model` của tài khoản; cũng là `model` trong `settings.json`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// `modelSettings.<model>.effortLevel`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// CLI của tài khoản: `claude` (mặc định) hoặc `opencode`.
    ///
    /// Tên trường là `cli` vì nó chọn CHƯƠNG TRÌNH, không chọn nhà cung cấp.
    /// `opencode` dựng dòng lệnh theo khuôn riêng ([`crate::accounts::launch_line`]):
    /// mỗi tài khoản một phân vùng `~/.opencode-<tên>/` (XDG), key đọc từ
    /// `env_file`, model từ ô `model`, còn cấu hình runtime đi qua
    /// `OPENCODE_CONFIG_CONTENT` — không có tệp cấu hình tĩnh nào để lệch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<String>,
    /// JSON (object, KHÔNG chứa bí mật) merge vào `OPENCODE_CONFIG_CONTENT`
    /// của riêng tài khoản — đủ để khai provider/baseURL/model riêng.
    ///
    /// Bộ chặn của huba (`DENIED_TOOLS`) luôn được áp SAU, nên tệp này không
    /// mở lại được thứ huba đã đóng.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode_config: Option<serde_json::Value>,
    /// Biến env thêm, đã sắp theo tên. KHÔNG chứa bí mật (luật 4) —
    /// `accounts::env_for_child` bỏ qua mọi tên kết thúc `_KEY`/`_TOKEN`/`_SECRET`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_env: BTreeMap<String, String>,
    /// Đối số thêm cho `claude` (vd `--debug`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    /// 🔒 Chủ máy KHOÁ tài khoản này ⟹ huba không đưa nó vào sử dụng: không tự
    /// chọn (`quota::Rank::Locked`), không mở phiên trên nó kể cả khi gõ `-a`
    /// (`sessions::ensure_account_usable`), không dò `/usage` bằng nó. Phiên ĐANG
    /// chạy trên nó vẫn được liệt kê — nhìn không phải là dùng.
    ///
    /// Hà 2026-09-29: *"thêm thuộc tính khóa vào danh sách tài khoản, nếu đang
    /// khóa thì không đưa vào sử dụng"*. Đổi từ điện thoại: `/accounts <tên> -b`
    /// · `/accounts <tên> -a`. Mặc định `false`, và `false` không ghi ra tệp —
    /// cấu hình cũ đọc vào y nguyên.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

impl ClaudeAccountCfg {
    /// Hàng này chạy `opencode` thay vì `claude`.
    pub fn is_opencode(&self) -> bool {
        self.cli
            .as_deref()
            .map(str::trim)
            .is_some_and(|v| v.eq_ignore_ascii_case("opencode"))
    }

    /// CLI của hàng này có còn được hỗ trợ không: `claude` (mặc định) hoặc
    /// `opencode`. Mọi tên khác — kể cả `codex` còn nằm trong `huba.config.json`
    /// của máy cũ — là **KHÔNG hỗ trợ**: cửa mở phiên TỪ CHỐI kèm câu nói rõ,
    /// không rơi về đường Claude (Quang 19/11 «bỏ hẳn codex đi»).
    pub fn is_supported(&self) -> bool {
        match self.cli.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            None => true,
            Some(v) => v.eq_ignore_ascii_case("claude") || v.eq_ignore_ascii_case("opencode"),
        }
    }

    /// Hàng này chạy `claude` — mọi sổ của Claude (`claude agents`, `/usage`,
    /// `auth status`, `settings.json`) chỉ áp cho hàng này. Viết phép rẽ bằng
    /// `!is_claude()` thay vì `is_opencode()` để CLI thứ ba không lọt vào đường
    /// Claude.
    pub fn is_claude(&self) -> bool {
        self.is_supported() && !self.is_opencode()
    }

    /// Nhãn CLI đã chuẩn hoá — dùng cho trang và `--print`.
    pub fn cli_name(&self) -> &'static str {
        if self.is_opencode() {
            "opencode"
        } else {
            "claude"
        }
    }
}

impl Config {
    /// Tài khoản `name` có đang bị chủ máy khoá không. Tên lạ ⟹ `false`: cửa
    /// "tên lạ" là một cửa riêng, mỗi route đã tự gác và tự nói.
    pub fn account_locked(&self, name: &str) -> bool {
        self.claude_accounts
            .iter()
            .any(|a| a.name == name && a.locked)
    }

    /// Tên tài khoản MẶC ĐỊNH — hàng không có `config_dir`, đúng định nghĩa mà
    /// `sessions::account_launch` dùng khi được gọi với `None`. Cần tên này để
    /// hỏi *"mặc định có đang khoá không"*: `/new` không gõ `-a` mà không còn tài
    /// khoản nào còn cửa thì rơi về đúng hàng ấy.
    pub fn default_account_name(&self) -> Option<String> {
        self.claude_accounts
            .iter()
            .find(|a| a.config_dir.as_deref().unwrap_or("").is_empty())
            .map(|a| a.name.clone())
    }

    /// Accounts to enumerate, with the ambient account as the fallback so a
    /// machine that never configured this still sees its own sessions.
    pub fn claude_accounts_or_ambient(&self) -> Vec<ClaudeAccountCfg> {
        if self.claude_accounts.is_empty() {
            vec![ClaudeAccountCfg {
                name: "mặc định".into(),
                ..Default::default()
            }]
        } else {
            self.claude_accounts.clone()
        }
    }

    pub fn claude_transcript_root(&self) -> PathBuf {
        if !self.claude_transcript_root.is_empty() {
            return expand_home(Path::new(&self.claude_transcript_root));
        }
        match home_dir() {
            Some(home) => home.join(".claude"),
            None => PathBuf::from(".claude"),
        }
    }
}

pub fn is_project_name(project: &str) -> bool {
    !project.is_empty()
        && project != "unknown"
        && project != "."
        && project != ".."
        && !project.contains('/')
        && !project.contains('\\')
        && !project.starts_with('.')
        && !project.contains('\0')
}

/// Where a project name is looked up, relative to `workspace_root`, in order.
///
/// The workspace root IS the base. `AI/` is one folder inside it, not a second
/// home — which is why root is searched first: a project living at the top
/// level must never be shadowed by a same-named folder under `AI/`.
/// Configurable via `project_roots`, because which folders hold projects is a
/// property of the workspace, not something huba gets to hardcode.
pub fn project_dir(cfg: &Config, project: &str) -> Option<PathBuf> {
    if !is_project_name(project) {
        return None;
    }
    for base in project_bases(cfg) {
        let candidate = base.join(project);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

/// Thư mục này là một DỰ ÁN, hay chỉ là một ngăn kéo đựng dự án?
///
/// Một chỗ duy nhất trả lời, vì câu hỏi này đã được hỏi ở hai nơi với hai câu
/// trả lời khác nhau, và cái khác nhau ấy hiện ra trên màn: `known_projects` đo
/// bằng marker (đúng), còn `sessions::folder_from_tail` gõ cứng đúng một tên
/// ngăn kéo — `"AI"`. Nên phiên làm việc trong `AI/tcc/amm` bị khai là `AI/tcc`
/// (Hà 2026-08-12: *"sao phiên fb rõ ràng là ai/tcc/amm nhưng danh sách phiên
/// chỉ hiện ai/tcc"*), trong khi `AI/tcc` **không có marker nào** — nó là ngăn
/// kéo y hệt `AI`, chỉ khác là không ai nghĩ ra đặt tên nó vào mã.
pub fn looks_like_project(dir: &Path) -> bool {
    ["CLAUDE.md", ".git", "Cargo.toml", "package.json"]
        .iter()
        .any(|marker| dir.join(marker).exists())
        || dir.join("logs").join("devlog.sqlite").exists()
}

/// The directories `project_dir` searches, already joined onto the workspace.
pub fn project_bases(cfg: &Config) -> Vec<PathBuf> {
    cfg.project_roots
        .iter()
        .map(|r| {
            let r = r.trim().trim_matches('/');
            if r.is_empty() {
                cfg.workspace_root.clone()
            } else {
                cfg.workspace_root.join(r)
            }
        })
        .collect()
}

/// Load `<hub_home>/huba.env` (KEY=VALUE lines) into the process environment.
///
/// launchd does NOT read your shell profile, so an auto-started daemon has no
/// `HUB_TELEGRAM_BOT_TOKEN`. Putting secrets in the plist works but spreads them
/// into a file that gets synced/backed up; a single chmod-600 env file next to
/// the config is easier to keep private. Values already present in the
/// environment always win, so an interactive shell can still override.
///
/// Returns the NAMES that were loaded — never the values.
/// Bí mật cho bản chạy dưới launchd, đọc từ `<hub_home>/huba.env` **và**
/// `<hub_home>/.env`.
///
/// Hai file chứ không một, vì 2026-08-10 Hà để khoá Telegram vào `.env` —
/// cái tên mà mọi công cụ khác trên máy đều dùng — rồi báo "cho vào file .env
/// rồi", trong khi huba chỉ nhìn `huba.env` và im lặng không thấy gì. Bắt người
/// dùng nhớ đúng một cái tên riêng của huba là bắt sai người: huba biết đọc cả hai
/// thì rẻ hơn nhiều so với một buổi ngồi hỏi "sao không nhận khoá".
///
/// `huba.env` đọc trước nên nó thắng khi trùng khoá; và **môi trường thật luôn
/// thắng cả hai** — luật cũ, giữ nguyên.
pub fn load_env_file(hub_home: &Path) -> Vec<String> {
    let mut loaded = load_one_env_file(&hub_home.join("huba.env"));
    loaded.extend(load_one_env_file(&hub_home.join(".env")));
    loaded
}

fn load_one_env_file(path: &Path) -> Vec<String> {
    let path = path.to_path_buf();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        // KHÔNG có tệp là chuyện thường (phần lớn máy không dùng `huba.env`) —
        // im lặng đúng. Nhưng "có tệp mà đọc không được" là chuyện khác hẳn:
        // sai quyền sau một lần `chmod`, sai chủ sau một lần `sudo`. Bản trước
        // nuốt cả hai vào `Err(_)`, nên một tệp bí mật không đọc được sẽ hiện
        // ra dưới dạng "chưa đặt biến môi trường" ở tận cuối đường — một chẩn
        // đoán nghe hợp lý mà sai, và không dòng log nào cãi lại được.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return vec![],
        Err(e) => {
            crate::logging::warn(
                "env_file_unreadable",
                serde_json::json!({ "path": path.display().to_string(), "err": e.to_string() }),
            );
            return vec![];
        }
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&path) {
            let mode = meta.permissions().mode() & 0o077;
            if mode != 0 {
                crate::logging::warn(
                    "hub_env_too_open",
                    serde_json::json!({
                        "file": path.display().to_string(),
                        "advice": format!("chmod 600 {}", path.display()),
                    }),
                );
            }
        }
    }

    let mut loaded = vec![];
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            crate::logging::warn("hub_env_bad_line", serde_json::json!({ "line_no": n + 1 }));
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim_matches('\'');
        if key.is_empty() {
            crate::logging::warn("hub_env_bad_line", serde_json::json!({ "line_no": n + 1 }));
            continue;
        }
        if env::var_os(key).is_some() {
            continue; // the real environment wins
        }
        env::set_var(key, val);
        loaded.push(key.to_string());
    }
    loaded
}

/// Read a secret by env-var name. `None` when unset or blank so the caller can
/// SKIP-WITH-LOG instead of crashing (charter DoD #6: log-on-skip).
pub fn secret_from_env(name: &str) -> Option<String> {
    let v = env::var(name).ok()?;
    let t = v.trim().to_string();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}
