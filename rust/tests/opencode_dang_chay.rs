//! Phiên opencode đang chạy một lệnh ⟹ `working` + `doing` (review 11/12).
//!
//! Phần QUYẾT ĐỊNH (thuần, không cần mạng) nằm trong `sessions.rs` — bài kiểm
//! của nó ở `mod doing_va_tien_trinh_con_tests`. Bài NÀY khoá CHỖ NỐI: ảnh chụp
//! phải gọi phép dò ấy rồi ghi vào đúng HAI trường mà Telegram, `huba sessions`
//! và portal cùng đọc — `working` + `doing` — thay vì thêm một nhãn riêng.

fn src() -> String {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/src/sessions.rs");
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("KHÔNG ĐO ĐƯỢC: {p}: {e}"))
}

/// Nhánh opencode của `snapshot()`: từ hàng vừa dựng tới lúc đẩy vào ảnh chụp.
fn nhanh_opencode(src: &str) -> Option<&str> {
    let a = src.find("let mut row = opencode_live_session(")?;
    let rest = &src[a..];
    let b = rest.find("out.sessions.push(row);")?;
    Some(&rest[..b])
}

fn noi_dung(src: &str) -> Result<(), String> {
    let than = nhanh_opencode(src).ok_or("mất mỏ neo nhánh opencode trong snapshot")?;
    if !than.contains("opencode_tool_process(") {
        return Err("nhánh opencode không dò tiến trình con đang chạy".into());
    }
    if !than.contains("row.working = true") {
        return Err("nhánh opencode không bật working".into());
    }
    if !than.contains("row.doing = doing_lenh_dang_chay(") {
        return Err("nhánh opencode không điền doing bằng tên lệnh + số phút".into());
    }
    // Nhãn phải được gắn việc SAU phép ghim tên phiên, nếu không sổ ghim đóng
    // băng nhãn cũ và thẻ Telegram vẫn đọc «idle» (review 11/12).
    let ghim = src
        .find("ten_phien::pin_labels_at(")
        .ok_or("mất mỏ neo pin_labels_at")?;
    let gan = src
        .find("r.label = nhan_co_duoi_viec(")
        .ok_or("không gắn việc đang làm vào nhãn sau phép ghim")?;
    if gan < ghim {
        return Err("gắn việc vào nhãn TRƯỚC phép ghim — sổ ghim sẽ đè mất".into());
    }
    if !src.contains("if r.kind == \"opencode\" && !r.doing.trim().is_empty() {") {
        return Err(
            "gắn việc vào nhãn không giới hạn cho opencode (phiên Claude không được đổi)".into(),
        );
    }
    Ok(())
}

#[test]
fn the_opencode_row_is_wired_to_the_running_child() {
    let s = src();
    if let Err(e) = noi_dung(&s) {
        panic!("{e}");
    }
}

/// Đối chứng ngược: gỡ từng dây nối khỏi BẢN SAO nguồn ⟹ phép soi phải ĐỎ,
/// đúng ở chỗ đã gỡ. Không có bài này thì bài trên có thể xanh vì neo sai chỗ.
#[test]
fn removing_any_wire_turns_the_check_red() {
    let s = src();
    let ca = [
        (
            "if let Some((tool_pid, p)) = procs.opencode_tool_process(row.pid) {",
            "if let Some((tool_pid, p)) = None::<(i64, &Proc)> {",
            "không dò tiến trình con",
        ),
        (
            "row.working = true;",
            "row.working = row.working;",
            "không bật working",
        ),
        (
            "row.doing = doing_lenh_dang_chay(&p.command, p.elapsed_sec);",
            "row.doing = row.doing.clone();",
            "không điền doing",
        ),
        (
            "r.label = nhan_co_duoi_viec(&r.label, &r.doing, &r.session_id);",
            "r.label = r.label.clone();",
            "không gắn việc đang làm vào nhãn sau phép ghim",
        ),
        (
            "if r.kind == \"opencode\" && !r.doing.trim().is_empty() {",
            "if false {",
            "không giới hạn cho opencode",
        ),
    ];
    for (goc, thay, mong) in ca {
        assert!(
            s.contains(goc),
            "đối chứng không tìm thấy chuỗi để gỡ: {goc}"
        );
        let hong = s.replace(goc, thay);
        match noi_dung(&hong) {
            Ok(()) => panic!("gỡ {goc:?} mà phép soi vẫn XANH — nó mù"),
            Err(e) => assert!(e.contains(mong), "gỡ {goc:?} ⟹ đỏ SAI CHỖ: {e}"),
        }
    }
}
