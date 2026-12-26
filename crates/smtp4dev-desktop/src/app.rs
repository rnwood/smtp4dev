//! Native Fluent 2 desktop front end built with gpui-fluent-ui.
//!
//! The desktop binary runs the full smtp4dev Rust backend in-process on an
//! ephemeral loopback web listener. This view drives the same REST API the
//! browser UI uses, so behaviour stays identical between the web and native
//! front ends.
#[path = "settings.rs"]
mod settings;
#[path = "views.rs"]
mod views;

use crate::api::{encode, html_to_text, Api};
use crate::browser_preview;
use crate::html_preview;
use base64::Engine as _;
use crate::models::*;
use gpui_fluent_ui::assets::IconName;
use gpui_fluent_ui::base::{h_flex, v_flex};
use gpui_fluent_ui::component::{
    Badge, BadgeColor, Button, DataGridCell, DataGridColumn, DataGridRowActivation,
    DataGridSort, DataGridSortDirection, DataGridState, Dialog, DialogHandle, DropdownState, Icon, Input,
    InputState, ListboxOption, MessageBar, MessageBarIntent, Nav, NavCategory, NavDivider,
    NavEntry, NavItem, NavSectionHeader, NavSubItem, ProgressBar, ProgressBarColor, SearchBox, Select,
    Sizable as _, Spinner, Switch,
    Tab, TabList, Textarea, TextareaState, TitleBar, Toast, ToastIntent, Toaster, ToasterState,
    dispatch_toast,
};
use gpui_fluent_ui::theme::{ActiveFluentTheme as _, FluentAppearance, FluentTheme};
use gpui_fluent_ui::prelude::FluentBuilder as _;
use gpui_fluent_ui::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use uuid::Uuid;

pub(crate) enum Msg {
    Version(VersionInfo),
    ClientSettings(ClientSettings),
    Server(Value),
    Mailboxes { mailboxes: Vec<Mailbox>, folders: Vec<String> },
    MailboxFolders { mailbox: String, folders: Vec<String> },
    UnreadCounts(Result<BTreeMap<String, BTreeMap<String, i32>>, String>),
    Messages(Result<Paged<MessageSummary>, String>),
    ImportFiles(Vec<(String, Vec<u8>)>),
    Detail { id: String, result: Result<Box<DetailBundle>, String> },
    PartBundle { id: String, part_id: String, result: Result<Box<PartBundle>, String> },
    Analysis { id: String, result: Result<AnalysisDetails, String> },
    HubConnected(bool),
    HubEvent { target: String, args: Vec<Value> },
    Tick,
    Sessions(Result<Paged<SessionSummary>, String>),
    SessionDetail { id: String, detail: Result<SessionDetail, String>, log: Result<String, String> },
    Logs { entries: Result<Vec<LogEntry>, String>, levels: Vec<String>, sources: Vec<String> },
    SettingsSaved(Result<Value, String>),
    ServerRunning(Result<Value, String>),
    ActionDone { ok: bool, title: String, body: String },
    ComposeAttachments(Vec<ComposeAttachment>),
    FirstRunCheck { fresh: bool },
    NewMessages { initial: bool, mailbox: String, result: Result<Vec<MessageSummary>, String> },
    NotificationActivated,
    NotificationClosed(u64),
    GettingStartedDismissed,
}

#[derive(Clone, Debug)]
pub struct ComposeAttachment {
    pub file_name: String,
    pub content_type: String,
    pub base64: String,
}

pub(crate) struct DetailBundle {
    pub detail: MessageDetail,
    pub html: String,
    pub plain: String,
    pub source: String,
    pub analysis: Option<AnalysisDetails>,
}

#[derive(Clone)]
pub(crate) enum PartPreview {
    Image(html_preview::LoadedImage),
    NotPreviewable,
}

pub(crate) struct PartBundle {
    pub source: String,
    pub raw: String,
    pub preview: PartPreview,
}

pub struct DesktopApp {
    pub api: Api,
    pub tx: UnboundedSender<Msg>,
    pub toaster: Entity<ToasterState>,
    pub grid: Entity<DataGridState>,
    pub session_grid: Entity<DataGridState>,
    pub nav: SharedString,
    pub nav_collapsed: bool,
    pub split_vertical: bool,
    pub message_list_pane_size: f32,
    pub session_list_pane_size: f32,
    pub hub_connected: bool,
    pub version: VersionInfo,
    pub server: Value,
    pub mailboxes: Vec<Mailbox>,
    pub folders: Vec<String>,
    pub mailbox_folders: HashMap<String, Vec<String>>,
    pub unread_counts: BTreeMap<String, BTreeMap<String, i32>>,
    pub nav_open_categories: Vec<SharedString>,
    pub nav_categories_initialized: bool,
    pub selected_mailbox: String,
    pub selected_folder: String,
    pub search: Entity<InputState>,
    pub search_text: String,
    pub page: i32,
    pub page_size: i32,
    pub sort_col: usize,
    pub sort_desc: bool,
    pub messages: Paged<MessageSummary>,
    pub messages_loading: bool,
    pub messages_error: Option<String>,
    pub auto_view_new: bool,
    pub last_top_id: Option<String>,
    pub selected_message: Option<String>,
    pub detail: Option<MessageDetail>,
    pub detail_loading: bool,
    pub message_error: Option<String>,
    pub html_body: String,
    pub html_text: String,
    pub html_doc: Option<html_preview::HtmlDocument>,
    pub preview_browser_html: Option<(String, std::sync::Arc<str>)>,
    pub html_was_sanitized: bool,
    pub html_sanitize_enabled: bool,
    pub html_dark: bool,
    pub preview_viewport: SharedString,
    pub preview_zoom: SharedString,
    pub preview_color_scheme: SharedString,
    pub preview_rotate: bool,
    pub preview_viewport_select: Entity<DropdownState>,
    pub preview_zoom_select: Entity<DropdownState>,
    pub preview_scheme_select: Entity<DropdownState>,
    pub plain_body: String,
    pub raw_source: String,
    pub detail_tab: SharedString,
    pub preview_tab: SharedString,
    pub detail_scroll: ScrollHandle,
    pub selected_part: Option<String>,
    pub part_tab: SharedString,
    pub part_loading: bool,
    pub part_error: Option<String>,
    pub part_source: String,
    pub part_raw: String,
    pub part_preview: Option<PartPreview>,
    pub analysis: Option<AnalysisDetails>,
    pub analysis_error: Option<String>,
    pub analysis_tab: SharedString,
    // Compose / reply
    pub compose_dialog: DialogHandle,
    pub compose_to: Entity<InputState>,
    pub compose_cc: Entity<InputState>,
    pub compose_bcc: Entity<InputState>,
    pub compose_from: Entity<InputState>,
    pub compose_subject: Entity<InputState>,
    pub compose_body: Entity<TextareaState>,
    pub compose_is_reply: bool,
    pub compose_reply_id: Option<String>,
    pub compose_sending: bool,
    pub compose_error: Option<String>,
    pub compose_attachments: Vec<ComposeAttachment>,
    pub pending_compose: Option<ComposePrefill>,
    // Relay dialog
    pub relay_dialog: DialogHandle,
    pub relay_to: Entity<InputState>,
    pub relay_message_id: Option<String>,
    pub relay_sending: bool,
    pub relay_error: Option<String>,
    pub pending_relay_to: Option<String>,
    // Clear-mailbox confirmation dialog
    pub clear_dialog: DialogHandle,
    pub pending_clear_mailbox: Option<String>,
    // JavaScript expression editor dialog
    pub expr_dialog: DialogHandle,
    pub expr_field: Option<&'static str>,
    pub expr_input: Entity<TextareaState>,
    pub expr_validation: Option<(bool, String)>,
    pub expr_sections: [bool; 4],
    pub expr_expanded: Option<&'static str>,
    // Settings
    pub settings: Value,
    pub settings_locked: HashMap<String, String>,
    pub settings_editable: bool,
    pub settings_tab: SharedString,
    pub settings_inputs: HashMap<&'static str, Entity<InputState>>,
    pub settings_selects: HashMap<&'static str, Entity<DropdownState>>,
    pub settings_users: Vec<settings::UserRow>,
    pub settings_mailboxes: Vec<settings::MailboxRow>,
    pub settings_auto_emails: Vec<Entity<InputState>>,
    pub relay_enabled: bool,
    pub client_page_size_input: Entity<InputState>,
    pub client_dark_mode_select: Entity<DropdownState>,
    pub client_page_size_value: i32,
    pub client_dark_mode: SharedString,
    pub settings_saving: bool,
    pub settings_error: Option<String>,
    pub settings_dirty: bool,
    pub pending_settings: Option<Value>,
    pub settings_scroll: ScrollHandle,
    // Sessions
    pub sessions: Paged<SessionSummary>,
    pub sessions_loading: bool,
    pub sessions_error: Option<String>,
    pub sessions_page: i32,
    pub selected_session: Option<String>,
    pub session_detail: Option<SessionDetail>,
    pub session_log: String,
    pub session_loading: bool,
    // Server log
    pub logs: Vec<LogEntry>,
    pub logs_loading: bool,
    pub logs_error: Option<String>,
    pub log_levels: Vec<String>,
    pub log_sources: Vec<String>,
    pub log_level: String,
    pub log_source: String,
    pub log_search: Entity<InputState>,
    pub log_search_text: String,
    pub log_level_select: Entity<DropdownState>,
    pub log_source_select: Entity<DropdownState>,
    pub log_scroll: ScrollHandle,
    pub pending_toast: Option<(bool, String, String)>,
    pub pending_open_message: Option<String>,
    pub pending_scroll_log_bottom: bool,
    // Getting started (first-run) dialog
    pub getting_started_dialog: DialogHandle,
    pub getting_started_seen: bool,
    pub pending_open_getting_started: bool,
    pub pending_close_getting_started: bool,
    // New-message notifications
    pub notification_mailbox: String,
    pub notification_initialized: bool,
    pub notification_loading: bool,
    pub notification_pending: bool,
    pub notification_baseline_id: Option<String>,
    pub notification_baseline_date: String,
    pub notification_batch: Vec<MessageSummary>,
    pub notification_seq: u64,
    pub notification_active: bool,
}

#[derive(Clone)]
pub(crate) struct ComposePrefill {
    pub to: String,
    pub cc: String,
    pub from: String,
    pub subject: String,
    pub body: String,
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn<Fut>(tx: UnboundedSender<Msg>, future: Fut)
where
    Fut: Future<Output = Msg> + Send + 'static,
{
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
        let _ = tx.send(runtime.block_on(future));
    });
}

#[cfg(target_arch = "wasm32")]
fn spawn<Fut>(tx: UnboundedSender<Msg>, future: Fut)
where
    Fut: Future<Output = Msg> + 'static,
{
    wasm_bindgen_futures::spawn_local(async move {
        let _ = tx.send(future.await);
    });
}

impl DesktopApp {
    pub fn new(base_url: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let api = Api::new(base_url.clone());
        let (tx, mut rx): (UnboundedSender<Msg>, UnboundedReceiver<Msg>) = tokio::sync::mpsc::unbounded_channel();

        let mut settings_inputs = HashMap::new();
        for def in settings::FIELDS.iter().filter(|d| d.is_text_like()) {
            let masked = def.key == "relayPassword";
            let entity = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(def.label);
                if masked { s = s.masked(true); }
                s
            });
            settings_inputs.insert(def.key, entity);
        }
        let mut settings_selects = HashMap::new();
        for def in settings::FIELDS.iter().filter(|d| matches!(d.kind, settings::FieldKind::Select(_))) {
            settings_selects.insert(def.key, cx.new(|cx| DropdownState::new(window, cx)));
        }

        let app = Self {
            api: api.clone(),
            tx: tx.clone(),
            toaster: cx.new(ToasterState::new),
            grid: cx.new(DataGridState::new),
            session_grid: cx.new(DataGridState::new),
            nav: "messages".into(),
            nav_collapsed: false,
            split_vertical: load_split_vertical(),
            message_list_pane_size: load_panel_percent(MESSAGE_LIST_PANESIZE_KEY),
            session_list_pane_size: load_panel_percent(SESSION_LIST_PANESIZE_KEY),
            hub_connected: false,
            version: VersionInfo::default(),
            server: Value::Null,
            mailboxes: Vec::new(),
            folders: vec!["INBOX".into()],
            mailbox_folders: HashMap::new(),
            unread_counts: BTreeMap::new(),
            nav_open_categories: Vec::new(),
            nav_categories_initialized: false,
            selected_mailbox: "Default".into(),
            selected_folder: "INBOX".into(),
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Search messages")),
            search_text: String::new(),
            page: 1,
            page_size: 30,
            sort_col: 0,
            sort_desc: true,
            messages: Paged::default(),
            messages_loading: false,
            messages_error: None,
            auto_view_new: false,
            last_top_id: None,
            selected_message: None,
            detail: None,
            detail_loading: false,
            message_error: None,
            html_body: String::new(),
            html_text: String::new(),
            html_doc: None,
            preview_browser_html: None,
            html_was_sanitized: false,
            html_sanitize_enabled: true,
            html_dark: false,
            preview_viewport: "normal".into(),
            preview_zoom: "100%".into(),
            preview_color_scheme: load_preview_color_scheme().into(),
            preview_rotate: false,
            preview_viewport_select: cx.new(|cx| DropdownState::new(window, cx)),
            preview_zoom_select: cx.new(|cx| DropdownState::new(window, cx)),
            preview_scheme_select: cx.new(|cx| DropdownState::new(window, cx)),
            plain_body: String::new(),
            raw_source: String::new(),
            detail_tab: "view".into(),
            preview_tab: "html".into(),
            detail_scroll: ScrollHandle::new(),
            selected_part: None,
            part_tab: "preview".into(),
            part_loading: false,
            part_error: None,
            part_source: String::new(),
            part_raw: String::new(),
            part_preview: None,
            analysis: None,
            analysis_error: None,
            analysis_tab: "spam".into(),
            compose_dialog: DialogHandle::new(false),
            compose_to: cx.new(|cx| InputState::new(window, cx).placeholder("recipient@example.com")),
            compose_cc: cx.new(|cx| InputState::new(window, cx).placeholder("cc@example.com")),
            compose_bcc: cx.new(|cx| InputState::new(window, cx).placeholder("bcc@example.com")),
            compose_from: cx.new(|cx| InputState::new(window, cx).placeholder("sender@example.com")),
            compose_subject: cx.new(|cx| InputState::new(window, cx).placeholder("Subject")),
            compose_body: cx.new(|cx| TextareaState::new(window, cx).placeholder("Message body (HTML)")),
            compose_is_reply: false,
            compose_reply_id: None,
            compose_sending: false,
            compose_error: None,
            compose_attachments: Vec::new(),
            pending_compose: None,
            relay_dialog: DialogHandle::new(false),
            relay_to: cx.new(|cx| InputState::new(window, cx).placeholder("Recipient addresses, comma separated")),
            relay_message_id: None,
            relay_sending: false,
            relay_error: None,
            pending_relay_to: None,
            clear_dialog: DialogHandle::new(false),
            pending_clear_mailbox: None,
            expr_dialog: DialogHandle::new(false),
            expr_field: None,
            expr_input: cx.new(|cx| TextareaState::new(window, cx).placeholder("Enter JavaScript expression...")),
            expr_validation: None,
            expr_sections: [false; 4],
            expr_expanded: None,
            settings: Value::Null,
            settings_locked: HashMap::new(),
            settings_editable: false,
            settings_tab: "general".into(),
            settings_inputs,
            settings_selects,
            settings_users: Vec::new(),
            settings_mailboxes: Vec::new(),
            settings_auto_emails: Vec::new(),
            relay_enabled: false,
            client_page_size_input: cx.new(|cx| InputState::new(window, cx).placeholder("Page size")),
            client_dark_mode_select: cx.new(|cx| DropdownState::new(window, cx)),
            client_page_size_value: 30,
            client_dark_mode: "follow".into(),
            settings_saving: false,
            settings_error: None,
            settings_dirty: false,
            pending_settings: None,
            settings_scroll: ScrollHandle::new(),
            sessions: Paged::default(),
            sessions_loading: false,
            sessions_error: None,
            sessions_page: 1,
            selected_session: None,
            session_detail: None,
            session_log: String::new(),
            session_loading: false,
            logs: Vec::new(),
            logs_loading: false,
            logs_error: None,
            log_levels: Vec::new(),
            log_sources: Vec::new(),
            log_level: String::new(),
            log_source: String::new(),
            log_search: cx.new(|cx| InputState::new(window, cx).placeholder("Search log")),
            log_search_text: String::new(),
            log_level_select: cx.new(|cx| DropdownState::new(window, cx)),
            log_source_select: cx.new(|cx| DropdownState::new(window, cx)),
            log_scroll: ScrollHandle::new(),
            pending_toast: None,
            pending_open_message: None,
            pending_scroll_log_bottom: false,
            getting_started_dialog: DialogHandle::new(false),
            getting_started_seen: load_local_pref("getting-started-seen").as_deref() == Some("1"),
            pending_open_getting_started: false,
            pending_close_getting_started: false,
            notification_mailbox: String::new(),
            notification_initialized: false,
            notification_loading: false,
            notification_pending: false,
            notification_baseline_id: None,
            notification_baseline_date: String::new(),
            notification_batch: Vec::new(),
            notification_seq: 0,
            notification_active: false,
        };

        // Foreground pump for worker results. On GPUI Web, a result can arrive
        // while a window event/render still holds an App borrow. Use the
        // fallible window update path and retry on the next tick instead of
        // panicking on a re-entrant App borrow.
        let message_window = window.window_handle();
        let message_pump_timer = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            while let Some(msg) = rx.recv().await {
                let mut pending = Some(msg);
                loop {
                    let result = cx.update_window(message_window, |_, _, app_cx| {
                        let msg = pending.take().expect("message pump closure runs once");
                        this.update(app_cx, |app, cx| app.handle_msg(msg, cx))
                    });
                    match result {
                        Ok(Ok(())) => break,
                        Ok(Err(_)) => break,
                        Err(_) => {
                            // The app is currently borrowed by a window event or
                            // frame. Try again after yielding to the executor.
                            message_pump_timer.timer(std::time::Duration::from_millis(1)).await;
                        }
                    }
                }
            }
        })
        .detach();

        // Initial load.
        let version_api = api.clone();
        spawn(tx.clone(), async move { Msg::Version(version_api.get_json("/api/Version").await.unwrap_or_default()) });
        let client_api = api.clone();
        spawn(tx.clone(), async move { Msg::ClientSettings(client_api.get_json("/api/ClientSettings").await.unwrap_or_default()) });
        let server_api = api.clone();
        spawn(tx.clone(), async move { Msg::Server(server_api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
        let mailboxes_api = api.clone();
        spawn(tx.clone(), async move {
            let mailboxes = mailboxes_api.get_json::<Vec<Mailbox>>("/api/Mailboxes").await.unwrap_or_default();
            let folders = mailboxes_api.get_json::<Vec<String>>("/api/Messages/folders?mailboxName=Default").await.unwrap_or_default();
            Msg::Mailboxes { mailboxes, folders }
        });
        if !app.getting_started_seen {
            let first_api = api.clone();
            spawn(tx.clone(), async move {
                let sessions = first_api.get_json::<Paged<SessionSummary>>("/api/Sessions?page=1&pageSize=1").await.ok();
                let messages = first_api.get_json::<Paged<MessageSummary>>("/api/Messages?mailboxName=Default&folderName=INBOX&page=1&pageSize=1&sortColumn=receivedDate&sortIsDescending=true").await.ok();
                let fresh = match (sessions, messages) {
                    (Some(s), Some(m)) => s.row_count == 0 && m.row_count == 0,
                    _ => false,
                };
                Msg::FirstRunCheck { fresh }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let response_tx = tx.clone();
            cx.on_system_notification_response(move |response, _| {
                if response.tag.as_ref() == NOTIFICATION_TAG {
                    let _ = response_tx.send(Msg::NotificationActivated);
                }
            });
        }

        // Live updates are driven exclusively by the notifications hub, like the
        // reference web UI. No periodic HTTP polling runs in either host.
        let hub_url = format!("{}/hubs/notifications", base_url.replace("http://", "ws://").replace("https://", "wss://"));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let hub_tx = tx.clone();
            std::thread::spawn(move || {
                hub_loop(hub_url, hub_tx);
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            connect_web_hub(hub_url, tx.clone());
        }

        // Native Windows tray icon: starts enabled like the .NET desktop app,
        // then follows the desktopMinimiseToTrayIcon setting once loaded.
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = HasWindowHandle::window_handle(window) {
                if let RawWindowHandle::Win32(win) = handle.as_raw() {
                    crate::tray::start(win.hwnd.get() as isize, true);
                }
            }
        }

        app
    }

    pub fn handle_msg(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Version(v) => self.version = v,
            Msg::ClientSettings(cs) => {
                let stored = load_stored_client_settings();
                let page_size = stored.as_ref().and_then(|s| s.page_size)
                    .filter(|n| (1..=100).contains(n))
                    .unwrap_or(cs.page_size).max(1);
                let auto_view = stored.as_ref().and_then(|s| s.auto_view_new_messages).unwrap_or(cs.auto_view_new_messages);
                let dark_mode = stored.as_ref().and_then(|s| s.dark_mode.clone())
                    .filter(|d| matches!(d.as_str(), "follow" | "dark" | "light"))
                    .unwrap_or(cs.dark_mode);
                self.page_size = page_size;
                self.client_page_size_value = page_size;
                self.auto_view_new = auto_view;
                self.client_dark_mode = dark_mode.into();
                self.apply_client_dark_mode(cx);
                self.refresh_messages(cx);
            }
            Msg::Server(v) => {
                if v.is_object() {
                    let new_sanitize = !v.get("disableMessageSanitisation").and_then(Value::as_bool).unwrap_or(false);
                    let changed = new_sanitize != self.html_sanitize_enabled;
                    self.html_sanitize_enabled = new_sanitize;
                    self.apply_server_dto(&v);
                    self.server = v;
                    if changed && !self.html_body.is_empty() {
                        self.rebuild_html_preview(cx);
                    }
                }
            }
            Msg::Mailboxes { mailboxes, folders } => {
                if !mailboxes.is_empty() { self.mailboxes = mailboxes; }
                if !folders.is_empty() { self.folders = folders; }
                if self.selected_mailbox.is_empty() {
                    self.selected_mailbox = self
                        .mailboxes
                        .iter()
                        .filter_map(|m| m.name.clone())
                        .max()
                        .unwrap_or_else(|| "Default".into());
                }
                if !self.nav_categories_initialized && !self.mailboxes.is_empty() {
                    self.nav_open_categories = self
                        .mailboxes
                        .iter()
                        .filter_map(|m| m.name.clone())
                        .map(|name| SharedString::from(format!("mailbox:{name}")))
                        .collect();
                    self.nav_categories_initialized = true;
                }
                self.refresh_all_mailbox_folders(cx);
                self.refresh_messages(cx);
                self.refresh_unread_counts(cx);
                self.start_notification_tracking(cx);
            }
            Msg::UnreadCounts(res) => {
                if let Ok(counts) = res {
                    self.unread_counts = counts;
                }
            }
            Msg::MailboxFolders { mailbox, folders } => {
                self.mailbox_folders.insert(mailbox.clone(), folders.clone());
                self.refresh_unread_counts(cx);
                if mailbox == self.selected_mailbox {
                    if folders.is_empty() {
                        self.folders = vec!["INBOX".into()];
                    } else {
                        self.folders = folders;
                        if !self.folders.contains(&self.selected_folder) {
                            self.selected_folder = if self.folders.iter().any(|f| f == "INBOX") {
                                "INBOX".into()
                            } else {
                                self.folders[0].clone()
                            };
                        }
                    }
                    self.refresh_messages(cx);
                }
                cx.notify();
            }
            Msg::ImportFiles(files) => {
                let mailbox = self.selected_mailbox.clone();
                let api = self.api.clone();
                let tx = self.tx.clone();
                let tx2 = tx.clone();
                spawn(tx, async move {
                    let mut imported = 0usize;
                    let mut errors = Vec::new();
                    for (name, bytes) in files {
                        match api.put_bytes(
                            &format!("/api/Messages?mailboxName={}", encode(&mailbox)),
                            "message/rfc822",
                            &bytes,
                        ).await {
                            Ok(_) => imported += 1,
                            Err(e) => errors.push(format!("{name}: {e}")),
                        }
                    }
                    let _ = tx2.send(Msg::ActionDone {
                        ok: errors.is_empty(),
                        title: if errors.is_empty() { "Import complete".into() } else { "Import failed".into() },
                        body: if errors.is_empty() { format!("Imported {imported} file(s)") } else { errors.join("\n") },
                    });
                    Msg::Tick
                });
                self.refresh_messages(cx);
            }
            Msg::Messages(res) => {
                self.messages_loading = false;
                match res {
                    Ok(p) => {
                        self.last_top_id = p.results.first().map(|m| m.id.clone());
                        self.messages_error = None;
                        self.messages = p;
                        // Clamp an out-of-range page (for example after deleting the last item on it).
                        if self.messages.page_count > 0 && self.page > self.messages.page_count {
                            self.page = self.messages.page_count;
                            self.refresh_messages(cx);
                        }
                    }
                    Err(e) => self.messages_error = Some(e),
                }
            }
            Msg::Detail { id, result } => {
                if self.selected_message.as_deref() != Some(id.as_str()) {
                    cx.notify();
                    return;
                }
                self.detail_loading = false;
                match result {
                    Ok(bundle) => {
                        self.message_error = None;
                        self.html_text = html_to_text(&bundle.html);
                        self.html_body = bundle.html;
                        self.plain_body = bundle.plain;
                        self.raw_source = bundle.source;
                        self.detail = Some(bundle.detail);
                        if let Some(a) = bundle.analysis {
                            self.analysis = Some(a);
                        }
                        self.rebuild_html_preview(cx);
                        self.refresh_unread_counts(cx);
                    }
                    Err(e) => {
                        self.message_error = Some(e);
                        self.detail = None;
                    }
                }
                cx.notify();
            }
            Msg::PartBundle { id, part_id, result } => {
                if self.selected_message.as_deref() != Some(id.as_str()) || self.selected_part.as_deref() != Some(part_id.as_str()) {
                    return;
                }
                self.part_loading = false;
                match result {
                    Ok(bundle) => {
                        self.part_error = None;
                        self.part_source = bundle.source;
                        self.part_raw = bundle.raw;
                        self.part_preview = Some(bundle.preview);
                    }
                    Err(e) => {
                        self.part_error = Some(e);
                        self.part_source.clear();
                        self.part_raw.clear();
                        self.part_preview = None;
                    }
                }
                cx.notify();
            }
            Msg::Analysis { id, result } => {
                if self.selected_message.as_deref() != Some(id.as_str()) { return; }
                match result {
                    Ok(a) => {
                        self.analysis = Some(a);
                        self.analysis_error = None;
                    }
                    Err(e) => self.analysis_error = Some(e),
                }
            }
            Msg::HubConnected(v) => {
                let reconnected = v && !self.hub_connected;
                self.hub_connected = v;
                if reconnected {
                    self.refresh_folders(cx);
                    self.refresh_messages(cx);
                    self.refresh_unread_counts(cx);
                    let api = self.api.clone();
                    let tx = self.tx.clone();
                    spawn(tx, async move { Msg::Server(api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
                }
            }
            Msg::HubEvent { target, args } => match target.as_str() {
                "messageschanged" | "messagechanged" => {
                    let mailbox = args.first().and_then(Value::as_str);
                    if mailbox.is_none()
                        || mailbox == Some("*")
                        || mailbox == Some(self.notification_mailbox.as_str())
                    {
                        self.refresh_new_messages(cx);
                    }
                    if self.nav == "messages" { self.refresh_messages(cx); }
                    self.refresh_unread_counts(cx);
                }
                "messageanalysischanged" => {
                    let payload = args.first().cloned().unwrap_or(Value::Null);
                    if let Some(id) = payload.get("messageId").and_then(Value::as_str) {
                        let analysis = payload.get("analysis").cloned().unwrap_or(Value::Null);
                        for summary in &mut self.messages.results {
                            if summary.id == id {
                                if let Some(status) = analysis.get("status").and_then(Value::as_str) {
                                    summary.analysis_status = status.to_string();
                                }
                                if let Some(count) = analysis.get("warningCount").and_then(Value::as_i64) {
                                    summary.warning_count = count as i32;
                                    summary.has_warnings = count > 0;
                                }
                                summary.analysis = analysis.clone();
                                break;
                            }
                        }
                        if self.selected_message.as_deref() == Some(id) {
                            self.fetch_analysis(id.to_string());
                        }
                    }
                }
                "sessionschanged" | "sessionchanged" | "sessionupdated" => {
                    if !self.getting_started_seen || self.getting_started_dialog.is_open() {
                        self.mark_getting_started_seen();
                        self.pending_close_getting_started = true;
                    }
                    if self.nav == "sessions" { self.refresh_sessions(cx); }
                    cx.notify();
                }
                "folderschanged" => {
                    let mailbox = args.first().and_then(Value::as_str);
                    if mailbox.is_none() || mailbox == Some(self.selected_mailbox.as_str()) {
                        self.refresh_folders(cx);
                    }
                }
                "serverchanged" => {
                    let api = self.api.clone();
                    let tx = self.tx.clone();
                    spawn(tx, async move { Msg::Server(api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
                    if self.nav == "messages" { self.refresh_messages(cx); }
                    self.refresh_unread_counts(cx);
                }
                "mailboxeschanged" => {
                    let api = self.api.clone();
                    let tx = self.tx.clone();
                    spawn(tx, async move {
                        let mailboxes = api.get_json::<Vec<Mailbox>>("/api/Mailboxes").await.unwrap_or_default();
                        Msg::Mailboxes { mailboxes, folders: Vec::new() }
                    });
                }
                "serverlogreceived" => {
                    if self.nav == "log" && !self.logs_loading { self.refresh_logs(cx); }
                }
                _ => {}
            },
            Msg::Tick => {
                // One-shot refresh requested by local mutations; periodic polling is never scheduled.
                match self.nav.as_ref() {
                    "messages" => {
                        if !self.messages_loading { self.refresh_messages(cx); }
                    }
                    "sessions" => {
                        if !self.sessions_loading { self.refresh_sessions(cx); }
                    }
                    "log" => {
                        if !self.logs_loading { self.refresh_logs(cx); }
                    }
                    _ => {}
                }
            }
            Msg::Sessions(res) => {
                self.sessions_loading = false;
                match res {
                    Ok(p) => { self.sessions_error = None; self.sessions = p; }
                    Err(e) => self.sessions_error = Some(e),
                }
            }
            Msg::SessionDetail { id, detail, log } => {
                if self.selected_session.as_deref() != Some(id.as_str()) { return; }
                self.session_loading = false;
                match detail {
                    Ok(d) => self.session_detail = Some(d),
                    Err(e) => self.sessions_error = Some(e),
                }
                self.session_log = log.unwrap_or_default();
            }
            Msg::Logs { entries, levels, sources } => {
                self.logs_loading = false;
                match entries {
                    Ok(e) => { self.logs_error = None; self.logs = e; }
                    Err(e) => self.logs_error = Some(e),
                }
                if !levels.is_empty() { self.log_levels = levels; }
                if !sources.is_empty() { self.log_sources = sources; }
                self.log_scroll.scroll_to_bottom();
            }
            Msg::SettingsSaved(res) => {
                self.settings_saving = false;
                match res {
                    Ok(v) => {
                        self.apply_server_dto(&v);
                        self.server = v;
                        self.settings_error = None;
                        self.pending_toast = Some((true, "Settings saved".into(), "Server settings were updated.".into()));
                        self.refresh_messages(cx);
                    }
                    Err(e) => self.settings_error = Some(e),
                }
            }
            Msg::ServerRunning(res) => match res {
                Ok(v) => {
                    self.apply_server_dto(&v);
                    self.server = v;
                }
                Err(e) => {
                    self.pending_toast = Some((false, "Server update failed".into(), e));
                }
            },
            Msg::ActionDone { ok, title, body } => {
                self.pending_toast = Some((ok, title, body));
            }
            Msg::ComposeAttachments(items) => {
                self.compose_attachments.extend(items);
            }
            Msg::FirstRunCheck { fresh } => {
                if !self.getting_started_seen && fresh {
                    self.pending_open_getting_started = true;
                } else if !self.getting_started_seen {
                    self.mark_getting_started_seen();
                }
            }
            Msg::NewMessages { initial, mailbox, result } => {
                if mailbox != self.notification_mailbox {
                    cx.notify();
                    return;
                }
                self.notification_loading = false;
                match result {
                    Ok(messages) => {
                        if initial {
                            self.notification_initialized = true;
                            if let Some(first) = messages.first() {
                                self.notification_baseline_id = Some(first.id.clone());
                                self.notification_baseline_date = first.received_date.clone();
                            }
                        } else if self.notification_initialized {
                            let baseline_date = self.notification_baseline_date.clone();
                            let baseline_id = self.notification_baseline_id.clone();
                            let new_messages: Vec<MessageSummary> = messages
                                .into_iter()
                                .filter(|m| {
                                    if baseline_date.is_empty() {
                                        true
                                    } else {
                                        m.received_date > baseline_date
                                            || (m.received_date == baseline_date && Some(&m.id) != baseline_id.as_ref())
                                    }
                                })
                                .collect();
                            if !new_messages.is_empty() {
                                if let Some(first) = new_messages.first() {
                                    self.notification_baseline_id = Some(first.id.clone());
                                    self.notification_baseline_date = first.received_date.clone();
                                }
                                self.notify_new_messages(new_messages, cx);
                            }
                        }
                    }
                    Err(_) if initial => {
                        self.notification_initialized = false;
                    }
                    Err(_) => {}
                }
                if self.notification_pending {
                    self.notification_pending = false;
                    if self.notification_initialized {
                        self.refresh_new_messages(cx);
                    } else {
                        self.start_notification_tracking(cx);
                    }
                }
            }
            Msg::NotificationActivated => {
                if let Some(latest) = self.notification_batch.first().cloned() {
                    self.nav = "messages".into();
                    if self.selected_folder != "INBOX" {
                        self.selected_folder = "INBOX".into();
                        self.refresh_mailbox_folders(self.selected_mailbox.clone(), cx);
                    }
                    self.open_message(latest.id);
                }
                self.notification_batch.clear();
                self.notification_active = false;
            }
            Msg::NotificationClosed(seq) => {
                if seq == self.notification_seq {
                    self.notification_batch.clear();
                    self.notification_active = false;
                }
            }
            Msg::GettingStartedDismissed => {
                if !self.getting_started_seen {
                    self.mark_getting_started_seen();
                }
            }
        }
        cx.notify();
    }

    fn apply_server_dto(&mut self, v: &Value) {
        self.settings_editable = sbool(v, "settingsAreEditable");
        self.settings_locked = v
            .get("lockedSettings")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, val)| (k.clone(), val.as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        self.settings = v.clone();
        self.pending_settings = Some(v.clone());
        #[cfg(windows)]
        if v.get("desktopMinimiseToTrayIcon").is_some() {
            crate::tray::set_minimise_to_tray(sbool(v, "desktopMinimiseToTrayIcon"));
        }
    }

    pub(crate) fn apply_client_dark_mode(&mut self, cx: &mut Context<Self>) {
        let appearance = match self.client_dark_mode.as_ref() {
            "dark" => FluentAppearance::Dark,
            _ => FluentAppearance::Light,
        };
        FluentTheme::change(appearance, cx);
        cx.notify();
    }

    pub(crate) fn preview_is_dark(&self) -> bool {
        match self.preview_color_scheme.as_ref() {
            "dark" => true,
            "light" => false,
            // Auto / Auto (force) follow the application theme; the native
            // Fluent shell uses the light theme.
            _ => false,
        }
    }

    pub(crate) fn preview_dark_forced(&self, supports_dark: bool) -> bool {
        self.preview_is_dark() && !supports_dark && self.preview_color_scheme.as_ref() != "auto"
    }

    pub(crate) fn set_preview_color_scheme(&mut self, value: &str, cx: &mut Context<Self>) {
        self.preview_color_scheme = value.to_string().into();
        save_preview_color_scheme(value);
        cx.notify();
    }

    pub fn debug_set_preview_toolbar(&mut self, viewport_id: &str, zoom: &str, color_scheme: &str, rotate: bool, cx: &mut Context<Self>) {
        self.preview_viewport = viewport_id.into();
        self.preview_zoom = zoom.into();
        self.preview_color_scheme = color_scheme.into();
        self.preview_rotate = rotate;
        cx.notify();
    }

    pub(crate) fn rebuild_html_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_browser_html = None;
        if self.html_body.is_empty() {
            self.html_doc = None;
            self.html_was_sanitized = false;
            cx.notify();
            return;
        }
        let doc = html_preview::HtmlDocument::parse(&self.html_body, self.html_sanitize_enabled);
        self.html_was_sanitized = doc.was_sanitized && self.html_sanitize_enabled;
        self.html_doc = Some(doc);
        cx.notify();
    }

    pub(crate) fn disable_html_sanitization(&mut self, cx: &mut Context<Self>) {
        self.html_sanitize_enabled = false;
        self.html_was_sanitized = false;
        self.rebuild_html_preview(cx);
    }

    pub(crate) fn any_dialog_open(&self) -> bool {
        self.compose_dialog.is_open()
            || self.relay_dialog.is_open()
            || self.clear_dialog.is_open()
            || self.expr_dialog.is_open()
            || self.getting_started_dialog.is_open()
    }

    /// Cached standalone HTML document for the real browser preview surface.
    /// Rebuilt only when the message, sanitization mode or colour-scheme
    /// override changes; zoom/viewport/rotation changes reuse the document.
    pub(crate) fn browser_preview_html(&mut self) -> Option<std::sync::Arc<str>> {
        let doc = self.html_doc.as_ref()?;
        let is_dark = self.preview_is_dark();
        let support_dark = doc.supports_dark_mode;
        let force_dark = self.preview_dark_forced(support_dark);
        #[cfg(target_arch = "wasm32")]
        let base_href: Option<String> = None;
        #[cfg(not(target_arch = "wasm32"))]
        let base_href = Some(format!("{}/", self.api.base_url().trim_end_matches('/')));
        let key = format!(
            "{}|{}|{}|{}|{}",
            self.selected_message.as_deref().unwrap_or(""),
            self.html_sanitize_enabled,
            is_dark,
            force_dark,
            base_href.as_deref().unwrap_or("")
        );
        if let Some((cached_key, cached)) = &self.preview_browser_html {
            if cached_key == &key {
                return Some(cached.clone());
            }
        }
        // The browser/WASM surface applies forced dark mode as a CSS filter on
        // the iframe element itself (matching the reference component); embed
        // the inversion style in the document only for the native webview.
        let embed_force_dark = cfg!(not(target_arch = "wasm32")) && force_dark;
        let html = doc.to_preview_html(is_dark, embed_force_dark, base_href.as_deref());
        let html: std::sync::Arc<str> = html.into();
        self.preview_browser_html = Some((key, html.clone()));
        Some(html)
    }

    fn refresh_mailbox_folders(&mut self, mailbox: String, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn(tx, async move {
            let folders = api
                .get_json::<Vec<String>>(&format!("/api/Messages/folders?mailboxName={}", encode(&mailbox)))
                .await
                .unwrap_or_default();
            Msg::MailboxFolders { mailbox, folders }
        });
        cx.notify();
    }

    fn refresh_all_mailbox_folders(&mut self, cx: &mut Context<Self>) {
        let names: Vec<String> = self
            .mailboxes
            .iter()
            .filter_map(|m| m.name.clone())
            .filter(|name| !self.mailbox_folders.contains_key(name))
            .collect();
        for name in names {
            self.refresh_mailbox_folders(name, cx);
        }
    }

    fn refresh_folders(&mut self, cx: &mut Context<Self>) {
        self.refresh_mailbox_folders(self.selected_mailbox.clone(), cx);
    }

    pub(crate) fn refresh_unread_counts(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let mut targets: Vec<(String, String)> = Vec::new();
        for mailbox in &self.mailboxes {
            let Some(name) = mailbox.name.clone() else { continue };
            let folders = self
                .mailbox_folders
                .get(&name)
                .cloned()
                .filter(|folders| !folders.is_empty())
                .unwrap_or_else(|| vec!["INBOX".into()]);
            for folder in folders {
                targets.push((name.clone(), folder));
            }
        }
        if targets.is_empty() {
            targets.push(("Default".into(), "INBOX".into()));
        }
        spawn(tx, async move {
            // The upstream API has no unread-count endpoint; derive folder counts
            // from the same message-summary list the reference web UI uses.
            let mut counts: BTreeMap<String, BTreeMap<String, i32>> = BTreeMap::new();
            for (mailbox, folder) in targets {
                let url = format!(
                    "/api/Messages?mailboxName={}&folderName={}&page=1&pageSize=100000&sortColumn=receivedDate&sortIsDescending=false",
                    encode(&mailbox),
                    encode(&folder),
                );
                match api.get_json::<Paged<MessageSummary>>(&url).await {
                    Ok(page) => {
                        let unread = page.results.iter().filter(|m| m.is_unread).count() as i32;
                        counts.entry(mailbox).or_default().insert(folder, unread);
                    }
                    Err(e) => return Msg::UnreadCounts(Err(e.to_string())),
                }
            }
            Msg::UnreadCounts(Ok(counts))
        });
        cx.notify();
    }

    pub(crate) fn refresh_messages(&mut self, cx: &mut Context<Self>) {
        if self.messages_loading { return; }
        self.messages_loading = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let mailbox = if self.selected_mailbox.is_empty() { "Default".to_string() } else { self.selected_mailbox.clone() };
        let folder = if self.selected_folder.is_empty() { "INBOX".to_string() } else { self.selected_folder.clone() };
        let search = self.search_text.clone();
        let sort_col = match self.sort_col { 1 => "from", 2 => "to", 3 => "subject", 4 => "attachmentCount", _ => "receivedDate" };
        let sort_desc = self.sort_desc;
        let page = self.page.max(1);
        let page_size = self.page_size.max(1);
        spawn(tx, async move {
            let mut url = format!(
                "/api/Messages?mailboxName={}&folderName={}&page={}&pageSize={}&sortColumn={}&sortIsDescending={}",
                encode(&mailbox), encode(&folder), page, page_size, sort_col, sort_desc
            );
            if !search.trim().is_empty() { url.push_str(&format!("&searchTerms={}", encode(search.trim()))); }
            Msg::Messages(api.get_json::<Paged<MessageSummary>>(&url).await.map_err(|e| e.to_string()))
        });
        cx.notify();
    }

    pub(crate) fn mark_getting_started_seen(&mut self) {
        if !self.getting_started_seen {
            self.getting_started_seen = true;
            save_local_pref("getting-started-seen", "1");
        }
    }

    pub(crate) fn start_notification_tracking(&mut self, cx: &mut Context<Self>) {
        let mailbox = if self.selected_mailbox.is_empty() { "Default".to_string() } else { self.selected_mailbox.clone() };
        if self.notification_mailbox == mailbox && (self.notification_initialized || self.notification_loading) {
            return;
        }
        self.notification_mailbox = mailbox.clone();
        self.notification_initialized = false;
        self.notification_loading = true;
        self.notification_pending = false;
        self.notification_baseline_id = None;
        self.notification_baseline_date.clear();
        self.notification_batch.clear();
        self.notification_active = false;
        #[cfg(target_arch = "wasm32")]
        request_browser_notification_permission();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let mb = mailbox.clone();
        spawn(tx, async move {
            let url = format!("/api/Messages/new?mailboxName={}&pageSize=50", encode(&mb));
            let result = api.get_json::<Vec<MessageSummary>>(&url).await.map_err(|e| e.to_string());
            Msg::NewMessages { initial: true, mailbox: mb, result }
        });
        cx.notify();
    }

    pub(crate) fn refresh_new_messages(&mut self, cx: &mut Context<Self>) {
        let mailbox = if self.selected_mailbox.is_empty() { "Default".to_string() } else { self.selected_mailbox.clone() };
        if self.notification_mailbox != mailbox {
            self.start_notification_tracking(cx);
            return;
        }
        if !self.notification_initialized {
            if self.notification_loading {
                self.notification_pending = true;
            } else {
                self.start_notification_tracking(cx);
            }
            return;
        }
        if self.notification_loading {
            self.notification_pending = true;
            return;
        }
        self.notification_loading = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let mb = mailbox.clone();
        let last_seen = self.notification_baseline_id.clone().unwrap_or_default();
        spawn(tx, async move {
            let url = format!(
                "/api/Messages/new?mailboxName={}&lastSeenMessageId={}&pageSize=50",
                encode(&mb), encode(&last_seen)
            );
            let result = api.get_json::<Vec<MessageSummary>>(&url).await.map_err(|e| e.to_string());
            Msg::NewMessages { initial: false, mailbox: mb, result }
        });
        cx.notify();
    }

    fn notify_new_messages(&mut self, messages: Vec<MessageSummary>, cx: &mut Context<Self>) {
        for message in messages.into_iter().rev() {
            if !self.notification_batch.iter().any(|m| m.id == message.id) {
                self.notification_batch.insert(0, message);
            }
        }
        if self.notification_batch.is_empty() {
            return;
        }
        let count = self.notification_batch.len();
        let title = format!("smtp4dev: {count} new message(s) received.");
        let mut lines: Vec<String> = self
            .notification_batch
            .iter()
            .take(5)
            .map(|m| format!("From: {} - {}", m.from.clone().unwrap_or_default(), m.subject.clone().unwrap_or_default()))
            .collect();
        if count > 5 {
            lines.push("...".into());
        }
        let body = lines.join("\n");
        self.notification_seq = self.notification_seq.wrapping_add(1);
        let seq = self.notification_seq;
        #[cfg(target_arch = "wasm32")]
        {
            self.show_browser_notification(&title, &body, seq);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            cx.show_system_notification(gpui_fluent_ui::SystemNotification {
                tag: NOTIFICATION_TAG.into(),
                title: title.into(),
                body: body.into(),
                actions: Vec::new(),
            });
            let timer_tx = self.tx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(10));
                let _ = timer_tx.send(Msg::NotificationClosed(seq));
            });
        }
        if self.auto_view_new {
            if let Some(latest) = self.notification_batch.first().cloned() {
                self.nav = "messages".into();
                if self.selected_folder != "INBOX" {
                    self.selected_folder = "INBOX".into();
                    self.refresh_mailbox_folders(self.selected_mailbox.clone(), cx);
                }
                self.open_message(latest.id);
            }
        }
        cx.notify();
    }

    #[cfg(target_arch = "wasm32")]
    fn show_browser_notification(&mut self, title: &str, body: &str, seq: u64) {
        use wasm_bindgen::JsCast as _;
        if web_sys::Notification::permission() != web_sys::NotificationPermission::Granted {
            return;
        }
        let options = web_sys::NotificationOptions::new();
        options.set_body(body);
        options.set_tag("newmessages");
        options.set_silent(Some(self.notification_active));
        let Ok(notification) = web_sys::Notification::new_with_options(title, &options) else {
            return;
        };
        self.notification_active = true;
        CURRENT_NOTIFICATION.with(|current| {
            *current.borrow_mut() = Some(notification.clone());
        });
        let click_tx = self.tx.clone();
        let click = wasm_bindgen::closure::Closure::once_into_js(move |_: web_sys::Event| {
            let _ = click_tx.send(Msg::NotificationActivated);
        });
        notification.set_onclick(Some(click.unchecked_ref()));
        let close_tx = self.tx.clone();
        let close = wasm_bindgen::closure::Closure::once_into_js(move |_: web_sys::Event| {
            let _ = close_tx.send(Msg::NotificationClosed(seq));
        });
        notification.set_onclose(Some(close.unchecked_ref()));
        let timeout_notification = notification.clone();
        let timeout = wasm_bindgen::closure::Closure::once_into_js(move || {
            timeout_notification.close();
        });
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(timeout.unchecked_ref(), 10_000);
        }
    }

    pub(crate) fn open_message(&mut self, id: String) {
        self.selected_message = Some(id.clone());
        self.detail_loading = true;
        self.detail = None;
        self.message_error = None;
        self.analysis = None;
        self.analysis_error = None;
        self.detail_tab = "view".into();
        self.preview_tab = if self.html_body.is_empty() { "html".into() } else { "html".into() };
        self.html_body.clear();
        self.html_text.clear();
        self.html_doc = None;
        self.preview_browser_html = None;
        self.html_was_sanitized = false;
        self.plain_body.clear();
        self.raw_source.clear();
        self.selected_part = None;
        self.part_tab = "preview".into();
        self.part_loading = false;
        self.part_error = None;
        self.part_source.clear();
        self.part_raw.clear();
        self.part_preview = None;
        self.detail_scroll = ScrollHandle::new();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let id_for_task = id.clone();
        spawn(tx, async move {
            let result: Result<Box<DetailBundle>, String> = async {
                let detail: MessageDetail = api.get_json(&format!("/api/Messages/{}", id_for_task)).await?;
                let html = if detail.has_html_body { api.get_text(&format!("/api/Messages/{}/html", id_for_task)).await.unwrap_or_default() } else { String::new() };
                let plain = if detail.has_plain_text_body { api.get_text(&format!("/api/Messages/{}/plaintext", id_for_task)).await.unwrap_or_default() } else { String::new() };
                let source = api.get_text(&format!("/api/Messages/{}/source", id_for_task)).await.unwrap_or_default();
                let analysis = api.get_json::<AnalysisDetails>(&format!("/api/Messages/{}/analysis", id_for_task)).await.ok();
                // Mark as read like the web UI does when opening a message.
                let _ = api.post_empty(&format!("/api/Messages/{}/markRead", id_for_task)).await;
                Ok(Box::new(DetailBundle { detail, html, plain, source, analysis }))
            }.await;
            Msg::Detail { id: id, result }
        });
    }

    pub(crate) fn select_part(&mut self, part_id: String, headers: Vec<Header>, cx: &mut Context<Self>) {
        let Some(message_id) = self.selected_message.clone() else { return };
        self.selected_part = Some(part_id.clone());
        self.part_tab = "preview".into();
        self.part_loading = true;
        self.part_error = None;
        self.part_source.clear();
        self.part_raw.clear();
        self.part_preview = None;
        let content_type = headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("Content-Type"))
            .map(|h| h.value.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
            .unwrap_or_default();
        let previewable = matches!(content_type.as_str(), "image/png" | "image/jpeg" | "image/gif" | "image/webp");
        let api = self.api.clone();
        let tx = self.tx.clone();
        let id_task = message_id.clone();
        let pid_task = part_id.clone();
        spawn(tx, async move {
            let result: Result<Box<PartBundle>, String> = async {
                let source = api.get_text(&format!("/api/Messages/{}/part/{}/source", encode(&id_task), encode(&pid_task))).await.unwrap_or_default();
                let raw = api.get_text(&format!("/api/Messages/{}/part/{}/raw", encode(&id_task), encode(&pid_task))).await.unwrap_or_default();
                let preview = if previewable {
                    match html_preview::load_preview_image(
                        &api,
                        &format!("api/Messages/{}/part/{}/content?download=false", encode(&id_task), encode(&pid_task)),
                    ).await {
                        Some(image) => PartPreview::Image(image),
                        None => PartPreview::NotPreviewable,
                    }
                } else {
                    PartPreview::NotPreviewable
                };
                Ok(Box::new(PartBundle { source, raw, preview }))
            }.await;
            Msg::PartBundle { id: id_task, part_id: pid_task, result }
        });
        cx.notify();
    }

    fn fetch_analysis(&mut self, id: String) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn(tx, async move {
            let result = api.get_json::<AnalysisDetails>(&format!("/api/Messages/{}/analysis", id)).await.map_err(|e| e.to_string());
            Msg::Analysis { id, result }
        });
    }

    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        self.refresh_messages(cx);
        if self.nav == "sessions" { self.refresh_sessions(cx); }
        if self.nav == "log" { self.refresh_logs(cx); }
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn(tx, async move { Msg::Server(api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
        cx.notify();
    }

    fn set_server_running(&mut self, running: bool, cx: &mut Context<Self>) {
        if !self.settings_editable || !self.server.is_object() { return; }
        let mut payload = self.server.clone();
        payload["isRunning"] = json!(running);
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn(tx, async move {
            let result = match api.post_json("/api/Server", &payload).await {
                Ok(_) => api.get_value("/api/Server").await,
                Err(e) => Err(e),
            };
            Msg::ServerRunning(result)
        });
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Actions
    // ---------------------------------------------------------------------
    fn delete_selected_message(&mut self, id: String, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let tx2 = tx.clone();
        spawn(tx, async move {
            let res = api.delete(&format!("/api/Messages/{}", id)).await;
            let _ = tx2.send(Msg::ActionDone {
                ok: res.is_ok(),
                title: if res.is_ok() { "Message deleted".into() } else { "Delete failed".into() },
                body: res.err().unwrap_or_default(),
            });
            Msg::Tick
        });
        self.selected_message = None;
        self.detail = None;
        self.refresh_messages(cx);
    }

    fn toggle_read_selected(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.clone() else { return };
        let api = self.api.clone();
        let tx = self.tx.clone();
        let id = detail.id.clone();
        // There is no unread endpoint; Delete/Unread is not supported by the API, markRead is idempotent.
        spawn(tx, async move {
            let res = api.post_empty(&format!("/api/Messages/{}/markRead", id)).await;
            Msg::ActionDone { ok: res.is_ok(), title: "Message marked read".into(), body: res.err().unwrap_or_default() }
        });
        let _ = detail;
        cx.notify();
    }

    fn open_compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compose_is_reply = false;
        self.compose_reply_id = None;
        self.compose_error = None;
        self.compose_attachments.clear();
        self.pending_compose = Some(ComposePrefill { to: String::new(), cc: String::new(), from: String::new(), subject: String::new(), body: String::new() });
        self.compose_dialog.open(window, cx);
        cx.notify();
    }

    fn open_reply(&mut self, reply_all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.clone() else { return };
        let from = detail.from.clone().unwrap_or_default();
        let mut to = from.clone();
        let mut cc = String::new();
        if reply_all {
            let lower_from = from.to_ascii_lowercase();
            let extras: Vec<String> = detail.to.iter().chain(detail.cc.iter())
                .filter(|a| !a.eq_ignore_ascii_case(&from) && !a.to_ascii_lowercase().contains(&lower_from))
                .cloned().collect();
            if !extras.is_empty() { to = extras.join(", "); }
            cc = detail.cc.join(", ");
        }
        let subject = detail.subject.clone().unwrap_or_default();
        let subject = if subject.to_ascii_lowercase().starts_with("re:") { subject } else { format!("RE: {subject}") };
        let plain = if !self.plain_body.is_empty() { self.plain_body.clone() } else { self.html_text.clone() };
        let quoted = plain.lines().map(|l| format!("&gt; {l}")).collect::<Vec<_>>().join("<br>");
        let body = format!("<p></p><br><blockquote><p>On {}, {} wrote:</p>{}</blockquote>", short_date(&detail.received_date), from, quoted);
        self.compose_is_reply = true;
        self.compose_reply_id = Some(detail.id.clone());
        self.compose_error = None;
        self.compose_attachments.clear();
        self.pending_compose = Some(ComposePrefill { to, cc, from: String::new(), subject, body });
        self.compose_dialog.open(window, cx);
        cx.notify();
    }

    fn send_compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.compose_sending { return; }
        let to = self.compose_to.read(cx).value().to_string();
        let cc = self.compose_cc.read(cx).value().to_string();
        let bcc = self.compose_bcc.read(cx).value().to_string();
        let from = self.compose_from.read(cx).value().to_string();
        let subject = self.compose_subject.read(cx).value().to_string();
        let body = self.compose_body.read(cx).value().to_string();
        if to.trim().is_empty() && cc.trim().is_empty() && bcc.trim().is_empty() {
            self.compose_error = Some("At least one recipient is required.".into());
            cx.notify();
            return;
        }
        if from.trim().is_empty() {
            self.compose_error = Some("A sender address is required.".into());
            cx.notify();
            return;
        }
        let endpoint = match (&self.compose_reply_id, self.compose_is_reply) {
            (Some(id), true) => format!("/api/Messages/{}/reply", id),
            _ => "/api/Messages/send".to_string(),
        };
        let url = format!(
            "{}?to={}&cc={}&bcc={}&from={}&deliverToAll=false&subject={}",
            endpoint, encode(&to), encode(&cc), encode(&bcc), encode(&from), encode(&subject)
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.compose_sending = true;
        self.compose_error = None;
        let attachments = self.compose_attachments.clone();
        self.compose_attachments.clear();
        spawn(tx, async move {
            let res = match build_compose_multipart(&body, &attachments) {
                Some((content_type, bytes)) => api.post_bytes(&url, &content_type, &bytes).await,
                None => api.post_text(&url, "text/html", &body).await,
            };
            Msg::ActionDone {
                ok: res.is_ok(),
                title: if res.is_ok() { "Message sent".into() } else { "Send failed".into() },
                body: res.err().unwrap_or_default(),
            }
        });
        self.compose_sending = false;
        self.compose_dialog.close(window, cx);
        cx.notify();
    }

    fn retry_send_result_sync(&mut self, ok: bool, msg: String) {
        if !ok { self.compose_error = Some(msg); }
    }

    fn open_relay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.clone() else { return };
        let to = detail.to.join(", ");
        self.relay_message_id = Some(detail.id.clone());
        self.relay_error = None;
        self.pending_relay_to = Some(to);
        self.relay_dialog.open(window, cx);
        cx.notify();
    }

    fn relay_available(&self) -> bool {
        self.server
            .get("relaySmtpServer")
            .and_then(Value::as_str)
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    }

    fn open_relay_for_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_message.clone() else { return };
        let to = self
            .messages
            .results
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.to.join(", "))
            .or_else(|| self.detail.as_ref().map(|d| d.to.join(", ")))
            .unwrap_or_default();
        self.relay_message_id = Some(id);
        self.relay_error = None;
        self.pending_relay_to = Some(to);
        self.relay_dialog.open(window, cx);
        cx.notify();
    }

    fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        let mailbox = self.selected_mailbox.clone();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let tx2 = tx.clone();
        spawn(tx, async move {
            let res = api
                .post_empty(&format!("/api/Messages/markAllRead?mailboxName={}", encode(&mailbox)))
                .await;
            let _ = tx2.send(Msg::ActionDone {
                ok: res.is_ok(),
                title: if res.is_ok() { "Messages marked read".into() } else { "Mark read failed".into() },
                body: res.err().unwrap_or_default(),
            });
            Msg::Tick
        });
        self.refresh_messages(cx);
    }

    fn open_clear_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_mailbox.is_empty() { return; }
        self.pending_clear_mailbox = Some(self.selected_mailbox.clone());
        self.clear_dialog.open(window, cx);
        cx.notify();
    }

    fn confirm_clear_mailbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mailbox) = self.pending_clear_mailbox.take() else { return };
        let api = self.api.clone();
        let tx = self.tx.clone();
        let tx2 = tx.clone();
        spawn(tx, async move {
            let res = api
                .delete(&format!("/api/Messages?mailboxName={}", encode(&mailbox)))
                .await;
            let _ = tx2.send(Msg::ActionDone {
                ok: res.is_ok(),
                title: if res.is_ok() { "Mailbox cleared".into() } else { "Clear failed".into() },
                body: res.err().unwrap_or_default(),
            });
            Msg::Tick
        });
        self.selected_message = None;
        self.detail = None;
        self.clear_dialog.close(window, cx);
        self.refresh_messages(cx);
    }

    fn download_selected_message(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_message.clone() else { return };
        let url = format!("{}/api/Messages/{}/download", self.api.base_url(), id);
        cx.open_url(&url);
    }

    pub(crate) fn open_attachment(&mut self, url: String, cx: &mut Context<Self>) {
        let base = self.api.base_url().trim_end_matches('/').to_string();
        let full = if url.starts_with("http://") || url.starts_with("https://") {
            url
        } else if url.starts_with('/') {
            format!("{base}{url}")
        } else {
            format!("{base}/{url}")
        };
        cx.open_url(&full);
    }

    fn choose_eml_files(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = cx;
            self.choose_eml_files_web();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let selection = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: Some("Import EML files".into()),
            });
            cx.spawn(async move |this, cx| {
                let Ok(Ok(Some(paths))) = selection.await else { return; };
                let files = cx.background_spawn(async move {
                    paths
                        .into_iter()
                        .filter_map(|path| {
                            let name = path.file_name()?.to_string_lossy().to_string();
                            let bytes = std::fs::read(&path).ok()?;
                            Some((name, bytes))
                        })
                        .collect::<Vec<_>>()
                }).await;
                let _ = this.update(cx, |app, cx| {
                    if !files.is_empty() {
                        let _ = app.tx.send(Msg::ImportFiles(files));
                        cx.notify();
                    }
                });
            }).detach();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn choose_eml_files_web(&self) {
        use wasm_bindgen::{JsCast as _, closure::Closure};
        use wasm_bindgen_futures::JsFuture;
        use web_sys::HtmlInputElement;

        let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
        let Ok(element) = document.create_element("input") else { return };
        let Ok(input) = element.dyn_into::<HtmlInputElement>() else { return };
        input.set_type("file");
        input.set_accept(".eml,message/rfc822");
        input.set_multiple(true);
        let _ = input.style().set_property("display", "none");
        let Some(body) = document.body() else { return };
        if body.append_child(&input).is_err() { return; }

        let selected_input = input.clone();
        let tx = self.tx.clone();
        let handler = Closure::once_into_js(move |_event: web_sys::Event| {
            let files = selected_input.files();
            selected_input.remove();
            let Some(files) = files else { return };
            wasm_bindgen_futures::spawn_local(async move {
                let mut out = Vec::new();
                for index in 0..files.length() {
                    let Some(file) = files.item(index) else { continue };
                    let Ok(buffer) = JsFuture::from(file.array_buffer()).await else { continue };
                    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                    out.push((file.name(), bytes));
                }
                if !out.is_empty() {
                    let _ = tx.send(Msg::ImportFiles(out));
                }
            });
        });
        input.set_onchange(Some(handler.unchecked_ref()));
        input.click();
    }

    pub(crate) fn open_expression_editor(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let value = sstr(&self.settings, key);
        self.expr_field = Some(key);
        self.expr_validation = None;
        self.expr_sections = [false; 4];
        self.expr_expanded = None;
        self.expr_input.update(cx, |state, cx| state.set_value(value, window, cx));
        self.expr_dialog.open(window, cx);
        cx.notify();
    }

    pub(crate) fn close_expression_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.expr_dialog.close(window, cx);
        cx.notify();
    }

    pub(crate) fn save_expression_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.expr_validation, Some((false, _))) { return; }
        let value = self.expr_input.read(cx).value().to_string();
        if let Some(key) = self.expr_field {
            if let Some(obj) = self.settings.as_object_mut() {
                if let Some((_, slot)) = obj.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                    *slot = Value::String(value);
                } else {
                    obj.insert(key.to_string(), Value::String(value));
                }
                self.settings_dirty = true;
            } else {
                self.settings = json!({ key: value });
                self.settings_dirty = true;
            }
        }
        let key = self.expr_field.unwrap_or("credentialsValidationExpression");
        if let Some(entity) = self.settings_inputs.get(key).cloned() {
            entity.update(cx, |state, cx| state.set_value(self.expr_input.read(cx).value().to_string(), window, cx));
        }
        self.expr_dialog.close(window, cx);
        cx.notify();
    }

    pub(crate) fn validate_expression_editor(&mut self, cx: &mut Context<Self>) {
        let value = self.expr_input.read(cx).value().to_string();
        #[cfg(not(target_arch = "wasm32"))]
        let validation = smtp4dev_core::scripting::validate_js_expression(&value);
        #[cfg(target_arch = "wasm32")]
        let validation: Result<(), String> = {
            let body = serde_json::to_string(&format!("return {value}"))
                .unwrap_or_else(|_| "\"return\"".into());
            js_sys::eval(&format!("new Function({body})"))
                .map(|_| ())
                .map_err(|error| error.as_string().unwrap_or_else(|| format!("{error:?}")))
        };
        self.expr_validation = Some(match validation {
            Ok(()) => (true, "Expression syntax is valid".to_string()),
            Err(e) => (false, format!("Syntax error: {e}")),
        });
        cx.notify();
    }

    pub(crate) fn insert_expression_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.expr_input.read(cx).value().to_string();
        self.expr_input.update(cx, |state, cx| state.set_value(format!("{current}{text}"), window, cx));
        cx.notify();
    }

    pub(crate) fn toggle_expr_section(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.expr_sections.len() {
            self.expr_sections[index] = !self.expr_sections[index];
            cx.notify();
        }
    }

    pub(crate) fn toggle_expr_variable(&mut self, name: &'static str, cx: &mut Context<Self>) {
        if self.expr_expanded == Some(name) { self.expr_expanded = None; } else { self.expr_expanded = Some(name); }
        cx.notify();
    }

    fn choose_attachments(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = cx;
            self.choose_attachments_web();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = selection.await else { return; };
            let items = cx.background_spawn(async move {
                let mut out: Vec<ComposeAttachment> = Vec::new();
                for path in paths {
                    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else { continue; };
                    let Ok(data) = std::fs::read(&path) else { continue; };
                    out.push(make_compose_attachment(name, None, &data));
                }
                out
            }).await;
            let _ = this.update(cx, |app, cx| {
                if !items.is_empty() { app.compose_attachments.extend(items); }
                cx.notify();
            });
        }).detach();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn choose_attachments_web(&self) {
        use wasm_bindgen::{JsCast as _, closure::Closure};
        use wasm_bindgen_futures::JsFuture;
        use web_sys::HtmlInputElement;

        let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
        let Ok(element) = document.create_element("input") else { return };
        let Ok(input) = element.dyn_into::<HtmlInputElement>() else { return };
        input.set_type("file");
        input.set_multiple(true);
        let _ = input.style().set_property("display", "none");
        let Some(body) = document.body() else { return };
        if body.append_child(&input).is_err() { return; }

        let selected_input = input.clone();
        let tx = self.tx.clone();
        let handler = Closure::once_into_js(move |_event: web_sys::Event| {
            let files = selected_input.files();
            selected_input.remove();
            let Some(files) = files else { return };
            wasm_bindgen_futures::spawn_local(async move {
                let mut attachments = Vec::new();
                for index in 0..files.length() {
                    let Some(file) = files.item(index) else { continue };
                    let Ok(buffer) = JsFuture::from(file.array_buffer()).await else { continue };
                    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                    let name = file.name();
                    let content_type = file.type_();
                    attachments.push(make_compose_attachment(name, Some(&content_type), &bytes));
                }
                let _ = tx.send(Msg::ComposeAttachments(attachments));
            });
        });
        input.set_onchange(Some(handler.unchecked_ref()));
        let cancelled_input = input.clone();
        let cancel_handler = Closure::once_into_js(move |_event: web_sys::Event| {
            cancelled_input.remove();
        });
        if input
            .add_event_listener_with_callback("cancel", cancel_handler.unchecked_ref())
            .is_err()
        {
            input.remove();
            return;
        }
        input.click();
    }

    fn send_relay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.relay_message_id.clone() else { return };
        let to = self.relay_to.read(cx).value().to_string();
        let targets: Vec<String> = to.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.relay_sending = true;
        self.relay_error = None;
        spawn(tx, async move {
            let res = api.post_json(&format!("/api/Messages/{}/relay", id), &json!({ "overrideRecipientAddresses": targets })).await;
            Msg::ActionDone {
                ok: res.is_ok(),
                title: if res.is_ok() { "Relay requested".into() } else { "Relay failed".into() },
                body: res.err().unwrap_or_default(),
            }
        });
        self.relay_sending = false;
        self.relay_dialog.close(window, cx);
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Pending UI synchronisation (needs a Window)
    // ---------------------------------------------------------------------
    pub(crate) fn apply_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_close_getting_started {
            self.pending_close_getting_started = false;
            if self.getting_started_dialog.is_open() {
                self.getting_started_dialog.close(window, cx);
            }
        }
        if self.pending_open_getting_started {
            self.pending_open_getting_started = false;
            if !self.getting_started_seen && !self.getting_started_dialog.is_open() {
                self.getting_started_dialog.open(window, cx);
            }
        }
        if let Some(v) = self.pending_settings.take() {
            settings::fill_settings_inputs(self, &v, window, cx);
        }
        if let Some(p) = self.pending_compose.take() {
            self.compose_to.update(cx, |s, cx| s.set_value(p.to, window, cx));
            self.compose_cc.update(cx, |s, cx| s.set_value(p.cc, window, cx));
            self.compose_from.update(cx, |s, cx| s.set_value(p.from, window, cx));
            self.compose_subject.update(cx, |s, cx| s.set_value(p.subject, window, cx));
            self.compose_body.update(cx, |s, cx| s.set_value(p.body, window, cx));
        }
        if let Some(to) = self.pending_relay_to.take() {
            self.relay_to.update(cx, |s, cx| s.set_value(to, window, cx));
        }
        if let Some(id) = self.pending_open_message.take() {
            self.open_message(id);
        }
        if let Some((ok, title, body)) = self.pending_toast.take() {
            let toast = Toast::new(title)
                .with_intent(if ok { ToastIntent::Success } else { ToastIntent::Error })
                .body(body)
                .dismissible(true);
            dispatch_toast(toast, window, cx);
        }
    }

    // ---------------------------------------------------------------------
    // Programmatic navigation helpers (used by capture and UI tests)
    // ---------------------------------------------------------------------
    fn select_nav_value(&mut self, value: &str, cx: &mut Context<Self>) {
        if let Some(rest) = value.strip_prefix("mailbox:") {
            if let Some((mailbox, folder)) = rest.split_once("|folder:") {
                self.nav = "messages".into();
                self.selected_mailbox = mailbox.to_string();
                self.selected_folder = folder.to_string();
                self.page = 1;
                self.selected_message = None;
                self.detail = None;
                if !self.mailbox_folders.contains_key(mailbox) {
                    self.refresh_mailbox_folders(mailbox.to_string(), cx);
                }
                self.refresh_messages(cx);
                self.start_notification_tracking(cx);
                cx.notify();
                return;
            }
        }
        self.nav = value.to_string().into();
        match value {
            "sessions" => self.refresh_sessions(cx),
            "log" => self.refresh_logs(cx),
            "settings" => {
                let api = self.api.clone();
                let tx = self.tx.clone();
                spawn(tx, async move { Msg::Server(api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
            }
            _ => self.refresh_messages(cx),
        }
        cx.notify();
    }

    pub fn debug_go(&mut self, nav: &str, cx: &mut Context<Self>) {
        self.nav = nav.into();
        match nav {
            "sessions" => self.refresh_sessions(cx),
            "log" => self.refresh_logs(cx),
            "settings" => {
                let api = self.api.clone();
                let tx = self.tx.clone();
                spawn(tx, async move { Msg::Server(api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
            }
            _ => self.refresh_messages(cx),
        }
        cx.notify();
    }

    pub fn debug_open_message(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_message(id);
        cx.notify();
    }

    pub fn debug_detail_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.detail_tab = tab.into();
        if tab == "analysis" {
            if let Some(id) = self.selected_message.clone() { self.fetch_analysis(id); }
        }
        cx.notify();
    }

    pub fn debug_analysis_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.analysis_tab = tab.into();
        cx.notify();
    }

    pub fn debug_open_session(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_session(id);
        cx.notify();
    }

    pub fn debug_open_compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compose_is_reply = false;
        self.compose_reply_id = None;
        self.compose_error = None;
        self.compose_attachments.clear();
        self.pending_compose = Some(ComposePrefill {
            to: "bob@example.com".into(),
            cc: String::new(),
            from: "alice@example.com".into(),
            subject: "Hello from smtp4dev Desktop".into(),
            body: "<p>This message was composed in the native Fluent desktop application.</p>".into(),
        });
        self.compose_dialog.open(window, cx);
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Rendering
    // ---------------------------------------------------------------------
    fn render_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.fluent().colors;
        let version = if self.version.info_version.is_empty() { "3.21.0".to_string() } else { self.version.info_version.clone() };
        let hub_status = if self.hub_connected {
            None
        } else {
            Some(Badge::new("hub-status").label("Connecting...").with_color(BadgeColor::Warning).small())
        };
        let server_loaded = self.server.is_object();
        let server_running = self.server.get("isRunning").and_then(Value::as_bool).unwrap_or(false);
        let server_exception = self.server.get("exception").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let server_port = self.server.get("port").and_then(Value::as_i64).unwrap_or(0);
        let server_editable = self.settings_editable;
        let server_status: AnyElement = if server_loaded {
            let (icon, label) = if server_running {
                (IconName::CheckmarkCircle, format!("SMTP server listening on port {server_port}"))
            } else if server_exception.is_empty() {
                (IconName::DismissCircle, "SMTP server stopped".to_string())
            } else {
                (IconName::ErrorCircle, format!("SMTP server error: {server_exception}"))
            };
            let target_running = !server_running;
            Button::new("server-status")
                .small()
                .subtle()
                .icon(icon)
                .label(label)
                .disabled(!server_editable)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_server_running(target_running, cx)))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        let dark_mode = self.client_dark_mode.as_ref() == "dark";
        let theme_icon = if dark_mode { IconName::WeatherSunny } else { IconName::WeatherMoon };
        let nav_toggle_label = if self.nav_collapsed { "Expand navigation" } else { "Collapse navigation" };
        let title_children = h_flex().gap_2().items_center()
            .child(
                Button::new("nav-toggle")
                    .small()
                    .subtle()
                    .icon(IconName::Navigation)
                    .accessibility_label(nav_toggle_label)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.nav_collapsed = !this.nav_collapsed;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .w(px(112.))
                    .h(px(40.))
                    .items_center()
                    .justify_center()
                    .child(img(app_logo()).w(px(108.)).h(px(40.))),
            )
            .child(Badge::new("version-badge").label(format!("Version {version}")).with_color(BadgeColor::Informative).small())
            .child(Button::new("title-theme").small().subtle().icon(theme_icon).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let next = if this.client_dark_mode.as_ref() == "dark" { "light" } else { "dark" };
                this.client_dark_mode = next.into();
                save_client_preferences(this.page_size, this.auto_view_new, next);
                this.apply_client_dark_mode(cx);
                cx.notify();
            })))
            .when_some(hub_status, |el, badge| el.child(badge))
            .child(server_status);

        let nav_icon_color = colors.neutral_foreground_1;
        let section_label = |label: &'static str| {
            div().px(px(12.)).pt(px(6.)).pb(px(2.)).text_xs().font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.neutral_foreground_3).child(label).into_any_element()
        };
        let mut nav_children: Vec<AnyElement> = Vec::new();

        // Mailboxes group comes first in the sidebar.
        if !self.mailboxes.is_empty() {
            nav_children.push(section_label("Mailboxes"));
            let mailboxes = self.mailboxes.clone();
            for mailbox in mailboxes {
                let Some(name) = mailbox.name.clone() else { continue };
                let category_key = format!("mailbox:{name}");
                let open = self.nav_open_categories.iter().any(|k| k.as_ref() == category_key);
                let folders = self.mailbox_folders.get(&name).cloned().unwrap_or_else(|| vec!["INBOX".into()]);
                let toggle_key = category_key.clone();
                nav_children.push(
                    h_flex().id(SharedString::from(format!("nav-mailbox-{name}")))
                        .w_full().items_center().gap_2().px(px(8.)).py(px(7.)).rounded_md()
                        .cursor_pointer()
                        .child(div().w(px(12.)).flex_none().text_xs().text_color(colors.neutral_foreground_3).child(if open { "▾" } else { "▸" }))
                        .child(upstream_icon(include_bytes!("../../../assets/icons/message-box.svg"), nav_icon_color))
                        .child(div().flex_1().min_w(px(0.)).text_sm().text_ellipsis().line_clamp(3).child(name.clone()))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(pos) = this.nav_open_categories.iter().position(|k| k.as_ref() == toggle_key) {
                                this.nav_open_categories.remove(pos);
                            } else {
                                this.nav_open_categories.push(SharedString::from(toggle_key.clone()));
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                );
                if open {
                    for folder in folders {
                        let selected = self.nav == "messages" && self.selected_mailbox == name && self.selected_folder == folder;
                        let unread = self.unread_counts.get(&name).and_then(|m| m.get(&folder)).copied().unwrap_or(0);
                        let nav_value = format!("mailbox:{name}|folder:{folder}");
                        nav_children.push(
                            h_flex().id(SharedString::from(format!("nav-folder-{name}-{folder}")))
                                .w_full().items_center().gap_2().pl(px(38.)).pr(px(8.)).py(px(6.)).rounded_md()
                                .cursor_pointer()
                                .when(selected, |el| el.bg(colors.neutral_background_1))
                                .child(upstream_icon(include_bytes!("../../../assets/icons/files.svg"), nav_icon_color))
                                .child(div().flex_1().min_w(px(0.)).text_sm().text_ellipsis().line_clamp(3)
                                    .when(unread > 0, |el| el.font_weight(FontWeight::SEMIBOLD))
                                    .child(folder.clone()))
                                .when(unread > 0, |el| el.child(
                                    Badge::new(format!("unread-{name}-{folder}"))
                                        .label(unread.to_string())
                                        .with_color(BadgeColor::Informative)
                                        .small(),
                                ))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select_nav_value(&nav_value, cx)))
                                .into_any_element(),
                        );
                    }
                }
            }
            nav_children.push(div().h(px(1.)).bg(colors.neutral_stroke_2).mx(px(6.)).my(px(6.)).into_any_element());
        }

        // Server group lives below the mailboxes group.
        nav_children.push(section_label("Server"));
        for (value, label, icon_bytes) in [
            ("sessions", "Sessions", include_bytes!("../../../assets/icons/monitor.svg").as_slice()),
            ("log", "Server Log", include_bytes!("../../../assets/icons/document.svg").as_slice()),
        ] {
            let selected = self.nav.as_ref() == value;
            let nav_value = value.to_string();
            nav_children.push(
                h_flex().id(SharedString::from(format!("nav-item-{value}")))
                    .w_full().items_center().gap_2().px(px(8.)).py(px(7.)).rounded_md()
                    .cursor_pointer()
                    .when(selected, |el| el.bg(colors.neutral_background_1))
                    .child(upstream_icon(icon_bytes, nav_icon_color))
                    .child(div().flex_1().min_w(px(0.)).text_sm().child(label))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select_nav_value(&nav_value, cx)))
                    .into_any_element(),
            );
        }
        nav_children.push(div().h(px(1.)).bg(colors.neutral_stroke_2).mx(px(6.)).my(px(6.)).into_any_element());
        let settings_selected = self.nav.as_ref() == "settings";
        nav_children.push(
            h_flex().id("nav-item-settings")
                .w_full().items_center().gap_2().px(px(8.)).py(px(7.)).rounded_md()
                .cursor_pointer()
                .when(settings_selected, |el| el.bg(colors.neutral_background_1))
                .child(upstream_icon(include_bytes!("../../../assets/icons/setting.svg"), nav_icon_color))
                .child(div().flex_1().min_w(px(0.)).text_sm().child("Settings"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.select_nav_value("settings", cx)))
                .into_any_element(),
        );
        nav_children.push(div().h(px(1.)).bg(colors.neutral_stroke_2).mx(px(6.)).my(px(6.)).into_any_element());
        nav_children.push(section_label("Links"));
        let api_url = format!("{}/api", self.api.base_url().trim_end_matches('/'));
        let help_url = "https://github.com/smtp4dev/smtp4dev/blob/master/docs/README.md".to_string();
        let issues_url = "https://github.com/smtp4dev/smtp4dev/issues".to_string();
        for (id, label, icon_bytes, url) in [
            ("nav-link-api", "API", include_bytes!("../../../assets/icons/connection.svg").as_slice(), api_url),
            ("nav-link-help", "Help", include_bytes!("../../../assets/icons/question-filled.svg").as_slice(), help_url),
            ("nav-link-issues", "Issues", include_bytes!("../../../assets/icons/service.svg").as_slice(), issues_url),
        ] {
            let url = url.to_string();
            nav_children.push(
                h_flex().id(id)
                    .w_full().items_center().gap_2().px(px(8.)).py(px(7.)).rounded_md()
                    .cursor_pointer()
                    .child(upstream_icon(icon_bytes, nav_icon_color))
                    .child(div().flex_1().min_w(px(0.)).text_sm().child(label))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url)))
                    .into_any_element(),
            );
        }

        let nav = v_flex()
            .id("main-nav")
            .flex_none()
            .h_full()
            .w(px(220.))
            .p(px(8.))
            .gap(px(2.))
            .overflow_y_scroll()
            .border_r_1()
            .border_color(colors.neutral_stroke_2)
            .children(nav_children);

        if self.nav.as_ref() != "messages" {
            browser_preview::hide();
        }
        let content = match self.nav.as_ref() {
            "sessions" => self.render_sessions(window, cx).into_any_element(),
            "log" => self.render_logs(cx).into_any_element(),
            "settings" => settings::render_settings(self, cx).into_any_element(),
            _ => self.render_messages(window, cx).into_any_element(),
        };

        let mut body = h_flex().flex_1().min_h(px(0.));
        if !self.nav_collapsed {
            body = body.child(nav);
        }
        v_flex()
            .size_full()
            .bg(colors.neutral_background_2)
            .text_color(colors.neutral_foreground_1)
            .child(TitleBar::new().tall().child(title_children))
            .child(
                body.child(v_flex().flex_1().min_w(px(0.)).h_full().min_h(px(0.)).child(content)),
            )
            .child(self.render_compose_dialog(cx))
            .child(self.render_relay_dialog(cx))
            .child(self.render_clear_dialog(cx))
            .child(self.render_expression_dialog(cx))
            .child(self.render_getting_started_dialog(cx))
            .child(Toaster::new(&self.toaster))
    }
}

pub(crate) fn mono_font_family() -> &'static str {
    #[cfg(target_arch = "wasm32")]
    {
        "JetBrains Mono NL"
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        "Consolas"
    }
}

pub(crate) fn upstream_icon(data: &'static [u8], color: Hsla) -> impl IntoElement {
    gpui_fluent_ui::svg()
        .data(data)
        .w(px(16.))
        .h(px(16.))
        .flex_none()
        .text_color(color)
}

pub(crate) fn app_logo() -> std::sync::Arc<gpui_fluent_ui::RenderImage> {
    static LOGO: std::sync::OnceLock<std::sync::Arc<gpui_fluent_ui::RenderImage>> =
        std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        html_preview::decode_image_bytes(include_bytes!("../../../assets/logo.png"))
            .expect("smtp4dev logo PNG must decode")
            .render
    })
    .clone()
}

impl Render for DesktopApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending(window, cx);
        self.render_shell(window, cx)
    }
}

fn guess_content_type(file_name: &str) -> &'static str {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".pdf") { "application/pdf" }
    else if lower.ends_with(".png") { "image/png" }
    else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "image/jpeg" }
    else if lower.ends_with(".gif") { "image/gif" }
    else if lower.ends_with(".txt") { "text/plain" }
    else if lower.ends_with(".html") || lower.ends_with(".htm") { "text/html" }
    else if lower.ends_with(".json") { "application/json" }
    else if lower.ends_with(".zip") { "application/zip" }
    else { "application/octet-stream" }
}

fn make_compose_attachment(file_name: String, browser_content_type: Option<&str>, bytes: &[u8]) -> ComposeAttachment {
    let content_type = browser_content_type
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| guess_content_type(&file_name).to_string());
    ComposeAttachment {
        file_name,
        content_type,
        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
    }
}

/// Builds the same multipart/form-data request the browser UI sends when a
/// composed message has attachments.
fn build_compose_multipart(body_html: &str, attachments: &[ComposeAttachment]) -> Option<(String, Vec<u8>)> {
    if attachments.is_empty() { return None; }
    let boundary = format!("----smtp4dev{}", Uuid::new_v4().simple());
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"bodyHtml\"\r\n\r\n{body_html}\r\n").as_bytes());
    for att in attachments {
        let bytes = base64::engine::general_purpose::STANDARD.decode(&att.base64).unwrap_or_default();
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"attachments\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n", att.file_name.replace('"', ""), att.content_type).as_bytes());
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Some((format!("multipart/form-data; boundary={boundary}"), body))
}

#[cfg(test)]
mod compose_attachment_tests {
    use super::{build_compose_multipart, make_compose_attachment};
    use base64::Engine as _;

    #[test]
    fn selected_file_keeps_browser_mime_and_exact_binary_bytes() {
        let bytes = [0x00, 0xff, 0x10, 0x80, b'\r', b'\n'];
        let attachment = make_compose_attachment(
            "fixture.bin".into(),
            Some("application/x-smtp4dev-test"),
            &bytes,
        );

        assert_eq!(attachment.file_name, "fixture.bin");
        assert_eq!(attachment.content_type, "application/x-smtp4dev-test");
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(&attachment.base64).unwrap(), bytes);
    }

    #[test]
    fn missing_browser_mime_uses_extension_fallback() {
        let attachment = make_compose_attachment("report.PDF".into(), Some(""), b"pdf fixture");
        assert_eq!(attachment.content_type, "application/pdf");
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(&attachment.base64).unwrap(), b"pdf fixture");
    }

    #[test]
    fn multipart_request_preserves_selected_attachment_payload() {
        let bytes = [0x00, 0xff, 0x7f, 0x41];
        let attachment = make_compose_attachment("selected.bin".into(), Some("application/octet-stream"), &bytes);
        let (content_type, body) = build_compose_multipart("<p>fixture body</p>", &[attachment]).unwrap();
        let boundary = content_type.strip_prefix("multipart/form-data; boundary=").unwrap();
        let marker = format!(
            "Content-Disposition: form-data; name=\"attachments\"; filename=\"selected.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        );
        let start = body.windows(marker.len()).position(|window| window == marker.as_bytes()).unwrap() + marker.len();

        assert!(body.windows(b"<p>fixture body</p>".len()).any(|window| window == b"<p>fixture body</p>"));
        assert_eq!(&body[start..start + bytes.len()], &bytes);
        assert!(body.ends_with(format!("--{boundary}--\r\n").as_bytes()));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn hub_loop(url: String, tx: UnboundedSender<Msg>) {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message as WsMessage;

    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(_) => return,
    };
    rt.block_on(async move {
        const RS: char = '\u{1e}';
        loop {
            match tokio_tungstenite::connect_async(&url).await {
                Ok((mut ws, _)) => {
                    if ws.send(WsMessage::Text(format!("{{\"protocol\":\"json\",\"version\":1}}{RS}").into())).await.is_err() {
                        let _ = tx.send(Msg::HubConnected(false));
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                        continue;
                    }
                    let _ = tx.send(Msg::HubConnected(true));
                    let mut ping = tokio::time::interval(std::time::Duration::from_secs(15));
                    ping.tick().await;
                    loop {
                        tokio::select! {
                            incoming = ws.next() => {
                                match incoming {
                                    Some(Ok(WsMessage::Text(text))) => {
                                        for frame in text.split(RS) {
                                            if frame.trim().is_empty() { continue; }
                                            if let Ok(v) = serde_json::from_str::<Value>(frame) {
                                                if v.get("type").and_then(Value::as_i64) == Some(1) {
                                                    if let Some(target) = v.get("target").and_then(Value::as_str) {
                                                        let args = v.get("arguments").and_then(Value::as_array).cloned().unwrap_or_default();
                                                        let _ = tx.send(Msg::HubEvent { target: target.to_string(), args });
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Some(Ok(WsMessage::Ping(data))) => { let _ = ws.send(WsMessage::Pong(data)).await; }
                                    Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => break,
                                    _ => {}
                                }
                            }
                            _ = ping.tick() => {
                                if ws.send(WsMessage::Text(format!("{{\"type\":6}}{RS}").into())).await.is_err() { break; }
                            }
                        }
                    }
                    let _ = tx.send(Msg::HubConnected(false));
                }
                Err(_) => {
                    let _ = tx.send(Msg::HubConnected(false));
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn connect_web_hub(url: String, tx: UnboundedSender<Msg>) {
    use wasm_bindgen::{JsCast as _, closure::Closure};
    use web_sys::{Event, MessageEvent, WebSocket};
    use std::{cell::Cell, rc::Rc};

    let Ok(ws) = WebSocket::new(&url) else {
        let _ = tx.send(Msg::HubConnected(false));
        let reconnect_scheduled = Cell::new(false);
        schedule_web_hub_reconnect(url, tx, &reconnect_scheduled);
        return;
    };
    let reconnect_scheduled = Rc::new(Cell::new(false));
    let ping_interval = Rc::new(Cell::new(None));

    let open_tx = tx.clone();
    let onopen = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        const RS: char = '\u{1e}';
        let handshake = format!("{{\"protocol\":\"json\",\"version\":1}}{RS}");
        let sent = event
            .current_target()
            .and_then(|target| target.dyn_into::<WebSocket>().ok())
            .is_some_and(|ws| ws.send_with_str(&handshake).is_ok());
        if !sent {
            let _ = open_tx.send(Msg::HubConnected(false));
            if let Some(ws) = event.current_target().and_then(|target| target.dyn_into::<WebSocket>().ok()) {
                let _ = ws.close();
            }
        }
    });
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));

    let message_tx = tx.clone();
    let mut handshake_complete = false;
    let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        const RS: char = '\u{1e}';
        let Some(text) = event.data().as_string() else { return };
        for frame in text.split(RS).filter(|frame| !frame.trim().is_empty()) {
            match process_signalr_json_frame(frame, &mut handshake_complete) {
                SignalRFrameAction::HandshakeComplete => {
                    let _ = message_tx.send(Msg::HubConnected(true));
                }
                SignalRFrameAction::HandshakeFailed => {
                    let _ = message_tx.send(Msg::HubConnected(false));
                    if let Some(ws) = event.current_target().and_then(|target| target.dyn_into::<WebSocket>().ok()) {
                        let _ = ws.close();
                    }
                }
                SignalRFrameAction::Event(target, args) => {
                    let _ = message_tx.send(Msg::HubEvent { target, args });
                }
                SignalRFrameAction::Ignored => {}
            }
        }
    });
    ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

    let close_tx = tx.clone();
    let close_url = url.clone();
    let close_interval = ping_interval.clone();
    let close_reconnect = reconnect_scheduled.clone();
    let onclose = Closure::<dyn FnMut(Event)>::new(move |_| {
        web_hub_disconnected(&close_url, &close_tx, &close_interval, &close_reconnect);
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));

    let error_tx = tx;
    let error_url = url;
    let error_interval = ping_interval.clone();
    let error_reconnect = reconnect_scheduled.clone();
    let onerror = Closure::<dyn FnMut(Event)>::new(move |_| {
        web_hub_disconnected(&error_url, &error_tx, &error_interval, &error_reconnect);
    });
    ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));

    // SignalR JSON protocol keepalive ping. Browser WebSocket handles control
    // frame PINGs itself; the hub additionally expects this text record.
    if let Some(window) = web_sys::window() {
        let ping_ws = ws;
        let ping = Closure::<dyn FnMut()>::new(move || {
            if ping_ws.ready_state() == WebSocket::OPEN {
                let _ = ping_ws.send_with_str("{\"type\":6}\u{1e}");
            }
        });
        if let Ok(interval) = window.set_interval_with_callback_and_timeout_and_arguments_0(
            ping.as_ref().unchecked_ref(),
            15_000,
        ) {
            ping_interval.set(Some(interval));
            let _ = ping.into_js_value();
        }
    }

    // Let the browser own the callbacks while the socket is alive; when it is
    // closed and collected, these closures can be reclaimed as well.
    let _ = onopen.into_js_value();
    let _ = onmessage.into_js_value();
    let _ = onclose.into_js_value();
    let _ = onerror.into_js_value();
}

#[cfg(target_arch = "wasm32")]
fn web_hub_disconnected(
    url: &str,
    tx: &UnboundedSender<Msg>,
    ping_interval: &std::cell::Cell<Option<i32>>,
    reconnect_scheduled: &std::cell::Cell<bool>,
) {
    let _ = tx.send(Msg::HubConnected(false));
    if let Some(interval) = ping_interval.take() {
        if let Some(window) = web_sys::window() {
            window.clear_interval_with_handle(interval);
        }
    }
    schedule_web_hub_reconnect(url.to_string(), tx.clone(), reconnect_scheduled);
}

#[cfg(target_arch = "wasm32")]
fn schedule_web_hub_reconnect(
    url: String,
    tx: UnboundedSender<Msg>,
    reconnect_scheduled: &std::cell::Cell<bool>,
) {
    if reconnect_scheduled.replace(true) {
        return;
    }
    let retry = wasm_bindgen::closure::Closure::once_into_js(move || {
        connect_web_hub(url, tx);
    });
    if let Some(window) = web_sys::window() {
        use wasm_bindgen::JsCast as _;
        if window
            .set_timeout_with_callback_and_timeout_and_arguments_0(retry.unchecked_ref(), 1_000)
            .is_err()
        {
            reconnect_scheduled.set(false);
        }
    } else {
        reconnect_scheduled.set(false);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SignalRFrameAction {
    HandshakeComplete,
    HandshakeFailed,
    Event(String, Vec<Value>),
    Ignored,
}

fn process_signalr_json_frame(frame: &str, handshake_complete: &mut bool) -> SignalRFrameAction {
    let Ok(value) = serde_json::from_str::<Value>(frame) else {
        return SignalRFrameAction::Ignored;
    };
    if !*handshake_complete {
        if value.get("error").and_then(Value::as_str).is_some() {
            return SignalRFrameAction::HandshakeFailed;
        }
        *handshake_complete = true;
        return SignalRFrameAction::HandshakeComplete;
    }
    if value.get("type").and_then(Value::as_i64) == Some(1) {
        if let Some(target) = value.get("target").and_then(Value::as_str) {
            let args = value.get("arguments").and_then(Value::as_array).cloned().unwrap_or_default();
            return SignalRFrameAction::Event(target.to_string(), args);
        }
    }
    SignalRFrameAction::Ignored
}

#[cfg(test)]
mod signalr_frame_tests {
    use super::{process_signalr_json_frame, SignalRFrameAction};

    #[test]
    fn hub_is_not_live_until_server_acknowledges_handshake() {
        let mut complete = false;
        assert_eq!(process_signalr_json_frame("{}", &mut complete), SignalRFrameAction::HandshakeComplete);
        assert!(complete);
    }

    #[test]
    fn handshake_error_marks_connection_failed() {
        let mut complete = false;
        assert_eq!(
            process_signalr_json_frame(r#"{"error":"unsupported protocol"}"#, &mut complete),
            SignalRFrameAction::HandshakeFailed
        );
        assert!(!complete);
    }

    #[test]
    fn invocation_frames_forward_signalr_event_target() {
        let mut complete = false;
        let _ = process_signalr_json_frame("{}", &mut complete);
        assert_eq!(
            process_signalr_json_frame(r#"{"type":1,"target":"messageschanged","arguments":["Default"]}"#, &mut complete),
            SignalRFrameAction::Event("messageschanged".into(), vec![serde_json::json!("Default")])
        );
    }
}


// ---------------------------------------------------------------------------
// List/detail split preferences (reference localStorage keys)
// ---------------------------------------------------------------------------

pub(crate) const NOTIFICATION_TAG: &str = "smtp4dev-newmessages";
#[cfg(target_arch = "wasm32")]
thread_local! {
    static CURRENT_NOTIFICATION: std::cell::RefCell<Option<web_sys::Notification>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(target_arch = "wasm32")]
fn request_browser_notification_permission() {
    if web_sys::Notification::permission() == web_sys::NotificationPermission::Default {
        let _ = web_sys::Notification::request_permission();
    }
}

pub(crate) const MESSAGE_LIST_PANESIZE_KEY: &str = "messagelist-panelsize";
pub(crate) const SESSION_LIST_PANESIZE_KEY: &str = "sessionlist-panelsize";
const LIST_DETAIL_ORIENTATION_KEY: &str = "listdetail-orientation";

#[cfg(not(target_arch = "wasm32"))]
fn local_pref_path(key: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("smtp4dev").join(format!("desktop-{key}")))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_local_pref(key: &str) -> Option<String> {
    local_pref_path(key)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_local_pref(key: &str, value: &str) {
    if let Some(path) = local_pref_path(key) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, value);
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_local_pref(key: &str) -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_local_pref(key: &str, value: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(key, value);
    }
}

pub(crate) fn load_panel_percent(key: &str) -> f32 {
    load_local_pref(key)
        .and_then(|raw| raw.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(10., 90.))
        .unwrap_or(40.)
}

pub(crate) fn save_panel_percent(key: &str, percent: f32) {
    let clamped = percent.clamp(10., 90.);
    save_local_pref(key, &format!("{clamped:.2}"));
}

pub(crate) fn load_split_vertical() -> bool {
    load_local_pref(LIST_DETAIL_ORIENTATION_KEY)
        .map(|v| v == "vertical")
        .unwrap_or(false)
}

pub(crate) fn save_split_vertical(vertical: bool) {
    save_local_pref(LIST_DETAIL_ORIENTATION_KEY, if vertical { "vertical" } else { "horizontal" });
}

// ---------------------------------------------------------------------------
// Preview color-scheme preference persistence (reference localStorage key)
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn preview_scheme_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("smtp4dev").join("desktop-preview-color-scheme"))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_preview_color_scheme() -> String {
    let raw = preview_scheme_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    match raw.as_str() {
        // Same migration rules as the reference component's created() hook.
        "auto" => {
            save_preview_color_scheme("auto-force");
            "auto-force".into()
        }
        "auto-no-force" => {
            save_preview_color_scheme("auto");
            "auto".into()
        }
        "auto-force" => "auto-force".into(),
        "light" => "light".into(),
        "dark" => "dark".into(),
        _ => "auto".into(),
    }
}

#[cfg(target_arch = "wasm32")]
fn load_preview_color_scheme() -> String {
    let raw = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item("smtp4dev-preview-color-scheme").ok().flatten())
        .unwrap_or_default();
    normalize_preview_color_scheme(&raw)
}

fn normalize_preview_color_scheme(raw: &str) -> String {
    match raw.trim() {
        "auto" => {
            save_preview_color_scheme("auto-force");
            "auto-force".into()
        }
        "auto-no-force" => {
            save_preview_color_scheme("auto");
            "auto".into()
        }
        "auto-force" => "auto-force".into(),
        "light" => "light".into(),
        "dark" => "dark".into(),
        _ => "auto".into(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save_preview_color_scheme(value: &str) {
    if let Some(path) = preview_scheme_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, value);
    }
}

#[cfg(target_arch = "wasm32")]
fn save_preview_color_scheme(value: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item("smtp4dev-preview-color-scheme", value);
    }
}

// ---------------------------------------------------------------------------
// Client/user settings persistence (reference ClientSettingsManager key)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
struct StoredClientSettings {
    #[serde(default, rename = "pageSize")]
    page_size: Option<i32>,
    #[serde(default, rename = "autoViewNewMessages")]
    auto_view_new_messages: Option<bool>,
    #[serde(default, rename = "darkMode")]
    dark_mode: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
fn client_settings_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("smtp4dev").join("desktop-client-settings"))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_client_settings_json() -> Option<String> {
    client_settings_path().and_then(|p| std::fs::read_to_string(p).ok())
}

#[cfg(not(target_arch = "wasm32"))]
fn write_client_settings_json(raw: &str) {
    if let Some(path) = client_settings_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, raw);
    }
}

#[cfg(target_arch = "wasm32")]
fn read_client_settings_json() -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item("smtp4dev-client-settings").ok().flatten())
}

#[cfg(target_arch = "wasm32")]
fn write_client_settings_json(raw: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item("smtp4dev-client-settings", raw);
    }
}

fn load_stored_client_settings() -> Option<StoredClientSettings> {
    let raw = read_client_settings_json()?;
    let mut value: Value = serde_json::from_str(&raw).ok()?;
    if let Some(obj) = value.as_object_mut() {
        // Same migration as the reference ClientSettingsManager.
        if obj.remove("invertEmailColors").is_some() {
            if let Ok(cleaned) = serde_json::to_string(&value) {
                write_client_settings_json(&cleaned);
            }
        }
    }
    serde_json::from_value(value).ok()
}

pub(crate) fn save_client_preferences(page_size: i32, auto_view_new_messages: bool, dark_mode: &str) {
    let prefs = StoredClientSettings {
        page_size: Some(page_size),
        auto_view_new_messages: Some(auto_view_new_messages),
        dark_mode: Some(dark_mode.to_string()),
    };
    if let Ok(raw) = serde_json::to_string(&prefs) {
        write_client_settings_json(&raw);
    }
}
