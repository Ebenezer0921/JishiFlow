let state = { reminders: [], settings: { defaultSnooze: 10, popupSize: 3, textSize: 3, popupFont: "system", popupTransparency: 0, searchScope: "all", searchHighlightSeconds: 3, previewSeconds: 5 } };
let currentView = "pending";
let editingId = null;
let editorComposing = false;
let batchRows = [];
let editorImageData = "";
const editorDraftKey = "jishi-reminder-new-draft-v1";
let editorDefaultDue = "";
let draftTimer = null;
function readEditorDraft() {
  try { const draft = JSON.parse(localStorage.getItem(editorDraftKey) || "null"); return draft && typeof draft === "object" ? draft : null; }
  catch { return null; }
}
function saveEditorDraft() {
  clearTimeout(draftTimer);
  if (editingId || $("#editorOverlay").classList.contains("hidden")) return;
  const draft = { title: $("#titleInput").value, dueAt: $("#dueInput").value, priority: $("#priorityInput").value, note: $("#noteInput").value, imageData: editorImageData };
  const hasChanges = !!(draft.title || draft.note || draft.priority || draft.imageData || draft.dueAt !== editorDefaultDue);
  try {
    if (hasChanges) localStorage.setItem(editorDraftKey, JSON.stringify(draft));
    else localStorage.removeItem(editorDraftKey);
    $("#editorDraftStatus").classList.toggle("hidden", !hasChanges);
    $("#editorDraftStatus").textContent = "未保存内容已暂存，下次新建时会恢复。";
  } catch {
    $("#editorDraftStatus").classList.remove("hidden");
    $("#editorDraftStatus").textContent = "暂存失败，请检查本机可用空间。";
  }
}
function queueEditorDraft() { clearTimeout(draftTimer); draftTimer = setTimeout(saveEditorDraft, 250); }
window.addEventListener("beforeunload", saveEditorDraft);
const priorityNames = { urgent: "紧急", medium: "中等", normal: "一般" };
const priorityRank = { urgent: 0, medium: 1, normal: 2 };
function priorityMarkup(item) { return state.settings.priorityEnabled !== false && priorityNames[item.priority] ? '<span class="priority-badge priority-' + item.priority + '">' + priorityNames[item.priority] + '</span>' : ''; }
const reminderIcon = '<svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true" focusable="false"><path d="M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M10 21h4"/></svg>';
const positionNames = { "top-left": "左上", "top-right": "右上", "bottom-left": "左下", "bottom-right": "右下" };
const sizeNames = ["", "很小", "较小", "标准", "较大", "很大"];
const $ = (selector) => document.querySelector(selector);
const $$ = (selector) => [...document.querySelectorAll(selector)];
function toLocalInput(date) { return new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16); }
function formatDue(value) {
  const date = new Date(value), now = new Date();
  const clock = new Intl.DateTimeFormat("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false }).format(date);
  if (date.toDateString() === now.toDateString()) return `今天 ${clock}`;
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  if (date.toDateString() === tomorrow.toDateString()) return `明天 ${clock}`;
  return new Intl.DateTimeFormat("zh-CN", { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit", hour12: false }).format(date);
}
function escapeHtml(value) { return String(value || "").replace(/[&<>'"]/g, (char) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "'": "&#39;", '"': "&quot;" })[char]); }
function isSupportedImageData(value) { return typeof value === "string" && /^data:image\/(png|jpeg|webp);base64,/.test(value) && value.length <= 1200000; }
function renderEditorImage() {
  const hasImage = isSupportedImageData(editorImageData);
  $("#imageDropZone").classList.toggle("hidden", hasImage);
  $("#imagePreview").classList.toggle("hidden", !hasImage);
  $("#imagePreviewContent").src = hasImage ? editorImageData : "";
}
async function encodeReminderImage(file) {
  if (!file || !(/^image\/(png|jpeg|webp)$/i.test(file.type) || (!file.type && /\.(png|jpe?g|webp)$/i.test(file.name || '')))) throw new Error("请选择 PNG、JPG 或 WebP 图片");
  if (file.size > 20 * 1024 * 1024) throw new Error("原图片不能超过 20 MB");
  const bitmap = await createImageBitmap(file);
  try {
    const maxEdge = 1280;
    const scale = Math.min(1, maxEdge / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(bitmap.width * scale));
    canvas.height = Math.max(1, Math.round(bitmap.height * scale));
    canvas.getContext("2d").drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    for (const quality of [0.84, 0.72, 0.6, 0.48]) {
      const encoded = canvas.toDataURL("image/webp", quality);
      if (encoded.length <= 1150000) return encoded;
    }
    throw new Error("压缩后图片仍然过大，请换一张尺寸较小的图片");
  } finally {
    bitmap.close();
  }
}
let imageOperation = 0;
let imageBusy = false;
function syncSaveButton() { $('#reminderForm .save-button').disabled = saveBusy || imageBusy; }
function invalidateEditorImage() { imageOperation++; imageBusy = false; syncSaveButton(); }
async function setEditorImage(file) {
  if (saveBusy || $('#editorOverlay').classList.contains('hidden')) return;
  const operation = ++imageOperation;
  const status = $("#imageStatus");
  status.textContent = "正在处理图片…";
  imageBusy = true; syncSaveButton();
  try {
    const encoded = await encodeReminderImage(file);
    if (operation !== imageOperation || $('#editorOverlay').classList.contains('hidden')) return;
    editorImageData = encoded;
    renderEditorImage();
    saveEditorDraft();
    status.textContent = "图片已添加，仅保存在本机并随备份导出";
  } catch (error) {
    if (operation === imageOperation) status.textContent = error.message || "图片处理失败，原图片仍然保留";
  } finally {
    if (operation === imageOperation) { imageBusy = false; syncSaveButton(); }
  }
}
async function addEditorImageFiles(files) {
  if (saveBusy) return;
  if (files.length !== 1) { $('#imageStatus').textContent = files.length ? '一次添加一张图片' : '未读取到图片文件，请重试'; return; }
  await setEditorImage(files[0]);
}
function isFileDrag(event) { return Array.from(event.dataTransfer?.types || []).includes('Files'); }
function refreshSearchResults() {
  const query = $("#searchInput").value.trim().toLocaleLowerCase();
  $("#clearSearch").classList.toggle("hidden", !query);
  if (!query) { $("#searchResults").classList.add("hidden"); $("#searchResults").innerHTML = ""; return; }
  const searchNotes = (state.settings.searchScope || "all") === "all";
  const preferredStatus = currentView === "done" ? "done" : "pending";
  const matches = state.reminders
    .filter((item) => item.title.toLocaleLowerCase().includes(query) || (searchNotes && (item.note || "").toLocaleLowerCase().includes(query)))
    .sort((a, b) => Number(b.status === preferredStatus) - Number(a.status === preferredStatus) || (state.settings.prioritySort ? (priorityRank[a.priority] ?? 3) - (priorityRank[b.priority] ?? 3) : 0))
    .slice(0, 30);
  $("#searchResults").innerHTML = matches.length ? matches.map((item) => `<button class="search-result" data-search-id="${escapeHtml(item.id)}"><strong>${escapeHtml(item.title)}</strong>${priorityMarkup(item)}<small>${escapeHtml(item.note || formatDue(item.dueAt))}</small><em>${item.status === "done" ? "已完成" : "待提醒"}</em></button>`).join("") : '<div class="search-empty">没有找到相关提醒</div>';
  $("#searchResults").classList.remove("hidden");
}
function locateSearchResult(id) {
  const item = state.reminders.find((entry) => entry.id === id); if (!item) return;
  currentView = item.status === "done" ? "done" : "pending";
  $("#searchInput").value = ""; refreshSearchResults(); render();
  requestAnimationFrame(() => {
    const row = document.querySelector(`.reminder-row[data-id="${CSS.escape(id)}"]`); if (!row) return;
    row.scrollIntoView({ behavior: "smooth", block: "center" }); row.classList.add("search-highlight");
    setTimeout(() => row.classList.remove("search-highlight"), (state.settings.searchHighlightSeconds || 3) * 1000);
  });
}
function batchError(lineNumber, source, message) { return { lineNumber, source, status: "error", message }; }
function parseBatchLine(source, lineNumber) {
  const text = source.trim();
  const timeMatch = text.match(/(?:^|\s)(\d{1,2}:\d{2}|\d{4})\s*$/);
  if (!timeMatch) return batchError(lineNumber, text, "缺少时间，请在末尾填写 19:00 或 1900");
  const timeText = timeMatch[1];
  const hour = timeText.includes(":") ? Number(timeText.split(":")[0]) : Number(timeText.slice(0, 2));
  const minute = timeText.includes(":") ? Number(timeText.split(":")[1]) : Number(timeText.slice(2));
  if (hour > 23 || minute > 59) return batchError(lineNumber, text, "时间无效，请检查小时和分钟");
  const beforeTime = text.slice(0, timeMatch.index).trim();
  const dateMatch = beforeTime.match(/(?:^|\s)(今天|明天|后天|\d{4}[.-]\d{1,2}[.-]\d{1,2}|\d{1,2}[.-]\d{1,2})\s*$/);
  const dateText = dateMatch?.[1] || "今天";
  let title = (dateMatch ? beforeTime.slice(0, dateMatch.index) : beforeTime).trim();
  const priorityMatch = title.match(/\[(紧急|中等|一般)\]/);
  const priority = priorityMatch ? ({ 紧急: "urgent", 中等: "medium", 一般: "normal" })[priorityMatch[1]] : "";
  if (priorityMatch) title = title.replace(priorityMatch[0], "").trim();
  if (!title) return batchError(lineNumber, text, "缺少提醒事项");
  const now = new Date();
  let year = now.getFullYear(), month = now.getMonth() + 1, day = now.getDate();
  if (["明天", "后天"].includes(dateText)) {
    const shifted = new Date(now.getFullYear(), now.getMonth(), now.getDate() + (dateText === "明天" ? 1 : 2));
    year = shifted.getFullYear(); month = shifted.getMonth() + 1; day = shifted.getDate();
  } else if (!["今天"].includes(dateText)) {
    const parts = dateText.split(/[.-]/).map(Number);
    if (parts.length === 3) [year, month, day] = parts;
    else [month, day] = parts;
  }
  const due = new Date(year, month - 1, day, hour, minute, 0, 0);
  if (due.getFullYear() !== year || due.getMonth() !== month - 1 || due.getDate() !== day) return batchError(lineNumber, text, "日期无效，请检查月份和日期");
  const status = due.getTime() <= Date.now() ? "past" : "valid";
  return { lineNumber, source: text, title, priority, dueAt: due.toISOString(), status, message: status === "past" ? "该时间已经过去，需要确认后创建" : "识别成功" };
}
function formatBatchDue(value) {
  return new Intl.DateTimeFormat("zh-CN", { year: "numeric", month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit", hour12: false }).format(new Date(value));
}
function refreshBatchPreview() {
  const sourceLines = $("#batchInput").value.split(/\r?\n/);
  batchRows = sourceLines.map((line, index) => ({ line, index: index + 1 })).filter((item) => item.line.trim()).map((item) => parseBatchLine(item.line, item.index));
  const errors = batchRows.filter((item) => item.status === "error").length;
  const past = batchRows.filter((item) => item.status === "past").length;
  const ready = batchRows.length - errors;
  $("#batchLineCount").textContent = batchRows.length ? `识别到 ${batchRows.length} 行，空行已忽略` : "一行一条，空行会自动忽略";
  $("#previewSummary").textContent = batchRows.length ? `${ready} 条可创建${errors ? ` · ${errors} 条有错误` : ""}` : "等待输入";
  $("#batchPreview").innerHTML = batchRows.length ? batchRows.map((item) => {
    if (item.status === "error") return `<div class="preview-row error"><span class="preview-icon">!</span><span class="preview-copy"><strong>第 ${item.lineNumber} 行：${escapeHtml(item.source)}</strong><small>${escapeHtml(item.message)}</small></span><span class="preview-time">无法识别</span></div>`;
    return `<div class="preview-row ${item.status}"><span class="preview-icon">${item.status === "past" ? "!" : "✓"}</span><span class="preview-copy"><strong>${escapeHtml(item.title)}</strong>${priorityMarkup(item)}<small>第 ${item.lineNumber} 行 · ${escapeHtml(item.message)}</small></span><span class="preview-time">${formatBatchDue(item.dueAt)}</span></div>`;
  }).join("") : '<div class="preview-empty">输入提醒后，这里会显示解析结果。</div>';
  $("#pastConfirmRow").classList.toggle("hidden", past === 0);
  if (!past) $("#pastConfirm").checked = false;
  $("#createBatchButton").disabled = ready === 0 || (past > 0 && !$("#pastConfirm").checked);
  $("#createBatchButton").textContent = ready ? `创建 ${ready} 条提醒` : "创建提醒";
}
let saveBusy = false;
let lastSavedState = null;
async function persist() {
  if (saveBusy) return false;
  saveBusy = true;
  const focused = document.activeElement;
  const controls = $$('button, input, textarea, select').map(control => [control, control.disabled]);
  const error = $('#saveError');
  error.classList.add('hidden');
  controls.forEach(([control]) => { control.disabled = true; });
  try {
    state = await window.jishi.saveState(state);
    lastSavedState = JSON.parse(JSON.stringify(state));
    return true;
  } catch (_) {
    if (lastSavedState) state = JSON.parse(JSON.stringify(lastSavedState));
    error.textContent = '未能确认保存成功，请重试。';
    error.classList.remove('hidden');
    return false;
  } finally {
    controls.forEach(([control, disabled]) => { control.disabled = disabled; });
    saveBusy = false;
    syncSaveButton();
    render();
    if (focused?.isConnected && !focused.disabled) focused.focus({ preventScroll: true });
  }
}
function setTransferStatus(message, isError = false) {
  const target = $("#transferStatus");
  target.textContent = message;
  target.classList.toggle("error", isError);
}
function exportReminders() {
  const payload = { format: "jishi-reminder", version: 2, exportedAt: new Date().toISOString(), reminders: state.reminders };
  const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json;charset=utf-8" });
  const link = document.createElement("a");
  const day = new Date().toISOString().slice(0, 10);
  link.href = URL.createObjectURL(blob);
  link.download = `及时提醒备份-${day}.json`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  setTransferStatus(`已导出 ${state.reminders.length} 条提醒`);
}
async function importReminders(file) {
  if (saveBusy) return;
  try {
    const parsed = JSON.parse(await file.text());
    const source = Array.isArray(parsed) ? parsed : parsed?.reminders;
    if (!Array.isArray(source)) throw new Error("文件中没有提醒事项列表");
    const existingIds = new Set(state.reminders.map(item => item.id));
    const incoming = [], errors = [], warnings = [];
    let skipped = 0;
    source.forEach((item, index) => {
      if (!item || typeof item.title !== 'string' || !item.title.trim() || (item.id != null && typeof item.id !== 'string')) {
        errors.push(`第 ${index + 1} 条：事项或 ID 类型无效`); return;
      }
      const due = window.JishiTime.parseImportedTimestamp(item.dueAt);
      if (!due.ok) { errors.push(`第 ${index + 1} 条：提醒${due.reason}`); return; }
      if (item.id && existingIds.has(item.id)) { skipped++; return; }
      const id = item.id || crypto.randomUUID(); existingIds.add(id);
      let completedAt = null;
      if (item.completedAt != null) {
        const completed = window.JishiTime.parseImportedTimestamp(item.completedAt);
        if (completed.ok) completedAt = completed.iso;
        else warnings.push(`第 ${index + 1} 条：完成时间无效，已留空`);
      }
      incoming.push({ id, title: item.title.trim(), note: typeof item.note === 'string' ? item.note : '', imageData: isSupportedImageData(item.imageData) ? item.imageData : '', priority: Object.keys(priorityNames).includes(item.priority) ? item.priority : '', dueAt: due.iso, status: item.status === 'done' ? 'done' : 'pending', completedAt });
    });
    const summary = `新增 ${incoming.length} 条，跳过 ${skipped} 条重复事项，忽略 ${errors.length} 条无效事项`;
    const details = [...errors.slice(0, 3), ...warnings.slice(0, 3)].join('；');
    if (saveBusy) return;
    if (!incoming.length) { setTransferStatus(`${summary}${details ? '；' + details : ''}`, errors.length > 0); return; }
    if (!window.confirm(`确认导入？${summary}\n已有提醒不会被覆盖。${details ? '\n' + details : ''}`)) return;
    state.reminders.push(...incoming);
    if (!await persist()) { setTransferStatus('导入未能确认保存成功，请重试。', true); return; }
    setTransferStatus(`成功导入 ${incoming.length} 条；${summary}${details ? '；' + details : ''}`);
  } catch (error) {
    setTransferStatus(`导入失败：${error.message || "文件格式不正确"}`, true);
  }
}
function render() {
  document.body.dataset.priorityPalette = state.settings.priorityPalette || "";
  $("#priorityPalette").value = state.settings.priorityPalette || "";
  const pendingCount = state.reminders.filter((item) => item.status === "pending").length;
  $("#todayText").textContent = `今天 · ${pendingCount} 个待办`;
  const items = state.reminders.filter((item) => item.status === currentView).sort((a, b) => (state.settings.prioritySort ? (priorityRank[a.priority] ?? 3) - (priorityRank[b.priority] ?? 3) : 0) || Date.parse(a.dueAt) - Date.parse(b.dueAt));
  $("#listTitle").textContent = currentView === "pending" ? "接下来" : "已完成";
  $("#itemCount").textContent = items.length; $("#snoozeInput").value = state.settings.defaultSnooze;
  $("#collapseMinutesInput").value = state.settings.collapseMinutes ?? 10;
  $("#popupAlwaysOnTopInput").checked = state.settings.popupAlwaysOnTop !== false;
  $("#tomorrowReminderTime").value = state.settings.tomorrowReminderTime || "09:00";
  $("#popupGap").value = state.settings.popupGap ?? 12;
  $("#popupMargin").value = state.settings.popupMargin ?? 20;
  $("#popupDisplayMode").value = state.settings.popupDisplayMode || "multi";
  $("#popupOverflow").value = state.settings.popupOverflow || "smart";
  $("#priorityEnabled").checked = state.settings.priorityEnabled !== false;
  $("#prioritySort").checked = !!state.settings.prioritySort;
  $("#priorityField").classList.toggle("hidden", state.settings.priorityEnabled === false);
  const popupSize = state.settings.popupSize || 3, textSize = state.settings.textSize || 3;
  $("#popupSizeInput").value = popupSize; $("#popupSizeName").textContent = sizeNames[popupSize];
  $("#textSizeInput").value = textSize; $("#textSizeName").textContent = sizeNames[textSize];
  $("#popupFontInput").value = state.settings.popupFont || "system";
  $("#popupTransparencyInput").value = state.settings.popupTransparency || 0; $("#popupTransparencyName").textContent = `${state.settings.popupTransparency || 0}%`;
  $("#searchScopeInput").value = state.settings.searchScope || "all"; $("#searchHighlightInput").value = state.settings.searchHighlightSeconds || 3;
  $("#previewSecondsInput").value = state.settings.previewSeconds || 5;
  const popupPosition = state.settings.popupPosition || "bottom-right";
  $$("#positionGrid button").forEach((button) => { const selected=button.dataset.position === popupPosition;button.classList.toggle("active",selected);button.setAttribute("aria-pressed",String(selected)); });
  $("#positionName").textContent = positionNames[popupPosition];
  $$(".segmented button").forEach((button) => { const selected = button.dataset.view === currentView; button.classList.toggle("active", selected); button.setAttribute("aria-pressed", String(selected)); });
  refreshSearchResults();
  if (!items.length) {
    $("#reminderList").innerHTML = `<div class="empty-state"><span class="empty-bell">${reminderIcon}</span><strong>${currentView === "pending" ? "现在没有待提醒事项" : "还没有完成的事项"}</strong><span>${currentView === "pending" ? "可以放心去做眼前的事。" : "完成一个提醒后会出现在这里。"}</span></div>`; return;
  }
  $("#reminderList").innerHTML = items.map((item) => `<div class="reminder-row ${item.status === "done" ? "is-done" : ""}" data-id="${escapeHtml(item.id)}"><button class="check-button" aria-label="${escapeHtml(item.status === "done" ? "重新启用提醒：" + item.title : "完成提醒：" + item.title)}" data-action="toggle">${item.status === "done" ? "✓" : ""}</button><button class="reminder-copy" data-action="edit"><strong>${escapeHtml(item.title)}</strong>${priorityMarkup(item)}${item.note ? `<small>${escapeHtml(item.note)}</small>` : ""}</button>${isSupportedImageData(item.imageData) ? `<button class="reminder-thumbnail-button" type="button" data-action="view-image" aria-label="查看提醒图片：${escapeHtml(item.title)}"><img class="reminder-thumbnail" src="${escapeHtml(item.imageData)}" alt="" /></button>` : ""}<button class="reminder-time" data-action="edit">${item.status === "done" ? "已完成" : formatDue(item.dueAt)} <span>›</span></button></div>`).join("");
}
function openImageViewer(imageData) {
  if (!isSupportedImageData(imageData)) return;
  $("#imageViewerContent").src = imageData;
  $("#imageViewerOverlay").classList.remove("hidden");
}
function closeImageViewer() {
  $("#imageViewerOverlay").classList.add("hidden");
  $("#imageViewerContent").removeAttribute("src");
}
function openEditor(item = null) {
  invalidateEditorImage();
  editorComposing = false;
  const draft = item ? null : readEditorDraft();
  $("#priorityInput").value = item?.priority || "";
  editingId = item?.id || null; $("#editorTitle").textContent = item ? "编辑提醒" : "新建提醒";
  $("#titleInput").value = item?.title || draft?.title || ""; $("#noteInput").value = item?.note || draft?.note || "";
  $("#priorityInput").value = item?.priority || draft?.priority || "";
  editorImageData = isSupportedImageData(item?.imageData || draft?.imageData) ? (item?.imageData || draft?.imageData) : ""; $("#imageStatus").textContent = ""; renderEditorImage();
  editorDefaultDue = toLocalInput(new Date(Date.now() + 30 * 60000));
  $("#dueInput").value = item ? toLocalInput(new Date(item.dueAt)) : (draft?.dueAt || editorDefaultDue); $("#dueInput").min = toLocalInput(new Date());
  $("#editorDraftStatus").classList.toggle("hidden", !draft || !!item);
  $("#deleteButton").classList.toggle("hidden", !item); $("#editorOverlay").classList.remove("hidden"); setTimeout(() => $("#titleInput").focus(), 50);
}
function closeDialog(name) { if (saveBusy) return; if (name === "editor") { saveEditorDraft(); invalidateEditorImage(); } $(`#${name}Overlay`).classList.add("hidden"); }
$("#newButton").addEventListener("click", () => openEditor());
$("#batchButton").addEventListener("click", () => { $("#batchOverlay").classList.remove("hidden"); refreshBatchPreview(); setTimeout(() => $("#batchInput").focus(), 50); });
$("#settingsButton").addEventListener("click", () => $("#settingsOverlay").classList.remove("hidden"));
$("#searchInput").addEventListener("input", refreshSearchResults);
$("#searchInput").addEventListener("focus", refreshSearchResults);
$("#clearSearch").addEventListener("click", () => { $("#searchInput").value = ""; refreshSearchResults(); $("#searchInput").focus(); });
$("#searchResults").addEventListener("click", (event) => { const result = event.target.closest("[data-search-id]"); if (result) locateSearchResult(result.dataset.searchId); });
document.addEventListener("mousedown", (event) => { if (!event.target.closest(".reminder-search")) $("#searchResults").classList.add("hidden"); });
$("#imageDropZone").addEventListener("click", () => $("#imageInput").click());
$("#replaceImageButton").addEventListener("click", () => $("#imageInput").click());
$("#removeImageButton").addEventListener("click", () => { invalidateEditorImage(); editorImageData = ""; $("#imageStatus").textContent = "图片已移除，保存后生效"; renderEditorImage(); saveEditorDraft(); });
for (const id of ["titleInput", "dueInput", "priorityInput", "noteInput"]) {
  $("#" + id).addEventListener("input", queueEditorDraft);
  $("#" + id).addEventListener("change", saveEditorDraft);
}
$('#imageInput').addEventListener('change', async event => { await addEditorImageFiles([...event.target.files]); event.target.value = ''; });
const imageAttachment = document.querySelector('.image-attachment');
imageAttachment.addEventListener('dragover', event => { if (isFileDrag(event)) { event.preventDefault(); imageAttachment.classList.add('is-dragging'); } });
imageAttachment.addEventListener('dragleave', event => { if (!imageAttachment.contains(event.relatedTarget)) imageAttachment.classList.remove('is-dragging'); });
imageAttachment.addEventListener('drop', async event => {
  if (!isFileDrag(event)) return;
  event.preventDefault(); imageAttachment.classList.remove('is-dragging');
  await addEditorImageFiles([...event.dataTransfer.files]);
});
for (const name of ['dragover', 'drop']) document.addEventListener(name, event => {
  if (!isFileDrag(event)) return;
  const handled = event.defaultPrevented;
  event.preventDefault();
  if (name === 'drop' && !handled && !$('#editorOverlay').classList.contains('hidden')) $('#imageStatus').textContent = '请将文件拖到图片区域';
});
$('#editorOverlay').addEventListener('paste', async event => {
  const images = [...event.clipboardData.items].filter(item => item.type.startsWith('image/')).map(item => item.getAsFile()).filter(Boolean);
  if (images.length) { event.preventDefault(); await addEditorImageFiles(images); }
});
$("#testReminderButton").addEventListener("click", async () => { await window.jishi.testReminder(); });
$("#exportButton").addEventListener("click", exportReminders);
$("#importButton").addEventListener("click", () => $("#importFile").click());
$("#importFile").addEventListener("change", async (event) => { const [file] = event.target.files; if (file) await importReminders(file); event.target.value = ""; });
$$('[data-close="editor"]').forEach((button) => button.addEventListener("click", () => closeDialog("editor")));
$$('[data-close="settings"]').forEach((button) => button.addEventListener("click", () => closeDialog("settings")));
$$('[data-close="batch"]').forEach((button) => button.addEventListener("click", () => closeDialog("batch")));
$("#imageViewerOverlay").addEventListener("click", (event) => { if (event.target === event.currentTarget || event.target.closest('[data-close="imageViewer"]')) closeImageViewer(); });
$$(".dialog-overlay").forEach((overlay) => overlay.addEventListener("mousedown", (event) => { if (!saveBusy && event.target === overlay && overlay.id !== "editorOverlay") overlay.classList.add("hidden"); }));
$$(".segmented button").forEach((button) => button.addEventListener("click", () => { currentView = button.dataset.view; render(); }));
$("#reminderList").addEventListener("click", async (event) => {
  if (saveBusy) return;
  const row = event.target.closest(".reminder-row"), action = event.target.closest("button")?.dataset.action;
  if (!row || !action) return; const item = state.reminders.find((entry) => entry.id === row.dataset.id);
  if (action === "edit") openEditor(item);
  if (action === "view-image") { openImageViewer(item.imageData); return; }
  if (action === "toggle") {
    if (row.classList.contains("completing") || row.classList.contains("restoring")) return;
    if (item.status === "pending") {
      row.classList.add("completing");
      row.querySelector(".check-button").textContent = "✓";
      await new Promise((resolve) => setTimeout(resolve, 520));
      Object.assign(item, { status: "done", completedAt: new Date().toISOString() });
    } else {
      row.classList.add("restoring");
      row.querySelector(".check-button").textContent = "";
      await new Promise((resolve) => setTimeout(resolve, 520));
      Object.assign(item, { status: "pending", completedAt: null, dueAt: new Date(Date.now() + state.settings.defaultSnooze * 60000).toISOString() });
    }
    if (!await persist()) return;
  }
});
function shouldSubmitEditorOnEnter(event, editing, composing, busy) {
  return !!editing && !busy && event.key === "Enter" && !event.shiftKey && !event.isComposing && event.keyCode !== 229 && !composing && !event.target.closest("button");
}
$("#reminderForm").addEventListener("compositionstart", () => { editorComposing = true; });
$("#reminderForm").addEventListener("compositionend", () => { setTimeout(() => { editorComposing = false; }, 0); });
$("#reminderForm").addEventListener("keydown", (event) => {
  if (!editingId || event.key !== "Enter") return;
  if (event.isComposing || event.keyCode === 229 || editorComposing) return;
  if (event.shiftKey && event.target === $("#noteInput")) return;
  if (event.shiftKey) { event.preventDefault(); return; }
  if (!shouldSubmitEditorOnEnter(event, editingId, editorComposing, saveBusy || imageBusy)) return;
  event.preventDefault();
  $("#reminderForm").requestSubmit();
});
$("#reminderForm").addEventListener("submit", async (event) => {
  event.preventDefault(); if (saveBusy || imageBusy || (editingId && editorComposing)) return;
  if (!$("#reminderForm").reportValidity()) return;
  const record = { title: $("#titleInput").value.trim(), note: $("#noteInput").value.trim(), imageData: editorImageData, priority: $("#priorityInput").value, dueAt: new Date($("#dueInput").value).toISOString() };
  if (!record.title) return; if (editingId) Object.assign(state.reminders.find((item) => item.id === editingId), record); else state.reminders.push({ id: crypto.randomUUID(), ...record, status: "pending" });
  currentView = "pending"; if (!await persist()) return; closeDialog("editor"); if (!editingId) localStorage.removeItem(editorDraftKey);
});
$("#deleteButton").addEventListener("click", async () => { if (saveBusy || !editingId) return; state.reminders = state.reminders.filter((item) => item.id !== editingId); if (!await persist()) return; closeDialog("editor"); });
$("#snoozeInput").addEventListener("change", async (event) => { state.settings.defaultSnooze = Math.max(1, Math.min(525600, Math.round(Number(event.target.value) || 1))); if (!await persist()) return; });
$("#collapseMinutesInput").addEventListener("change", async (event) => { state.settings.collapseMinutes = Math.max(1, Math.min(1440, Math.round(Number(event.target.value) || 10))); if (!await persist()) return; });
$("#popupAlwaysOnTopInput").addEventListener("change", async (event) => { state.settings.popupAlwaysOnTop = event.target.checked; if (!await persist()) return; });
$("#positionGrid").addEventListener("click", async (event) => { const button = event.target.closest("button[data-position]"); if (!button) return; if (saveBusy || state.settings.popupPosition === button.dataset.position) return; state.settings.popupPosition = button.dataset.position; if (!await persist()) return; });
$("#popupSizeInput").addEventListener("input", (event) => { $("#popupSizeName").textContent = sizeNames[Number(event.target.value)]; });
$("#popupSizeInput").addEventListener("change", async (event) => { state.settings.popupSize = Number(event.target.value); if (!await persist()) return; await window.jishi.previewReminder(); });
$("#textSizeInput").addEventListener("input", (event) => { $("#textSizeName").textContent = sizeNames[Number(event.target.value)]; });
$("#textSizeInput").addEventListener("change", async (event) => { state.settings.textSize = Number(event.target.value); if (!await persist()) return; await window.jishi.previewReminder(); });
$("#popupFontInput").addEventListener("change", async (event) => { state.settings.popupFont = event.target.value; if (!await persist()) return; await window.jishi.previewReminder(); });
$("#popupTransparencyInput").addEventListener("input", (event) => { $("#popupTransparencyName").textContent = `${event.target.value}%`; });
$("#popupTransparencyInput").addEventListener("change", async (event) => { state.settings.popupTransparency = Number(event.target.value); if (!await persist()) return; await window.jishi.previewReminder(); });
$("#searchScopeInput").addEventListener("change", async (event) => { state.settings.searchScope = event.target.value; if (!await persist()) return; refreshSearchResults(); });
$("#searchHighlightInput").addEventListener("change", async (event) => { state.settings.searchHighlightSeconds = Math.max(1, Math.min(10, Math.round(Number(event.target.value) || 3))); if (!await persist()) return; });
$("#previewSecondsInput").addEventListener("change", async (event) => { state.settings.previewSeconds = Math.max(1, Math.min(30, Math.round(Number(event.target.value) || 5))); if (!await persist()) return; await window.jishi.previewReminder(); });
$("#batchInput").addEventListener("input", refreshBatchPreview);
$("#pastConfirm").addEventListener("change", refreshBatchPreview);
$("#createBatchButton").addEventListener("click", async () => {
  if (saveBusy) return;
  const creatable = batchRows.filter((item) => item.status !== "error");
  if (!creatable.length || (creatable.some((item) => item.status === "past") && !$("#pastConfirm").checked)) return;
  state.reminders.push(...creatable.map((item) => ({ id: crypto.randomUUID(), title: item.title, priority: item.priority || "", note: "", dueAt: item.dueAt, status: "pending" })));
  currentView = "pending"; if (!await persist()) return; $("#batchInput").value = ""; refreshBatchPreview(); closeDialog("batch");
});
let rendererEventRevision = 0;
async function initializeRenderer() {
  try {
    await window.jishi.onStateChanged(next => {
      rendererEventRevision++;
      state = next; lastSavedState = JSON.parse(JSON.stringify(next)); render();
    });
  } catch (error) {
    console.error('main event subscription failed', String(error));
    $('#saveError').textContent = '提醒更新监听失败，请重启应用后重试。';
    $('#saveError').classList.remove('hidden');
  }
  try {
    const loaded = await window.jishi.loadState();
    if (!rendererEventRevision) { state = loaded; lastSavedState = JSON.parse(JSON.stringify(loaded)); render(); }
  } catch (_) {
    $('#saveError').textContent = '读取提醒失败，请重启应用后重试。';
    $('#saveError').classList.remove('hidden');
  }
}
initializeRenderer();
$("#tomorrowReminderTime").addEventListener("change", async event => { if (!event.target.validity.valid || !event.target.value) return; state.settings.tomorrowReminderTime = event.target.value; if (!await persist()) return; });
for (const [id, max] of [["popupGap",64],["popupMargin",120]]) $("#"+id).addEventListener("change", async event => { state.settings[id] = Math.max(0,Math.min(max,Math.round(Number(event.target.value)||0))); if (!await persist()) return; await window.jishi.previewReminder(); });
for (const id of ["priorityEnabled","prioritySort"]) $("#"+id).addEventListener("change", async event => { state.settings[id] = event.target.checked; if (!await persist()) return; });
$("#priorityPalette").addEventListener("change", async event => { state.settings.priorityPalette = event.target.value; if (!await persist()) return; });

$("#popupOverflow").addEventListener("change", async event => { if (saveBusy) return; state.settings.popupOverflow=event.target.value; await persist(); });

$("#popupDisplayMode").addEventListener("change", async event => { if (saveBusy) { render(); return; } state.settings.popupDisplayMode=event.target.value; await persist(); });
