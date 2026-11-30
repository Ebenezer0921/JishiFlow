use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::{
    menu::{CheckMenuItemBuilder, MenuBuilder, MenuItem, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, State,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_autostart::ManagerExt;
mod popup_layout;
mod agent_control;
mod single_popup;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::WindowsAndMessaging::{GetCursorPos, SetWindowPos, ShowWindow, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE},
};

const VALID_POSITIONS: [&str; 4] = ["top-left", "top-right", "bottom-left", "bottom-right"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reminder {
    id: String,
    title: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    image_data: String,
    #[serde(default)]
    priority: String,
    due_at: String,
    status: String,
    #[serde(default)]
    completed_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default = "default_popup_display_mode")]
    popup_display_mode: String,
    #[serde(default)]
    popup_order: Vec<String>,
    #[serde(default = "default_snooze")]
    default_snooze: i64,
    #[serde(default = "default_position")]
    popup_position: String,
    #[serde(default = "default_popup_overflow")]
    popup_overflow: String,
    #[serde(default = "default_popup_size")]
    popup_size: u8,
    #[serde(default = "default_text_size")]
    text_size: u8,
    #[serde(default = "default_popup_font")]
    popup_font: String,
    #[serde(default)]
    popup_transparency: u8,
    #[serde(default = "default_search_scope")]
    search_scope: String,
    #[serde(default = "default_search_highlight_seconds")]
    search_highlight_seconds: u8,
    #[serde(default = "default_preview_seconds")]
    preview_seconds: u8,
    #[serde(default = "default_tomorrow_time")]
    tomorrow_reminder_time: String,
    #[serde(default = "default_popup_gap")]
    popup_gap: u16,
    #[serde(default = "default_popup_margin")]
    popup_margin: u16,
    #[serde(default = "default_collapse_minutes")]
    collapse_minutes: i64,
    #[serde(default = "default_popup_always_on_top")]
    popup_always_on_top: bool,
    #[serde(default = "default_priority_enabled")]
    priority_enabled: bool,
    #[serde(default)]
    priority_sort: bool,
    #[serde(default)]
    priority_palette: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { popup_display_mode: default_popup_display_mode(), popup_order: Vec::new(), default_snooze: default_snooze(), popup_position: default_position(), popup_overflow: default_popup_overflow(), popup_size: default_popup_size(), text_size: default_text_size(), popup_font: default_popup_font(), popup_transparency: 0, search_scope: default_search_scope(), search_highlight_seconds: default_search_highlight_seconds(), preview_seconds: default_preview_seconds(), tomorrow_reminder_time: default_tomorrow_time(), popup_gap: default_popup_gap(), popup_margin: default_popup_margin(), collapse_minutes: default_collapse_minutes(), popup_always_on_top: default_popup_always_on_top(), priority_enabled: true, priority_sort: false, priority_palette: String::new() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PersistedState {
    #[serde(default)]
    reminders: Vec<Reminder>,
    #[serde(default)]
    settings: Settings,
}

#[derive(Clone)]
struct ActivePopup {
    reminder: Reminder,
    slot: usize,
    moved_by_user: bool,
    anchor: String,
    area: [i32; 4],
    scale: f64,
    width: i32,
    height: i32,
}

#[derive(Default)]
struct RuntimeState {
    active: Mutex<HashMap<String, ActivePopup>>,
    cooldowns: Mutex<HashMap<String, Instant>>,
    collapsed_until: Mutex<Option<Instant>>,
    collapsed_reminders: Mutex<Vec<Reminder>>,
    expand_item: Mutex<Option<MenuItem<tauri::Wry>>>,
    suppressed_destroy: Mutex<std::collections::HashSet<String>>,
    single_order: Mutex<Vec<String>>,
}

fn default_tomorrow_time() -> String { "09:00".into() }
fn default_popup_display_mode() -> String { "multi".into() }
fn default_popup_gap() -> u16 { 12 }
fn default_popup_margin() -> u16 { 20 }
fn default_collapse_minutes() -> i64 { 10 }
fn default_popup_always_on_top() -> bool { true }
fn default_priority_enabled() -> bool { true }
fn valid_clock(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 5 && b[2] == b':' && [b[0],b[1],b[3],b[4]].iter().all(u8::is_ascii_digit)
        && value[..2].parse::<u8>().unwrap_or(255) < 24 && value[3..].parse::<u8>().unwrap_or(255) < 60
}
fn default_snooze() -> i64 { 10 }
fn default_position() -> String { "bottom-right".into() }
fn default_popup_overflow() -> String { "smart".into() }
fn default_popup_size() -> u8 { 3 }
fn default_text_size() -> u8 { 3 }
fn default_popup_font() -> String { "system".into() }
fn default_search_scope() -> String { "all".into() }
fn default_search_highlight_seconds() -> u8 { 3 }
fn default_preview_seconds() -> u8 { 5 }

fn sanitize(mut value: PersistedState) -> PersistedState {
    if !["multi", "single"].contains(&value.settings.popup_display_mode.as_str()) { value.settings.popup_display_mode = default_popup_display_mode(); }
    let mut seen_order = std::collections::HashSet::new();
    value.settings.popup_order.retain(|id| !id.is_empty() && seen_order.insert(id.clone()));
    if !["", "muted"].contains(&value.settings.priority_palette.as_str()) { value.settings.priority_palette.clear(); }
    value.settings.popup_gap = value.settings.popup_gap.min(64);
    value.settings.popup_margin = value.settings.popup_margin.min(120);
    value.settings.collapse_minutes = value.settings.collapse_minutes.clamp(1, 1440);
    if !valid_clock(&value.settings.tomorrow_reminder_time) { value.settings.tomorrow_reminder_time = default_tomorrow_time(); }
    value.settings.default_snooze = value.settings.default_snooze.clamp(1, 525_600);
    value.settings.popup_size = value.settings.popup_size.clamp(1, 5);
    value.settings.text_size = value.settings.text_size.clamp(1, 5);
    value.settings.popup_transparency = value.settings.popup_transparency.min(40);
    if !["system", "yahei", "simsun", "pingfang"].contains(&value.settings.popup_font.as_str()) {
        value.settings.popup_font = default_popup_font();
    }
    if !["all", "title"].contains(&value.settings.search_scope.as_str()) {
        value.settings.search_scope = default_search_scope();
    }
    value.settings.search_highlight_seconds = value.settings.search_highlight_seconds.clamp(1, 10);
    value.settings.preview_seconds = value.settings.preview_seconds.clamp(1, 30);
    if !VALID_POSITIONS.contains(&value.settings.popup_position.as_str()) {
        value.settings.popup_position = default_position();
    }
    if !["smart", "overlap"].contains(&value.settings.popup_overflow.as_str()) {
        value.settings.popup_overflow = default_popup_overflow();
    }
    for reminder in &mut value.reminders {
        if !["", "urgent", "medium", "normal"].contains(&reminder.priority.as_str()) { reminder.priority.clear(); }
        let valid_image = reminder.image_data.len() <= 1_200_000
            && ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/webp;base64,"]
                .iter().any(|prefix| reminder.image_data.starts_with(prefix));
        if !reminder.image_data.is_empty() && !valid_image {
            reminder.image_data.clear();
        }
    }
    value.settings.popup_order.retain(|id| value.reminders.iter().any(|item| item.id == *id && item.status == "pending" && DateTime::parse_from_rfc3339(&item.due_at).is_ok_and(|due| due.with_timezone(&Utc) <= Utc::now())));
    value
}

fn data_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map(|dir| dir.join("reminders.json")).map_err(|e| e.to_string())
}

fn load_from_disk(app: &AppHandle) -> PersistedState {
    let Some(primary) = data_path(app).ok() else { return PersistedState::default(); };
    let mut candidates = vec![primary.clone()];
    if let Some(roaming) = primary.parent().and_then(|path| path.parent()) {
        candidates.push(roaming.join("jishi-reminder-desktop").join("reminders.json"));
        candidates.push(roaming.join("及时提醒").join("reminders.json"));
    }
    candidates.into_iter()
        .find_map(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<PersistedState>(&text).ok())
        .map(sanitize)
        .unwrap_or_default()
}

fn save_to_disk(app: &AppHandle, value: PersistedState) -> Result<PersistedState, String> {
    let safe = sanitize(value);
    let path = data_path(app)?;
    write_state_file(&path, &serde_json::to_vec_pretty(&safe).map_err(|e| e.to_string())?)?;
    // Once disk commit succeeds, a notification failure must not report a false save failure.
    if app.emit("state-changed", &safe).is_err() { eprintln!("state-changed notification failed after disk commit"); }
    Ok(safe)
}

fn write_state_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), Utc::now().timestamp_nanos_opt().unwrap_or_default()));
    let result = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(bytes)?; file.sync_all()?; drop(file);
        fs::rename(&temp,path)
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result.map_err(|error: std::io::Error| error.to_string())
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    if let Ok(mut cooldowns) = app.state::<RuntimeState>().cooldowns.lock() {
        cooldowns.clear();
    }
    dispatch_due_reminders(app);
}

fn work_area() -> RECT {
    unsafe {
        let mut cursor = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT { left: 0, top: 0, right: 1280, bottom: 720 },
            rcWork: RECT { left: 0, top: 0, right: 1280, bottom: 680 },
            dwFlags: 0,
        };
        if monitor != std::ptr::null_mut() { let _ = GetMonitorInfoW(monitor, &mut info); }
        info.rcWork
    }
}

fn popup_scale(size: u8) -> f64 {
    match size { 1 => 0.78, 2 => 0.9, 4 => 1.12, 5 => 1.25, _ => 1.0 }
}

fn popup_key(reminder: &Reminder) -> String { format!("{}|{}", reminder.id, reminder.due_at) }

fn popup_label(reminder: &Reminder) -> String {
    let mut hasher = DefaultHasher::new();
    popup_key(reminder).hash(&mut hasher);
    format!("reminder-popup-{:016x}", hasher.finish())
}

fn same_popup_group(item: &ActivePopup, anchor: &str, area: [i32; 4]) -> bool {
    !item.moved_by_user && item.anchor == anchor && item.area == area
}

fn should_reflow_for_window_event(is_resize: bool, moved_by_user: bool, size_changed: bool, area_changed: bool) -> bool {
    is_resize && !moved_by_user && (size_changed || area_changed)
}

fn next_popup_slot(active: &HashMap<String, ActivePopup>, anchor: &str, area: [i32; 4]) -> usize {
    active.values().filter(|item| item.anchor == anchor && item.area == area)
        .map(|item| item.slot + 1).max().unwrap_or(0)
}

fn window_area(window: &WebviewWindow, fallback: [i32; 4]) -> [i32; 4] {
    window.current_monitor().ok().flatten().map(|monitor| {
        let work = monitor.work_area();
        [work.position.x, work.position.y, work.position.x + work.size.width as i32, work.position.y + work.size.height as i32]
    }).unwrap_or(fallback)
}

fn reflow_popup_group(app: &AppHandle, anchor: &str, area: [i32; 4]) {
    // Snapshot first; never hold the runtime lock while calling window APIs.
    let mut group = app.state::<RuntimeState>().active.lock().map(|active| active.iter()
        .filter(|(_, item)| same_popup_group(item, anchor, area))
        .map(|(label, item)| (label.clone(), item.clone())).collect::<Vec<_>>()).unwrap_or_default();
    group.sort_by(|a,b| a.1.slot.cmp(&b.1.slot).then(a.0.cmp(&b.0)));
    let layout = load_from_disk(app).settings;
    let sizes: Vec<_> = group.iter().map(|(_,item)| (item.width,item.height)).collect();
    let header_height = group.iter().map(|(label,item)| (48.0 * item.scale * app.get_webview_window(label).and_then(|window| window.scale_factor().ok()).unwrap_or(1.0)).ceil() as i32).max().unwrap_or(48);
    let (positions, _) = popup_layout::arrange(area,anchor,&sizes,layout.popup_gap as i32,layout.popup_margin as i32,layout.popup_overflow == "overlap",header_height);
    for ((label, _), (x,y)) in group.into_iter().zip(positions) {
        if let Some(window) = app.get_webview_window(&label) {
            let position = PhysicalPosition::new(x,y);
            if window.outer_position().ok() != Some(position) { let _ = window.set_position(Position::Physical(position)); }
        }
    }
}

fn reflow_all_popups(app: &AppHandle, settings: &Settings, reset_manual: bool) {
    if settings.popup_display_mode == "single" { single_popup::position(app, settings, reset_manual); return; }
    let snapshot = app.state::<RuntimeState>().active.lock().map(|active| active.iter()
        .map(|(label,item)| (label.clone(),item.clone())).collect::<Vec<_>>()).unwrap_or_default();
    let mut updates = Vec::new();
    for (label,item) in snapshot {
        if let Some(window) = app.get_webview_window(&label) {
            let area = window_area(&window,item.area);
            let size = window.outer_size().ok().map(|s|(s.width as i32,s.height as i32)).unwrap_or((item.width,item.height));
            updates.push((label,area,size));
        }
    }
    let mut groups = Vec::new();
    if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
        for (label,area,(width,height)) in updates {
            let arrival_slot=active.get(&label).filter(|item| item.area!=area).map(|item| next_popup_slot(&active,&item.anchor,area));
            if let Some(item) = active.get_mut(&label) {
                if let Some(slot)=arrival_slot { item.slot=slot; }
                item.area=area;item.width=width;item.height=height;
                if reset_manual { item.anchor=settings.popup_position.clone();item.moved_by_user=false; }
                if !item.moved_by_user { groups.push((item.anchor.clone(),area)); }
            }
        }
    }
    groups.sort();groups.dedup();
    for (anchor,area) in groups { reflow_popup_group(app,&anchor,area); }
}

fn show_popup(app: &AppHandle, reminder: Reminder) -> Result<(), String> {
    show_popup_with_layout(app, reminder, true)
}

fn show_popup_with_layout(app: &AppHandle, reminder: Reminder, show_now: bool) -> Result<(), String> {
    if !reminder.id.starts_with("__preview__") && !reminder.id.starts_with("__test__")
        && app.state::<RuntimeState>().collapsed_until.lock().map(|until| until.is_some_and(|value| value > Instant::now())).unwrap_or(false) {
        return Ok(());
    }
    let state = load_from_disk(app);
    let reminder = if reminder.id.starts_with("__preview__") || reminder.id == "__test__" { reminder } else {
        let Some(current) = state.reminders.iter().find(|current| current.id == reminder.id && current.due_at == reminder.due_at && current.status == "pending"
            && DateTime::parse_from_rfc3339(&current.due_at).is_ok_and(|due| due.with_timezone(&Utc) <= Utc::now())) else { return Ok(()); };
        current.clone()
    };
    if state.settings.popup_display_mode == "single" {
        return single_popup::show(app, reminder, show_now, &state);
    }
    let label = popup_label(&reminder);
    if let Some(window) = app.get_webview_window(&label) {
        if show_now { show_popup_without_activation(&window)?; }
        return Ok(());
    }
    let scale = popup_scale(state.settings.popup_size);
    let work = work_area();
    let area = [work.left, work.top, work.right, work.bottom];
    let anchor = state.settings.popup_position;
    {
        let runtime = app.state::<RuntimeState>();
        let mut active = runtime.active.lock().map_err(|e| e.to_string())?;
        let slot = next_popup_slot(&active, &anchor, area);
        active.insert(label.clone(), ActivePopup { reminder: reminder.clone(), slot, moved_by_user: false,
            anchor: anchor.clone(), area, scale, width: (396.0 * scale).round() as i32, height: (280.0 * scale).round() as i32 });
    }
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("popup.html".into()))
        .title("及时提醒")
        .inner_size(396.0 * scale, 280.0 * scale)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(state.settings.popup_always_on_top)
        .focused(false)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()
        .map_err(|error| {
            if let Ok(mut active) = app.state::<RuntimeState>().active.lock() { active.remove(&label); }
            error.to_string()
        })?;
    let _ = window.set_zoom(scale);
    let _ = window.set_icon(tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png")).map_err(|error| error.to_string())?);
    if let Ok(size) = window.outer_size() {
        let (x,y) = popup_layout::clamp(area,(size.width as i32,size.height as i32),(work.left,work.top),state.settings.popup_margin as i32);
        let _ = window.set_position(Position::Physical(PhysicalPosition::new(x,y)));
        if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
            if let Some(item) = active.get_mut(&label) { item.width=size.width as i32;item.height=size.height as i32; }
        }
    }
    if show_now {
        reflow_popup_group(app, &anchor, area);
        show_popup_without_activation(&window)?;
    }
    Ok(())
}

fn show_popup_without_activation(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    unsafe {
        ShowWindow(hwnd.0 as _, SW_SHOWNOACTIVATE);
        SetWindowPos(hwnd.0 as _, HWND_TOP, 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    Ok(())
}

fn collapse_all_popups(app: &AppHandle) -> Result<(), String> {
    let reminders = app.state::<RuntimeState>().active.lock().map_err(|error| error.to_string())?
        .values().map(|item| item.reminder.clone()).collect::<Vec<_>>();
    if reminders.is_empty() { return Ok(()); }
    let minutes = load_from_disk(app).settings.collapse_minutes;
    let until = Instant::now() + Duration::from_secs((minutes as u64) * 60);
    *app.state::<RuntimeState>().collapsed_until.lock().map_err(|error| error.to_string())? = Some(until);
    *app.state::<RuntimeState>().collapsed_reminders.lock().map_err(|error| error.to_string())? = reminders;
    set_expand_menu_enabled(app, true);
    let labels = app.state::<RuntimeState>().active.lock().map_err(|error| error.to_string())?
        .keys().cloned().collect::<Vec<_>>();
    for label in labels { hide_popup(app, &label); }
    Ok(())
}

fn set_expand_menu_enabled(app: &AppHandle, enabled: bool) {
    if let Ok(item) = app.state::<RuntimeState>().expand_item.lock() {
        if let Some(item) = item.as_ref() { let _ = item.set_enabled(enabled); }
    }
}

fn restorable_collapsed(reminders: &[Reminder], saved: &[Reminder], now: DateTime<Utc>) -> Vec<Reminder> {
    reminders.iter().filter_map(|original| saved.iter().find(|item| {
        item.id == original.id && item.due_at == original.due_at && item.status == "pending"
            && DateTime::parse_from_rfc3339(&item.due_at).map(|due| due.with_timezone(&Utc) <= now).unwrap_or(false)
    }).cloned()).collect()
}

fn take_collapsed_for_expansion(runtime: &RuntimeState) -> Result<Vec<Reminder>, String> {
    let reminders = std::mem::take(&mut *runtime.collapsed_reminders.lock().map_err(|error| error.to_string())?);
    *runtime.collapsed_until.lock().map_err(|error| error.to_string())? = None;
    Ok(reminders)
}

fn expand_collapsed_popups(app: &AppHandle) -> Result<(), String> {
    let reminders = take_collapsed_for_expansion(&app.state::<RuntimeState>())?;
    set_expand_menu_enabled(app, false);
    let saved = load_from_disk(app);
    let restored = restorable_collapsed(&reminders, &saved.reminders, Utc::now());
    let labels = restored.iter().map(popup_label).collect::<Vec<_>>();
    for reminder in restored { show_popup_with_layout(app, reminder, false)?; }
    reflow_all_popups(app, &saved.settings, false);
    for label in labels {
        if let Some(window) = app.get_webview_window(&label) { show_popup_without_activation(&window)?; }
    }
    if let Some(window) = app.get_webview_window(single_popup::LABEL) { show_popup_without_activation(&window)?; }
    Ok(())
}

fn hide_popup(app: &AppHandle, label: &str) {
    if app.get_webview_window(single_popup::LABEL).is_some() && load_from_disk(app).settings.popup_display_mode == "single" {
        if let Ok(mut active) = app.state::<RuntimeState>().active.lock() { active.remove(label); }
        single_popup::refresh(app);
        return;
    }
    if let Some(window) = app.get_webview_window(label) { let _ = window.close(); }
    let removed = app.state::<RuntimeState>().active.lock().ok().and_then(|mut active| active.remove(label));
    if let Some(item) = removed { reflow_popup_group(app, &item.anchor, item.area); }
}

fn dismiss_popup(app: &AppHandle, label: &str) {
    let reminder = app.state::<RuntimeState>().active.lock().ok().and_then(|active| active.get(label).map(|item| item.reminder.clone()));
    if let Some(reminder) = reminder {
        let key = format!("{}|{}", reminder.id, reminder.due_at);
        if let Ok(mut cooldowns) = app.state::<RuntimeState>().cooldowns.lock() {
            cooldowns.insert(key, Instant::now() + Duration::from_secs(60));
        }
    }
    hide_popup(app, label);
}

fn update_reminder<F>(app: &AppHandle, id: &str, mutate: F) -> Result<PersistedState, String>
where F: FnOnce(&mut Reminder) {
    let mut state = load_from_disk(app);
    if let Some(item) = state.reminders.iter_mut().find(|item| item.id == id) { mutate(item); }
    save_to_disk(app, state)
}

#[tauri::command]
fn state_load(app: AppHandle) -> PersistedState { load_from_disk(&app) }

#[tauri::command]
async fn state_save(app: AppHandle, state: PersistedState) -> Result<PersistedState, String> { save_state(app, state) }

fn save_state(app: AppHandle, state: PersistedState) -> Result<PersistedState, String> {
    let before_state = load_from_disk(&app);
    let before = before_state.settings.clone();
    let mut incoming = state;
    incoming.settings.popup_order = before.popup_order.clone();
    let saved = save_to_disk(&app, incoming)?;
    if before.popup_display_mode != saved.settings.popup_display_mode {
        if let Err(error) = single_popup::migrate(&app, &before_state, &saved) {
            let mut rollback = saved.clone(); rollback.settings = before.clone();
            save_to_disk(&app, rollback)?;
            return Err(error);
        }
    }
    single_popup::reconcile(&app, &saved);
    if before.popup_always_on_top != saved.settings.popup_always_on_top {
        let labels = app.state::<RuntimeState>().active.lock().map(|active| active.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
        for label in labels.into_iter().chain(std::iter::once(single_popup::LABEL.into())) {
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.set_always_on_top(saved.settings.popup_always_on_top);
                let _ = show_popup_without_activation(&window);
            }
        }
    }
    let corner_changed = before.popup_position != saved.settings.popup_position;
    if corner_changed || before.popup_gap != saved.settings.popup_gap || before.popup_margin != saved.settings.popup_margin
        || before.popup_overflow != saved.settings.popup_overflow {
        reflow_all_popups(&app,&saved.settings,corner_changed);
    }
    Ok(saved)
}

#[tauri::command]
fn popup_get(window: WebviewWindow, runtime: State<'_, RuntimeState>, id: Option<String>) -> Option<Reminder> {
    runtime.active.lock().ok().and_then(|active| {
        if window.label() == single_popup::LABEL { active.values().find(|item| Some(&item.reminder.id) == id.as_ref()).map(|item| item.reminder.clone()) }
        else { active.get(window.label()).map(|item| item.reminder.clone()) }
    })
}

#[tauri::command]
fn popup_close(app: AppHandle, window: WebviewWindow) {
    if window.label() == single_popup::LABEL { single_popup::dismiss(&app); }
    else { dismiss_popup(&app, window.label()); }
}

#[tauri::command]
fn popup_collapse_all(app: AppHandle) -> Result<(), String> { collapse_all_popups(&app) }

#[tauri::command]
fn popup_complete(app: AppHandle, window: WebviewWindow, id: String) -> Result<PersistedState, String> {
    let result = if id == "__test__" { load_from_disk(&app) } else {
        update_reminder(&app, &id, |item| {
            item.status = "done".into();
            item.completed_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));
        })?
    };
    if window.label() == single_popup::LABEL { single_popup::remove_id(&app, &id); }
    else { hide_popup(&app, window.label()); }
    Ok(result)
}

#[tauri::command]
fn popup_disable(app: AppHandle, window: WebviewWindow, id: String) -> Result<PersistedState, String> {
    let result = if id == "__test__" { load_from_disk(&app) } else {
        update_reminder(&app, &id, |item| {
            item.status = "done".into();
            item.completed_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));
        })?
    };
    if window.label() == single_popup::LABEL { single_popup::remove_id(&app, &id); }
    else { hide_popup(&app, window.label()); }
    Ok(result)
}

#[tauri::command]
fn popup_snooze(app: AppHandle, window: WebviewWindow, id: String, due_at: String) -> Result<PersistedState, String> {
    let result = if id == "__test__" { load_from_disk(&app) } else {
        update_reminder(&app, &id, |item| { item.status = "pending".into(); item.due_at = due_at; item.completed_at = None; })?
    };
    if window.label() == single_popup::LABEL { single_popup::remove_id(&app, &id); }
    else { hide_popup(&app, window.label()); }
    Ok(result)
}

#[tauri::command]
fn popup_update(app: AppHandle, window: WebviewWindow, id: String, title: String, note: String, priority: Option<String>) -> Result<PersistedState, String> {
    let priority = priority.map(|value| if ["", "urgent", "medium", "normal"].contains(&value.as_str()) { value } else { String::new() });
    let result = if id == "__test__" { load_from_disk(&app) } else {
        update_reminder(&app, &id, |item| { item.title = title.clone(); item.note = note.clone(); if let Some(value) = &priority { item.priority = value.clone(); } })?
    };
    if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
        for item in active.values_mut().filter(|item| item.reminder.id == id) {
            item.reminder.title = title.clone(); item.reminder.note = note.clone();
            if let Some(value) = &priority { item.reminder.priority = value.clone(); }
        }
    }
    if window.label() == single_popup::LABEL { single_popup::refresh(&app); }
    Ok(result)
}

#[tauri::command]
fn window_show(app: AppHandle) { show_main(&app); }

#[tauri::command]
async fn popup_test(app: AppHandle) -> Result<(), String> {
    let reminder = Reminder {
        id: "__test__".into(), title: "这是一条测试提醒".into(),
        note: "提醒弹窗工作正常。你可以试试完成、未完成或修改备注。".into(),
        image_data: String::new(), priority: String::new(),
        due_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true), status: "pending".into(), completed_at: None,
    };
    let handle = app.clone();
    app.run_on_main_thread(move || { let _ = show_popup(&handle, reminder); }).map_err(|e| e.to_string())
}

#[tauri::command]
async fn popup_preview(app: AppHandle) -> Result<(), String> {
    let preview_labels = app.state::<RuntimeState>().active.lock().map(|active| active.iter().filter(|(_, item)| item.reminder.id.starts_with("__preview__")).map(|(label, _)| label.clone()).collect::<Vec<_>>()).unwrap_or_default();
    for label in preview_labels { hide_popup(&app, &label); }
    let reminder = Reminder {
        id: format!("__preview__{}", Utc::now().timestamp_millis()),
        title: "提醒卡片预览".into(),
        note: "这里会展示当前设置的卡片大小、字体、文字大小和透明度。".into(),
        image_data: String::new(), priority: String::new(),
        due_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        status: "pending".into(),
        completed_at: None,
    };
    let handle = app.clone();
    app.run_on_main_thread(move || { let _ = show_popup(&handle, reminder); }).map_err(|e| e.to_string())
}

#[cfg(test)]
fn clamp_popup_position(position: PhysicalPosition<i32>, width: u32, height: u32, area: RECT) -> PhysicalPosition<i32> {
    let (x,y)=popup_layout::clamp([area.left,area.top,area.right,area.bottom],(width as i32,height as i32),(position.x,position.y),20);
    PhysicalPosition::new(x,y)
}

#[cfg(test)]
mod popup_layout_tests {
    use super::*;

    #[test]
    fn collapsed_batch_restores_only_current_pending_reminders() {
        let now = Utc::now();
        let due = (now - chrono::Duration::minutes(1)).to_rfc3339();
        let item = Reminder { id: "one".into(), title: "original".into(), note: String::new(), image_data: String::new(), priority: String::new(),
            due_at: due, status: "pending".into(), completed_at: None };
        let collapsed = vec![item.clone()];
        let mut current = item.clone(); current.title = "edited".into();
        let restored = restorable_collapsed(&collapsed, &[current.clone()], now);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].title, "edited");
        current.status = "done".into();
        assert!(restorable_collapsed(&collapsed, &[current.clone()], now).is_empty());
        current.status = "pending".into(); current.due_at = (now + chrono::Duration::hours(1)).to_rfc3339();
        assert!(restorable_collapsed(&collapsed, &[current], now).is_empty());
        assert!(restorable_collapsed(&collapsed, &[], now).is_empty());
    }

    #[test]
    fn expanding_clears_timer_and_consumes_batch_once() {
        let runtime = RuntimeState::default();
        let reminder = Reminder { id: "one".into(), title: "test".into(), note: String::new(), image_data: String::new(), priority: String::new(),
            due_at: Utc::now().to_rfc3339(), status: "pending".into(), completed_at: None };
        *runtime.collapsed_reminders.lock().unwrap() = vec![reminder];
        *runtime.collapsed_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(60));
        assert_eq!(take_collapsed_for_expansion(&runtime).unwrap().len(), 1);
        assert!(runtime.collapsed_until.lock().unwrap().is_none());
        assert!(take_collapsed_for_expansion(&runtime).unwrap().is_empty());
    }

    #[test]
    fn moving_a_card_never_reflows_other_cards() {
        for moved_by_user in [false, true] {
            for _ in 0..5 {
                assert!(!should_reflow_for_window_event(false, moved_by_user, false, false));
                assert!(!should_reflow_for_window_event(false, moved_by_user, false, true));
                assert!(!should_reflow_for_window_event(false, moved_by_user, true, false));
            }
        }
        assert!(!should_reflow_for_window_event(true, true, true, false));
        assert!(should_reflow_for_window_event(true, false, true, false));
    }

    fn fixture(anchor: &str, area: [i32; 4], slot: usize) -> ActivePopup {
        ActivePopup { reminder: Reminder { id: "layout-test".into(), title: "test".into(), note: String::new(),
            image_data: String::new(), priority: String::new(),
            due_at: "2099-01-01T00:00:00Z".into(), status: "pending".into(), completed_at: None },
            slot, moved_by_user: false, anchor: anchor.into(), area, scale: 1.0, width: 396, height: 260 }
    }

    #[test]
    fn reminders_saved_before_image_support_still_load() {
        let value: PersistedState = serde_json::from_str(r#"{
            "reminders":[{"id":"old","title":"旧提醒","note":"","dueAt":"2099-01-01T00:00:00Z","status":"pending"}],
            "settings":{}
        }"#).unwrap();
        assert_eq!(value.reminders[0].image_data, "");
        assert_eq!(value.reminders[0].priority, "");
        assert_eq!(value.settings.tomorrow_reminder_time, "09:00");
        assert_eq!(value.settings.popup_gap, 12);
        assert_eq!(value.settings.popup_margin, 20);
        assert_eq!(value.settings.collapse_minutes, 10);
        assert!(value.settings.popup_always_on_top);
        assert!(value.settings.priority_enabled);
        assert!(!value.settings.priority_sort);
    }

    #[test]
    fn new_settings_and_priority_survive_roundtrip_and_are_sanitized() {
        let mut value = PersistedState::default();
        value.settings.tomorrow_reminder_time = "23:59".into();
        value.settings.popup_gap = 0;
        value.settings.popup_margin = 120;
        value.settings.collapse_minutes = 45;
        value.settings.popup_always_on_top = false;
        value.reminders.push(fixture("bottom-right", [0,0,1920,1040], 0).reminder);
        value.reminders[0].priority = "urgent".into();
        let text = serde_json::to_string(&value).unwrap();
        let mut saved = sanitize(serde_json::from_str(&text).unwrap());
        assert_eq!(saved.reminders[0].priority, "urgent");
        assert_eq!(saved.settings.tomorrow_reminder_time, "23:59");
        assert_eq!(saved.settings.popup_gap, 0);
        assert_eq!(saved.settings.popup_margin, 120);
        assert_eq!(saved.settings.collapse_minutes, 45);
        assert!(!saved.settings.popup_always_on_top);
        saved.settings.tomorrow_reminder_time = "24:00".into();
        saved.settings.popup_gap = 999;
        saved.settings.popup_margin = 999;
        saved.settings.collapse_minutes = 0;
        saved.reminders[0].priority = "invalid".into();
        let safe = sanitize(saved);
        assert_eq!(safe.settings.tomorrow_reminder_time, "09:00");
        assert_eq!(safe.settings.popup_gap, 64);
        assert_eq!(safe.settings.popup_margin, 120);
        assert_eq!(safe.settings.collapse_minutes, 1);
        assert!(!safe.settings.popup_always_on_top);
        assert_eq!(safe.reminders[0].priority, "");
        assert!(!valid_clock("苹方"));
    }

    #[test]
    fn configurable_margin_anchors_to_work_area() {
        let area=[-1920,0,0,1040];
        assert_eq!(popup_layout::arrange(area,"bottom-left",&[(396,260)],4,0,false,48).0[0],(-1920,780));
        assert_eq!(popup_layout::arrange(area,"bottom-left",&[(396,260)],4,36,false,48).0[0],(-1884,744));
        let (p,_)=popup_layout::arrange(area,"bottom-right",&[(396,260);2],4,20,false,48);
        assert_eq!(p[0].1-(p[1].1+260),4);
    }

    #[test]
    fn sanitize_keeps_supported_images_and_rejects_other_data_urls() {
        let mut value = PersistedState::default();
        value.reminders.push(Reminder { id: "safe".into(), title: "safe".into(), note: String::new(),
            image_data: "data:image/webp;base64,AAAA".into(), priority: String::new(), due_at: "2099-01-01T00:00:00Z".into(),
            status: "pending".into(), completed_at: None });
        value.reminders.push(Reminder { id: "unsafe".into(), title: "unsafe".into(), note: String::new(),
            image_data: "data:image/svg+xml;base64,AAAA".into(), priority: String::new(), due_at: "2099-01-01T00:00:00Z".into(),
            status: "pending".into(), completed_at: None });
        let safe = sanitize(value);
        assert_eq!(safe.reminders[0].image_data, "data:image/webp;base64,AAAA");
        assert!(safe.reminders[1].image_data.is_empty());
    }

    #[test]
    fn each_anchor_and_monitor_has_its_own_queue() {
        let area = [0, 0, 2560, 1400];
        let mut active = HashMap::new();
        active.insert("existing".into(), fixture("bottom-right", area, 0));
        for anchor in VALID_POSITIONS {
            assert_eq!(next_popup_slot(&active, anchor, area), if anchor == "bottom-right" { 1 } else { 0 }, "{anchor}");
        }
        assert_eq!(next_popup_slot(&active, "bottom-right", [-1920, 0, 0, 1040]), 0);
        active.get_mut("existing").unwrap().moved_by_user = true;
        assert_eq!(next_popup_slot(&active, "bottom-right", area), 1);
    }

    #[test]
    fn all_four_first_cards_use_their_own_anchor() {
        for anchor in VALID_POSITIONS {
            let p=popup_layout::arrange([0,0,2560,1400],anchor,&[(396,260)],12,20,false,48).0[0];
            assert_eq!(p,(if anchor.ends_with("left"){20}else{2144},if anchor.starts_with("top"){20}else{1120}));
        }
    }

    #[test]
    fn same_group_uses_previous_actual_heights_and_gap() {
        for anchor in VALID_POSITIONS {
            let (p,_)=popup_layout::arrange([0,0,2560,1400],anchor,&[(396,260),(396,330)],12,20,false,48);
            if anchor.starts_with("top"){assert_eq!(p[1].1-(p[0].1+260),12);}else{assert_eq!(p[0].1-(p[1].1+330),12);}
        }
    }

    #[test]
    fn legacy_positions_migrate_and_new_overflow_roundtrips() {
        for old in ["top-center","bottom-center","center-left","center-right","center","invalid"] {
            let value:PersistedState=serde_json::from_value(serde_json::json!({"settings":{"popupPosition":old}})).unwrap();
            let saved=sanitize(value);assert_eq!(saved.settings.popup_position,"bottom-right");assert_eq!(saved.settings.popup_overflow,"smart");
        }
        for corner in VALID_POSITIONS {
            for mode in ["smart","overlap"] {
                let value:PersistedState=serde_json::from_value(serde_json::json!({"settings":{"popupPosition":corner,"popupOverflow":mode}})).unwrap();
                let saved=sanitize(serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap());
                assert_eq!(saved.settings.popup_position,corner);assert_eq!(saved.settings.popup_overflow,mode);
            }
        }
        let mut invalid=PersistedState::default();invalid.settings.popup_overflow="invalid".into();assert_eq!(sanitize(invalid).settings.popup_overflow,"smart");
    }

    #[test]
    fn atomic_state_write_replaces_complete_file_and_cleans_failed_temporary_file() {
        let dir=std::env::temp_dir().join(format!("jishiflow-atomic-test-{}-{}",std::process::id(),Utc::now().timestamp_nanos_opt().unwrap()));
        fs::create_dir(&dir).unwrap();let path=dir.join("state.json");
        write_state_file(&path,b"old").unwrap();write_state_file(&path,b"new").unwrap();assert_eq!(fs::read(&path).unwrap(),b"new");
        assert!(write_state_file(&dir,b"fail").is_err());assert_eq!(fs::read(&path).unwrap(),b"new");
        assert_eq!(fs::read_dir(&dir).unwrap().count(),1);fs::remove_file(path).unwrap();fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn dragged_popup_stays_put_unless_it_would_leave_work_area() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        assert_eq!(clamp_popup_position(PhysicalPosition::new(100, 100), 396, 430, area), PhysicalPosition::new(100, 100));
        assert_eq!(clamp_popup_position(PhysicalPosition::new(1500, 800), 396, 430, area), PhysicalPosition::new(1500, 590));
    }

    #[test]
    fn negative_monitor_coordinates_and_small_work_areas_are_supported() {
        let left_monitor = RECT { left: -1920, top: -100, right: 0, bottom: 940 };
        assert_eq!(clamp_popup_position(PhysicalPosition::new(-1900, 100), 396, 430, left_monitor), PhysicalPosition::new(-1900, 100));
        let tiny = RECT { left: 0, top: 0, right: 300, bottom: 200 };
        assert_eq!(clamp_popup_position(PhysicalPosition::new(-10, -10), 500, 500, tiny), PhysicalPosition::new(0, 0));
    }
}

#[tauri::command]
fn popup_resize(app: AppHandle, window: WebviewWindow, height: f64) {
    let placement = app.state::<RuntimeState>().active.lock().ok()
        .and_then(|active| active.get(window.label()).cloned());
    let scale = placement.as_ref().map(|item| item.scale)
        .unwrap_or_else(|| popup_scale(load_from_disk(&app).settings.popup_size));
    let width = (396.0 * scale).round() as u32;
    let physical_height = (height.clamp(220.0,430.0) * scale).round() as u32;
    let requested = PhysicalSize::new(width,physical_height);
    // Only the explicit size command resizes this window, and only if dimensions changed.
    if window.inner_size().ok() != Some(requested) { let _ = window.set_size(Size::Physical(requested)); }
    let actual = window.outer_size().unwrap_or(requested);
    if let Some(item) = placement {
        let area = window_area(&window,item.area);
        if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
            if let Some(current)=active.get_mut(window.label()) { current.width=actual.width as i32;current.height=actual.height as i32;current.area=area; }
        }
        if !item.moved_by_user { reflow_popup_group(&app,&item.anchor,area); }
        else if let Ok(position)=window.outer_position() {
            let margin=load_from_disk(&app).settings.popup_margin as i32;
            let (x,y)=popup_layout::clamp(area,(actual.width as i32,actual.height as i32),(position.x,position.y),margin);
            if position != PhysicalPosition::new(x,y) { let _=window.set_position(Position::Physical(PhysicalPosition::new(x,y))); }
        }
    }
}

#[tauri::command]
fn popup_raise(window: WebviewWindow) -> Result<(),String> { show_popup_without_activation(&window) }

#[tauri::command]
fn popup_start_drag(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let previous = app.state::<RuntimeState>().active.lock().ok().and_then(|mut active| {
        active.get_mut(window.label()).map(|item| {let previous=item.clone();item.moved_by_user=true;previous})
    });
    if let Err(error)=window.start_dragging() {
        if let Some(previous)=previous { if let Ok(mut active)=app.state::<RuntimeState>().active.lock() { active.insert(window.label().into(),previous); } }
        return Err(error.to_string());
    }
    // A manual card keeps its former automatic slot vacant until a card is dismissed.
    // Reflowing here makes every other card jump as soon as the drag begins.
    Ok(())
}

fn dispatch_due_reminders(app: &AppHandle) {
        if let Ok(mut collapsed) = app.state::<RuntimeState>().collapsed_until.lock() {
            if collapsed.is_some_and(|until| until > Instant::now()) { return; }
            *collapsed = None;
        }
        if let Ok(mut reminders) = app.state::<RuntimeState>().collapsed_reminders.lock() {
            if !reminders.is_empty() { reminders.clear(); set_expand_menu_enabled(app, false); }
        }
        let state = load_from_disk(app);
        if state.settings.popup_display_mode == "single" {
            let reconcile_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                let current = load_from_disk(&reconcile_app);
                single_popup::reconcile(&reconcile_app, &current);
            });
        }
        let now = Utc::now();
        let now_instant = Instant::now();
        if let Ok(mut cooldowns) = app.state::<RuntimeState>().cooldowns.lock() {
            cooldowns.retain(|_, until| *until > now_instant);
        }
        let active_keys = app.state::<RuntimeState>().active.lock().map(|active| active.values().map(|item| popup_key(&item.reminder)).collect::<Vec<_>>()).unwrap_or_default();
        let mut due = state.reminders.into_iter().filter(|item| {
            if item.status == "done" || !DateTime::parse_from_rfc3339(&item.due_at).map(|due| due.with_timezone(&Utc) <= now).unwrap_or(false) {
                return false;
            }
            let key = format!("{}|{}", item.id, item.due_at);
            !active_keys.contains(&key) && app.state::<RuntimeState>().cooldowns.lock().map(|cooldowns| !cooldowns.contains_key(&key)).unwrap_or(false)
        }).collect::<Vec<_>>();
        due.sort_by_key(|item| item.due_at.clone());
        for reminder in due {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let label = popup_label(&reminder);
                if let Err(_error) = show_popup(&handle, reminder) { hide_popup(&handle, &label); }
            });
        }
}

fn start_scheduler(app: AppHandle) {
    thread::spawn(move || loop {
        dispatch_due_reminders(&app);
        thread::sleep(Duration::from_secs(1));
    });
}

pub fn run() {
    tauri::Builder::default()
        .manage(RuntimeState::default())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .invoke_handler(tauri::generate_handler![
            state_load, state_save, popup_get, popup_close, popup_collapse_all, popup_complete, popup_disable, popup_snooze,
            single_popup::single_get, single_popup::single_reorder, single_popup::single_remove_preview,
            popup_update, window_show, popup_test, popup_preview, popup_resize, popup_start_drag, popup_raise
        ])
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                window.set_icon(tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?)?;
            }
            let open_item = MenuItemBuilder::with_id("open", "打开及时提醒").build(app)?;
            let collapse_item = MenuItemBuilder::with_id("collapse_all", "收起全部提醒（按设置时间）").build(app)?;
            let expand_item = MenuItemBuilder::with_id("expand_all", "展开通知").enabled(false).build(app)?;
            *app.state::<RuntimeState>().expand_item.lock().map_err(|error| std::io::Error::other(error.to_string()))? = Some(expand_item.clone());
            let enabled = app.autolaunch().is_enabled().unwrap_or(false);
            let autostart_item = CheckMenuItemBuilder::with_id("autostart", "开机自动启动").checked(enabled).build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "退出").build(app)?;
            let menu = MenuBuilder::new(app).items(&[&open_item, &collapse_item, &expand_item, &autostart_item, &quit_item]).build()?;
            let autostart_for_menu = autostart_item.clone();
            TrayIconBuilder::new()
                .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?)
                .tooltip("及时提醒 · 正在后台运行")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => show_main(app),
                    "collapse_all" => { let _ = collapse_all_popups(app); }
                    "expand_all" => { let _ = expand_collapsed_popups(app); }
                    "autostart" => {
                        if autostart_for_menu.is_checked().unwrap_or(false) { let _ = app.autolaunch().enable(); }
                        else { let _ = app.autolaunch().disable(); }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    match event {
                        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                        | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => show_main(tray.app_handle()),
                        _ => {}
                    }
                })
                .build(app)?;
            start_scheduler(app.handle().clone());
            agent_control::start(app.handle().clone())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            } else if window.label() == single_popup::LABEL {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close(); single_popup::dismiss(window.app_handle());
                }
            } else if window.label().starts_with("reminder-popup-") {
                let app=window.app_handle();
                if matches!(event,tauri::WindowEvent::Destroyed) {
                    if app.state::<RuntimeState>().suppressed_destroy.lock().map(|mut values| values.remove(window.label())).unwrap_or(false) { return; }
                    let removed=app.state::<RuntimeState>().active.lock().ok().and_then(|mut active|active.remove(window.label()));
                    if let Some(item)=removed { reflow_popup_group(app,&item.anchor,item.area); }
                } else if matches!(event,tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)) {
                    let is_resize = matches!(event, tauri::WindowEvent::Resized(_));
                    if let Some(webview)=app.get_webview_window(window.label()) {
                        let previous=app.state::<RuntimeState>().active.lock().ok().and_then(|active|active.get(window.label()).cloned());
                        if let Some(previous)=previous {
                            let area=window_area(&webview,previous.area);
                            let size=webview.outer_size().ok();
                            let mut changed=false;
                            if let Ok(mut active)=app.state::<RuntimeState>().active.lock() {
                                let arrival_slot=if area!=previous.area { Some(next_popup_slot(&active,&previous.anchor,area)) }else{None};
                                if let Some(item)=active.get_mut(window.label()) {
                                    if let Some(slot)=arrival_slot { item.slot=slot; }
                                    if let Some(size)=size { changed=item.width!=size.width as i32 || item.height!=size.height as i32;item.width=size.width as i32;item.height=size.height as i32; }
                                    item.area=area;
                                }
                            }
                            if should_reflow_for_window_event(is_resize, previous.moved_by_user, changed, area!=previous.area) {
                                if area!=previous.area { reflow_popup_group(app,&previous.anchor,previous.area); }
                                reflow_popup_group(app,&previous.anchor,area);
                            }
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run 及时提醒");
}
