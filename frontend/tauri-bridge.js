(() => {
  const api = window.parent && window.parent !== window ? window.parent.__TAURI__ : window.__TAURI__;
  const { invoke } = api.core;
  const { listen } = api.event;
  const unlisteners = new Set();
  let unloading = false;
  function subscribe(name, callback) {
    return listen(name, event => callback(event.payload)).then(unlisten => {
      if (unloading) unlisten(); else unlisteners.add(unlisten);
      return () => { if (unlisteners.delete(unlisten)) unlisten(); };
    });
  }
  window.addEventListener('beforeunload', () => { unloading = true; unlisteners.forEach(unlisten => unlisten()); unlisteners.clear(); });
  const embedded = !!(window.parent && window.parent !== window && window.location?.search && new URLSearchParams(window.location.search).has("item"));
  const itemId = embedded ? new URLSearchParams(location.search).get("item") : null;
  const closeDetail = () => window.parent.postMessage({ type: "jishi-detail-close" }, location.origin);
  const finish = promise => promise.then(value => { if (embedded) closeDetail(); return value; });
  window.jishi = {
    getSingleReminders: () => invoke("single_get"),
    reorderSingle: ids => invoke("single_reorder", { ids }),
    removePreview: id => invoke("single_remove_preview", { id }),
    onSingleChanged: callback => subscribe("single-reminders-changed", callback),
    loadState: () => invoke("state_load"),
    saveState: (state) => invoke("state_save", { state }),
    onStateChanged: (callback) => subscribe("state-changed", callback),
    getPopupReminder: () => invoke("popup_get", { id: itemId }),
    onPopupChanged: (callback) => subscribe("popup-changed", callback),
    closePopup: () => embedded ? Promise.resolve(closeDetail()) : invoke("popup_close"),
    collapseAllPopups: () => invoke("popup_collapse_all"),
    completeReminder: (id) => finish(invoke("popup_complete", { id })),
    disableReminder: (id) => finish(invoke("popup_disable", { id })),
    snoozeReminder: (id, dueAt) => finish(invoke("popup_snooze", { id, dueAt })),
    updateFromPopup: (id, title, note, priority) => invoke("popup_update", { id, title, note, priority: priority ?? null }),
    showMainWindow: () => invoke("window_show"),
    testReminder: () => invoke("popup_test"),
    previewReminder: () => invoke("popup_preview"),
    resizePopup: (height) => embedded ? Promise.resolve() : invoke("popup_resize", { height }),
    startPopupDrag: () => embedded ? Promise.resolve() : invoke("popup_start_drag"),
    raisePopup: () => invoke("popup_raise"),
  };
})();
