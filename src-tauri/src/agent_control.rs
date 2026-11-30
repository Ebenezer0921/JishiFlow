use super::*;
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader, Read, Write}, net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream}, sync::mpsc};
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

const MAX_REQUEST: u64 = 65_536;

fn random_hex(bytes: usize) -> Result<String, String> {
    let mut raw = vec![0u8; bytes];
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), raw.as_mut_ptr(), raw.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status != 0 { return Err(format!("系统随机数生成失败：{status}")); }
    Ok(raw.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(super) fn start(app: AppHandle) -> Result<(), String> {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = random_hex(32)?;
    let path = data_path(&app)?.with_file_name("agent-control.json");
    write_state_file(&path, &serde_json::to_vec(&json!({"port": port, "token": token})).map_err(|e| e.to_string())?)?;
    thread::spawn(move || {
        for connection in listener.incoming() {
            if let Ok(stream) = connection { let _ = serve_one(&app, stream, &token); }
        }
    });
    Ok(())
}

fn serve_one(app: &AppHandle, mut stream: TcpStream, token: &str) -> Result<(), String> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(|e| e.to_string())?;
    let mut line = Vec::new();
    BufReader::new((&mut stream).take(MAX_REQUEST + 1)).read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
    let result = if line.len() as u64 > MAX_REQUEST || !line.ends_with(b"\n") { Err("请求过大或不完整".into()) }
        else { serde_json::from_slice::<Value>(&line).map_err(|_| "请求不是有效 JSON".to_string()).and_then(|request| {
            if request.get("token").and_then(Value::as_str) != Some(token) { return Err("访问令牌无效".into()); }
            let (sender, receiver) = mpsc::sync_channel(1);
            let handle = app.clone();
            app.run_on_main_thread(move || { let _ = sender.send(execute(&handle, &request)); }).map_err(|e| e.to_string())?;
            receiver.recv_timeout(Duration::from_secs(10)).map_err(|_| "程序处理超时".to_string())?
        }) };
    let response = match result { Ok(data) => json!({"ok": true, "data": data}), Err(error) => json!({"ok": false, "error": error}) };
    let mut bytes = serde_json::to_vec(&response).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(|e| e.to_string())
}

fn readable_state(app: &AppHandle) -> Result<PersistedState, String> {
    let path = data_path(app)?;
    let mut candidates = vec![path.clone()];
    if let Some(roaming) = path.parent().and_then(|parent| parent.parent()) {
        candidates.push(roaming.join("jishi-reminder-desktop").join("reminders.json"));
        candidates.push(roaming.join("及时提醒").join("reminders.json"));
    }
    for candidate in candidates {
        if candidate.exists() {
            let bytes = fs::read(&candidate).map_err(|e| e.to_string())?;
            serde_json::from_slice::<PersistedState>(&bytes).map_err(|_| "本机提醒数据无法解析；为保护原数据，已拒绝 Agent 操作".to_string())?;
            break;
        }
    }
    Ok(load_from_disk(app))
}

fn required<'a>(request: &'a Value, name: &str) -> Result<&'a str, String> {
    request.get(name).and_then(Value::as_str).ok_or_else(|| format!("缺少 {name}"))
}

fn valid_title(value: &str) -> Result<String, String> {
    let title = value.trim();
    if title.is_empty() || title.chars().count() > 120 { return Err("提醒事项长度须为 1～120 字".into()); }
    Ok(title.into())
}

fn valid_note(value: &str) -> Result<String, String> {
    if value.chars().count() > 500 { return Err("备注最多 500 字".into()); }
    Ok(value.into())
}

fn valid_priority(value: &str) -> Result<String, String> {
    if !["", "urgent", "medium", "normal"].contains(&value) { return Err("优先级无效".into()); }
    Ok(value.into())
}

fn valid_due(value: &str, allow_past: bool) -> Result<String, String> {
    let due = DateTime::parse_from_rfc3339(value).map_err(|_| "时间须使用带时区的 ISO 格式".to_string())?.with_timezone(&Utc);
    if !allow_past && due <= Utc::now() { return Err("提醒时间已过；如确需创建过期提醒，请明确允许过期时间".into()); }
    Ok(due.to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn summary(item: &Reminder) -> Value {
    json!({"id": item.id, "title": item.title, "note": item.note, "dueAt": item.due_at,
        "status": item.status, "priority": item.priority, "hasImage": !item.image_data.is_empty()})
}

fn find_mut<'a>(state: &'a mut PersistedState, id: &str) -> Result<&'a mut Reminder, String> {
    state.reminders.iter_mut().find(|item| item.id == id).ok_or_else(|| "找不到这条提醒".into())
}

fn close_active_for(app: &AppHandle, id: &str) {
    let labels = app.state::<RuntimeState>().active.lock().map(|active| active.iter()
        .filter(|(_, item)| item.reminder.id == id).map(|(label, _)| label.clone()).collect::<Vec<_>>()).unwrap_or_default();
    for label in labels { hide_popup(app, &label); }
}

fn execute(app: &AppHandle, request: &Value) -> Result<Value, String> {
    let action = required(request, "action")?;
    let mut state = readable_state(app)?;
    match action {
        "list" => {
            let query = request.get("query").and_then(Value::as_str).unwrap_or("").to_lowercase();
            let status = request.get("status").and_then(Value::as_str).unwrap_or("all");
            if !["all", "pending", "done"].contains(&status) { return Err("状态只能是 all、pending 或 done".into()); }
            let matches = state.reminders.iter().filter(|item| (status == "all" || item.status == status)
                && (query.is_empty() || item.title.to_lowercase().contains(&query) || item.note.to_lowercase().contains(&query))).collect::<Vec<_>>();
            Ok(json!({"total": matches.len(), "items": matches.into_iter().take(500).map(summary).collect::<Vec<_>>()}))
        }
        "get" => { let id = required(request, "id")?; state.reminders.iter().find(|item| item.id == id).map(summary).ok_or_else(|| "找不到这条提醒".into()) }
        "create" => {
            let reminder = Reminder { id: random_hex(16)?, title: valid_title(required(request, "title")?)?,
                note: valid_note(request.get("note").and_then(Value::as_str).unwrap_or(""))?, image_data: String::new(),
                priority: valid_priority(request.get("priority").and_then(Value::as_str).unwrap_or(""))?,
                due_at: valid_due(required(request, "dueAt")?, request.get("allowPast").and_then(Value::as_bool) == Some(true))?,
                status: "pending".into(), completed_at: None };
            let result = summary(&reminder); state.reminders.push(reminder); save_to_disk(app, state)?; Ok(result)
        }
        "update" => {
            let id = required(request, "id")?.to_string();
            let item = find_mut(&mut state, &id)?;
            let mut changed = false;
            if let Some(value) = request.get("title") { item.title = valid_title(value.as_str().ok_or("标题类型无效")?)?; changed = true; }
            if let Some(value) = request.get("note") { item.note = valid_note(value.as_str().ok_or("备注类型无效")?)?; changed = true; }
            if let Some(value) = request.get("priority") { item.priority = valid_priority(value.as_str().ok_or("优先级类型无效")?)?; changed = true; }
            if let Some(value) = request.get("dueAt") { item.due_at = valid_due(value.as_str().ok_or("时间类型无效")?, request.get("allowPast").and_then(Value::as_bool) == Some(true))?; changed = true; }
            if !changed { return Err("没有提供要修改的字段".into()); }
            let result = summary(item); let changed_due = request.get("dueAt").is_some();
            save_to_disk(app, state)?;
            if !changed_due {
                if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
                    for popup in active.values_mut().filter(|popup| popup.reminder.id == id) {
                        popup.reminder.title = result["title"].as_str().unwrap_or_default().into();
                        popup.reminder.note = result["note"].as_str().unwrap_or_default().into();
                        popup.reminder.priority = result["priority"].as_str().unwrap_or_default().into();
                    }
                }
            }
            if changed_due { close_active_for(app, &id); }
            Ok(result)
        }
        "delete" => {
            let id = required(request, "id")?;
            if request.get("confirm").and_then(Value::as_bool) != Some(true) { return Err("删除需要 confirm=true".into()); }
            let item = find_mut(&mut state, id)?; let result = summary(item);
            state.reminders.retain(|item| item.id != id); save_to_disk(app, state)?; close_active_for(app, id); Ok(result)
        }
        "complete" | "disable" | "reopen" | "snooze" => {
            let id = required(request, "id")?.to_string();
            let snooze_due = if action == "snooze" { Some(valid_due(required(request, "dueAt")?, false)?) } else { None };
            let default_minutes = state.settings.default_snooze;
            let item = find_mut(&mut state, &id)?;
            if action == "reopen" {
                item.status = "pending".into(); item.completed_at = None;
                item.due_at = (Utc::now() + chrono::Duration::minutes(default_minutes)).to_rfc3339_opts(SecondsFormat::Millis, true);
            } else if let Some(due) = snooze_due {
                item.status = "pending".into(); item.completed_at = None; item.due_at = due;
            } else {
                item.status = "done".into(); item.completed_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));
            }
            let result = summary(item); save_to_disk(app, state)?; close_active_for(app, &id); Ok(result)
        }
        "active" => {
            let items = app.state::<RuntimeState>().active.lock().map_err(|e| e.to_string())?.values()
                .map(|item| summary(&item.reminder)).collect::<Vec<_>>();
            Ok(json!({"items": items}))
        }
        "show_main" => { show_main(app); Ok(json!({"shown": true})) }
        "collapse_all" => { collapse_all_popups(app)?; Ok(json!({"collapsed": true})) }
        "expand_all" => { expand_collapsed_popups(app)?; Ok(json!({"expanded": true})) }
        "get_settings" => serde_json::to_value(&state.settings).map_err(|e| e.to_string()),
        "set_setting" => {
            let name = required(request, "name")?;
            let value = request.get("value").ok_or("缺少 value")?;
            match name {
                "defaultSnooze" => state.settings.default_snooze = value.as_i64().filter(|n| (1..=525_600).contains(n)).ok_or("默认延后分钟须在 1～525600 之间")?,
                "collapseMinutes" => state.settings.collapse_minutes = value.as_i64().filter(|n| (1..=1440).contains(n)).ok_or("收起分钟须在 1～1440 之间")?,
                "popupPosition" => { let position = value.as_str().ok_or("位置类型无效")?; if !VALID_POSITIONS.contains(&position) { return Err("位置无效".into()); } state.settings.popup_position = position.into(); }
                "popupAlwaysOnTop" => state.settings.popup_always_on_top = value.as_bool().ok_or("置顶值须为布尔值")?,
                _ => return Err("此设置不支持 Agent 修改".into()),
            }
            let saved = state_save(app.clone(), state)?;
            serde_json::to_value(saved.settings).map_err(|e| e.to_string())
        }
        _ => Err("未知操作".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_agent_inputs_without_touching_data() {
        assert!(valid_title(" ").is_err());
        assert!(valid_title(&"字".repeat(121)).is_err());
        assert!(valid_note(&"x".repeat(501)).is_err());
        assert!(valid_priority("urgent").is_ok());
        assert!(valid_priority("admin").is_err());
        assert!(valid_due("2026-11-30T12:00", false).is_err());
        assert!(valid_due("2000-01-01T00:00:00Z", false).is_err());
        assert!(valid_due("2000-01-01T00:00:00Z", true).is_ok());
    }
}
