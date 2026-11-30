use super::*;
pub(crate) const LABEL: &str = "single-reminders";
fn synthetic(id: &str) -> bool {
    id.starts_with("__preview__") || id == "__test__"
}
fn due(item: &Reminder) -> bool {
    item.status == "pending"
        && DateTime::parse_from_rfc3339(&item.due_at)
            .is_ok_and(|time| time.with_timezone(&Utc) <= Utc::now())
}
fn ordered(mut values: Vec<Reminder>, saved: &[String]) -> Vec<Reminder> {
    values.sort_by(|a, b| {
        let ai = saved
            .iter()
            .position(|id| id == &a.id)
            .unwrap_or(usize::MAX);
        let bi = saved
            .iter()
            .position(|id| id == &b.id)
            .unwrap_or(usize::MAX);
        ai.cmp(&bi)
            .then_with(|| {
                DateTime::parse_from_rfc3339(&a.due_at)
                    .ok()
                    .cmp(&DateTime::parse_from_rfc3339(&b.due_at).ok())
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    values
}
// Keep saved IDs which have not yet been dispatched during startup.
fn merge_order(saved: &[String], current: &[String]) -> Vec<String> {
    if saved.is_empty() { return Vec::new(); }
    let mut result = saved.to_vec();
    for id in current { if !result.contains(id) { result.push(id.clone()); } }
    result
}
fn items(app: &AppHandle) -> Vec<Reminder> {
    let runtime = app.state::<RuntimeState>();
    let values = runtime
        .active
        .lock()
        .map(|active| active.values().map(|item| item.reminder.clone()).collect())
        .unwrap_or_default();
    let saved = load_from_disk(app).settings.popup_order;
    let mut order = runtime.single_order.lock().unwrap();
    let source = merge_order(&saved, &order);
    let result = ordered(values, &source);
    *order = result.iter().map(|item| item.id.clone()).collect();
    result
}
pub(crate) fn position(app: &AppHandle, settings: &Settings, force: bool) {
    if !force {
        return;
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        let work = work_area();
        let area = window_area(&window, [work.left, work.top, work.right, work.bottom]);
        if let Ok(size) = window.outer_size() {
            let (positions, _) = popup_layout::arrange(
                area,
                &settings.popup_position,
                &[(size.width as i32, size.height as i32)],
                settings.popup_gap as i32,
                settings.popup_margin as i32,
                false,
                48,
            );
            if let Some(&(x, y)) = positions.first() {
                let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
            }
        }
    }
}
pub(crate) fn show(
    app: &AppHandle,
    reminder: Reminder,
    show_now: bool,
    state: &PersistedState,
) -> Result<(), String> {
    let label = popup_label(&reminder);
    let window = if let Some(window) = app.get_webview_window(LABEL) {
        window
    } else {
        let work = work_area();
        let dpi = app
            .get_webview_window("main")
            .and_then(|window| window.available_monitors().ok())
            .and_then(|monitors| {
                monitors.into_iter().find(|monitor| {
                    let area = monitor.work_area();
                    area.position.x == work.left && area.position.y == work.top
                })
            })
            .map(|monitor| monitor.scale_factor())
            .unwrap_or(1.0);
        let width = ((work.right - work.left) as f64 / dpi * 0.85)
            .min(680.0)
            .max(200.0);
        let height = ((work.bottom - work.top) as f64 / dpi * 0.85)
            .min(640.0)
            .max(180.0);
        WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("single.html".into()))
            .title("及时提醒 · 集中提醒")
            .inner_size(width, height)
            .min_inner_size(200.0, 180.0)
            .decorations(true)
            .resizable(true)
            .always_on_top(state.settings.popup_always_on_top)
            .focused(false)
            .skip_taskbar(true)
            .visible(false)
            .build()
            .map_err(|e| e.to_string())?
    };
    let _ = window.set_icon(
        tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))
            .map_err(|error| error.to_string())?,
    );
    let first = app
        .state::<RuntimeState>()
        .active
        .lock()
        .map(|active| active.is_empty())
        .unwrap_or(true);
    let work = work_area();
    let runtime = app.state::<RuntimeState>();
    {
        let mut active = runtime.active.lock().map_err(|e| e.to_string())?;
        let slot = active.len();
        active.insert(
            label,
            ActivePopup {
                reminder,
                slot,
                moved_by_user: false,
                anchor: state.settings.popup_position.clone(),
                area: [work.left, work.top, work.right, work.bottom],
                scale: 1.0,
                width: 680,
                height: 640,
            },
        );
    }
    let _ = items(app);
    if first {
        position(app, &state.settings, true);
    }
    if show_now {
        show_popup_without_activation(&window)?;
    }
    let _ = app.emit("single-reminders-changed", ());
    Ok(())
}
pub(crate) fn refresh(app: &AppHandle) {
    let values = items(app);
    if values.is_empty() {
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    } else {
        let _ = app.emit("single-reminders-changed", ());
    }
}
pub(crate) fn remove_id(app: &AppHandle, id: &str) {
    if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
        active.retain(|_, item| item.reminder.id != id);
    }
    refresh(app);
}
pub(crate) fn dismiss(app: &AppHandle) {
    let runtime = app.state::<RuntimeState>();
    let values = runtime
        .active
        .lock()
        .map(|mut active| {
            active
                .drain()
                .map(|(_, item)| item.reminder)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if let Ok(mut cooldowns) = runtime.cooldowns.lock() {
        for item in values {
            cooldowns.insert(popup_key(&item), Instant::now() + Duration::from_secs(60));
        }
    }
    if let Ok(mut order) = runtime.single_order.lock() {
        order.clear();
    }
    refresh(app);
}
pub(crate) fn reconcile(app: &AppHandle, state: &PersistedState) {
    if state.settings.popup_display_mode != "single" {
        return;
    }
    let mut changed = false;
    if let Ok(mut active) = app.state::<RuntimeState>().active.lock() {
        active.retain(|_, item| {
            if synthetic(&item.reminder.id) {
                return true;
            }
            let current = state.reminders.iter().find(|saved| {
                saved.id == item.reminder.id && saved.due_at == item.reminder.due_at && due(saved)
            });
            if let Some(current) = current {
                if current.title != item.reminder.title
                    || current.note != item.reminder.note
                    || current.priority != item.reminder.priority
                    || current.image_data != item.reminder.image_data
                {
                    changed = true;
                    item.reminder = current.clone();
                }
                true
            } else {
                changed = true;
                false
            }
        });
    }
    if changed {
        refresh(app);
    }
}
pub(crate) fn migrate(
    app: &AppHandle,
    before: &PersistedState,
    after: &PersistedState,
) -> Result<(), String> {
    let runtime = app.state::<RuntimeState>();
    let snapshot = runtime.active.lock().map_err(|e| e.to_string())?.clone();
    let mut values = snapshot
        .values()
        .map(|item| item.reminder.clone())
        .collect::<Vec<_>>();
    values.retain(|item| {
        synthetic(&item.id)
            || after.reminders.iter().any(|current| {
                current.id == item.id && current.due_at == item.due_at && due(current)
            })
    });
    values = ordered(values, &after.settings.popup_order);
    // Build target windows hidden before removing the old presentation.
    let mut created: Vec<String> = Vec::new();
    let discard_created = |labels: &[String]| {
        for label in labels {
            if let Some(window) = app.get_webview_window(label) {
                // A delayed destroy must not remove the restored single-window runtime entry.
                if label.starts_with("reminder-popup-") {
                    if let Ok(mut suppressed) = runtime.suppressed_destroy.lock() { suppressed.insert(label.clone()); }
                }
                let _ = window.destroy();
            }
        }
    };
    for item in &values {
        let target = if after.settings.popup_display_mode == "single" {
            LABEL.into()
        } else {
            popup_label(item)
        };
        let existed = app.get_webview_window(&target).is_some();
        if let Err(error) = show_popup_with_layout(app, item.clone(), false) {
            discard_created(&created);
            *runtime.active.lock().map_err(|e| e.to_string())? = snapshot;
            return Err(format!("切换提醒方式失败，请重试：{error}"));
        }
        if !existed && !created.contains(&target) {
            created.push(target);
        }
    }
    let keep = values.iter().map(popup_label).collect::<Vec<_>>();
    runtime
        .active
        .lock()
        .map_err(|e| e.to_string())?
        .retain(|label, _| keep.contains(label));
    if before.settings.popup_display_mode == "single" {
        if let Some(window) = app.get_webview_window(LABEL) {
            if let Err(error) = window.destroy() {
                discard_created(&created);
                *runtime.active.lock().map_err(|e| e.to_string())? = snapshot;
                return Err(error.to_string());
            }
        }
    } else {
        for label in snapshot.keys() {
            if let Some(window) = app.get_webview_window(label) {
                runtime
                    .suppressed_destroy
                    .lock()
                    .map_err(|e| e.to_string())?
                    .insert(label.clone());
                let _ = window.destroy();
            }
        }
    }
    if after.settings.popup_display_mode == "single" {
        let _ = items(app);
        position(app, &after.settings, true);
        if let Some(window) = app.get_webview_window(LABEL) {
            show_popup_without_activation(&window)?;
        }
        refresh(app);
    } else {
        for item in &values {
            if let Some(window) = app.get_webview_window(&popup_label(item)) {
                show_popup_without_activation(&window)?;
            }
        }
        reflow_all_popups(app, &after.settings, false);
    }
    Ok(())
}
#[tauri::command]
pub(crate) fn single_get(app: AppHandle) -> Vec<Reminder> {
    items(&app)
}
#[tauri::command]
pub(crate) fn single_remove_preview(app: AppHandle, id: String) {
    if id.starts_with("__preview__") {
        remove_id(&app, &id);
    }
}
#[tauri::command]
pub(crate) fn single_reorder(app: AppHandle, ids: Vec<String>) -> Result<Vec<Reminder>, String> {
    let values = items(&app);
    let valid = ids.len() == values.len()
        && ids
            .iter()
            .enumerate()
            .all(|(i, id)| !ids[..i].contains(id) && values.iter().any(|item| &item.id == id));
    if !valid {
        return Err("提醒列表已更新，请重新排序".into());
    }
    let mut state = load_from_disk(&app);
    if state.settings.popup_display_mode != "single" {
        return Err("当前不是单窗口提醒".into());
    }
    state.settings.popup_order = ids.iter().filter(|id| !synthetic(id)).cloned().collect();
    save_to_disk(&app, state)?;
    *app.state::<RuntimeState>()
        .single_order
        .lock()
        .map_err(|e| e.to_string())? = ids;
    let result = items(&app);
    let _ = app.emit("single-reminders-changed", ());
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: &str, time: &str) -> Reminder {
        Reminder {
            id: id.into(),
            title: id.into(),
            note: String::new(),
            image_data: String::new(),
            priority: String::new(),
            due_at: time.into(),
            status: "pending".into(),
            completed_at: None,
        }
    }
    #[test]
    fn incremental_startup_keeps_saved_ids_not_yet_shown() {
        let saved=vec!["c".into(),"a".into(),"b".into()];let mut current=Vec::new();let mut values=Vec::new();
        for id in ["a","b","c"] {
            values.push(item(id,"2020-01-01T00:00:00Z"));
            current=ordered(values.clone(),&merge_order(&saved,&current)).iter().map(|item|item.id.clone()).collect();
        }
        assert_eq!(current,saved);
        assert!(merge_order(&[],&current).is_empty());
    }
    #[test]
    fn default_order_uses_instants_then_stable_id() {
        let values = vec![
            item("b", "2020-01-01T08:00:00+08:00"),
            item("a", "2020-01-01T00:00:00Z"),
            item("c", "2020-01-01T01:00:00Z"),
        ];
        assert_eq!(
            ordered(values, &[])
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
    }
    #[test]
    fn manual_order_survives_new_and_removed_items() {
        let values = vec![
            item("a", "2020-01-01T00:00:00Z"),
            item("b", "2020-01-01T01:00:00Z"),
            item("new", "2019-01-01T00:00:00Z"),
        ];
        let saved = vec!["gone".into(), "b".into(), "a".into()];
        assert_eq!(
            ordered(values, &saved)
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a", "new"]
        );
    }
    #[test]
    fn roundtrip_retains_manual_order_without_changing_reminders() {
        let reminders = vec![
            item("a", "2020-01-01T00:00:00Z"),
            item("b", "2020-01-01T01:00:00Z"),
        ];
        let before = serde_json::to_value(&reminders).unwrap();
        let mut state = PersistedState::default();
        state.reminders = reminders;
        state.settings.popup_display_mode = "single".into();
        state.settings.popup_order = vec!["b".into(), "a".into(), "b".into(), "unknown".into()];
        let safe = sanitize(state);
        let decoded: PersistedState =
            serde_json::from_slice(&serde_json::to_vec(&safe).unwrap()).unwrap();
        assert_eq!(decoded.settings.popup_order, vec!["b", "a"]);
        assert_eq!(serde_json::to_value(&decoded.reminders).unwrap(), before);
        assert_eq!(decoded.settings.popup_display_mode, "single");
    }
    #[test]
    fn done_and_future_reminders_are_pruned_from_saved_order() {
        let mut state = PersistedState::default();
        let mut done = item("done", "2020-01-01T00:00:00Z");
        done.status = "done".into();
        state.reminders = vec![
            done,
            item("future", "2099-01-01T00:00:00Z"),
            item("due", "2020-01-01T00:00:00Z"),
        ];
        state.settings.popup_order = vec!["done".into(), "future".into(), "due".into()];
        assert_eq!(sanitize(state).settings.popup_order, vec!["due"]);
    }
    #[test]
    fn old_settings_default_to_multi_and_sanitize_order() {
        let state: PersistedState =
            serde_json::from_str(r#"{"settings":{},"reminders":[]}"#).unwrap();
        assert_eq!(state.settings.popup_display_mode, "multi");
        let mut state = state;
        state.settings.popup_display_mode = "bad".into();
        state.settings.popup_order = vec!["missing".into(), "missing".into()];
        let safe = sanitize(state);
        assert_eq!(safe.settings.popup_display_mode, "multi");
        assert!(safe.settings.popup_order.is_empty());
    }
}
