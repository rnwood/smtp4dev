//! Message list/detail/dialogs, sessions and server log screens.
use super::*;
use crate::browser_preview;
use base64::Engine as _;
use gpui_fluent_ui::component::DataGrid;
use gpui_fluent_ui::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};

impl DesktopApp {
    pub(crate) fn refresh_sessions(&mut self, cx: &mut Context<Self>) {
        if self.sessions_loading { return; }
        self.sessions_loading = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let page = self.sessions_page.max(1);
        spawn(tx, async move {
            Msg::Sessions(api.get_json::<Paged<SessionSummary>>(&format!("/api/Sessions?page={}&pageSize=50", page)).await)
        });
        cx.notify();
    }

    pub(crate) fn open_session(&mut self, id: String) {
        self.selected_session = Some(id.clone());
        self.session_loading = true;
        self.session_detail = None;
        self.session_log.clear();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let id_task = id.clone();
        spawn(tx, async move {
            let detail = api.get_json::<SessionDetail>(&format!("/api/Sessions/{}", id_task)).await;
            let log = api.get_text(&format!("/api/Sessions/{}/log", id_task)).await;
            Msg::SessionDetail { id: id_task, detail, log }
        });
    }

    fn delete_session(&mut self, id: String, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let id_task = id.clone();
        spawn(tx, async move {
            let res = api.delete(&format!("/api/Sessions/{}", id_task)).await;
            Msg::ActionDone {
                ok: res.is_ok(),
                title: if res.is_ok() { "Session deleted".into() } else { "Delete failed".into() },
                body: res.err().unwrap_or_default(),
            }
        });
        if self.selected_session.as_deref() == Some(id.as_str()) {
            self.selected_session = None;
            self.session_detail = None;
            self.session_log.clear();
        }
        self.refresh_sessions(cx);
    }

    pub(crate) fn refresh_logs(&mut self, cx: &mut Context<Self>) {
        if self.logs_loading { return; }
        self.logs_loading = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let level = self.log_level.clone();
        let source = self.log_source.clone();
        let search = self.log_search_text.clone();
        spawn(tx, async move {
            let mut url = String::from("/api/ServerLog/entries");
            let mut sep = '?';
            if !level.is_empty() { url.push_str(&format!("{sep}level={}", encode(&level))); sep = '&'; }
            if !source.is_empty() { url.push_str(&format!("{sep}source={}", encode(&source))); sep = '&'; }
            if !search.trim().is_empty() { url.push_str(&format!("{sep}search={}", encode(search.trim()))); }
            let entries = api.get_json::<Vec<LogEntry>>(&url).await.map_err(|e| e.to_string());
            let levels = api.get_json::<Vec<String>>("/api/ServerLog/levels").await.unwrap_or_default();
            let sources = api.get_json::<Vec<String>>("/api/ServerLog/sources").await.unwrap_or_default();
            Msg::Logs { entries, levels, sources }
        });
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Messages split view
    // ---------------------------------------------------------------------
    pub(crate) fn render_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.fluent().colors;
        let sort_dir = if self.sort_desc { DataGridSortDirection::Descending } else { DataGridSortDirection::Ascending };
        let row_count = self.messages.results.len();
        let warning_icon_color = colors.status_warning_foreground_1;
        let messages_grid = DataGrid::new("messages-grid", &self.grid)
            .accessibility_label("Messages")
            .small()
            .with_row_height(px(68.))
            .columns([
                DataGridColumn::new("received", "Received").sortable(true).with_width(px(128.)),
                DataGridColumn::new("from", "From").sortable(true).with_width(px(128.)),
                DataGridColumn::new("to", "To").sortable(true).with_width(px(112.)),
                DataGridColumn::new("subject", "Subject").sortable(true),
                DataGridColumn::new("icons", "")
                    .accessibility_label("Attachments and warnings")
                    .with_width(px(56.)),
            ])
            .row_count(row_count)
            .cell(cx.processor(move |this, cell: DataGridCell, _, _| {
                let Some(m) = this.messages.results.get(cell.row()).cloned() else {
                    return cell.layout("").into_any_element();
                };
                match cell.column() {
                    0 => clamped_cell(cell, short_date(&m.received_date)),
                    1 => clamped_cell(cell, m.from.clone().unwrap_or_default()),
                    2 => clamped_cell(cell, m.to.join(", ")),
                    3 => {
                        let subject = m.subject.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "(no subject)".into());
                        if m.is_unread {
                            clamped_cell(cell, format!("● {subject}"))
                        } else {
                            clamped_cell(cell, subject)
                        }
                    }
                    _ => {
                        let attach_count = m.attachment_count;
                        let warning_count = if m.warning_count > 0 {
                            m.warning_count
                        } else {
                            m.analysis.get("warningCount").and_then(Value::as_i64).map(|v| v as i32)
                                .unwrap_or(if m.has_warnings { 1 } else { 0 })
                        };
                        let pending = m.analysis_status == "pending"
                            || m.analysis.get("status").and_then(Value::as_str) == Some("pending");
                        let mut icons = h_flex().gap_1().items_center();
                        if attach_count > 0 {
                            let attach_tip = gpui_fluent_ui::base::HoverCard::new(format!("attach-tip-{}", cell.row()))
                                .anchor(gpui_fluent_ui::Anchor::TopLeft)
                                .open_delay(std::time::Duration::from_millis(250))
                                .trigger(Icon::new(IconName::Attach).text_color(colors.neutral_foreground_2))
                                .content(move |_, _, _| {
                                    v_flex().id("attach-tooltip-content").p_2()
                                        .bg(colors.neutral_background_1)
                                        .border_1().border_color(colors.neutral_stroke_2)
                                        .rounded_md().shadow_md()
                                        .child(div().text_xs().child(format!(
                                            "{attach_count} attachment{}",
                                            if attach_count == 1 { "" } else { "s" }
                                        )))
                                });
                            icons = icons.child(attach_tip);
                        }
                        let warning_trigger: AnyElement = if pending {
                            Spinner::new(format!("warn-pending-{}", cell.row())).small().into_any_element()
                        } else {
                            let color = if warning_count > 0 {
                                if m.is_spam == Some(true) { BadgeColor::Danger } else { BadgeColor::Warning }
                            } else {
                                BadgeColor::Subtle
                            };
                            let mut cell_el = h_flex().gap_1().items_center();
                            if warning_count > 0 {
                                cell_el = cell_el.child(Icon::new(IconName::Warning12Filled).text_color(warning_icon_color));
                            }
                            cell_el = cell_el.child(
                                Badge::new(format!("warn-{}", cell.row()))
                                    .with_color(color)
                                    .label(warning_count.to_string())
                                    .small(),
                            );
                            cell_el.into_any_element()
                        };
                        let tip_message = m.clone();
                        let warning_tip = gpui_fluent_ui::base::HoverCard::new(format!("warn-tip-{}", cell.row()))
                            .anchor(gpui_fluent_ui::Anchor::TopLeft)
                            .open_delay(std::time::Duration::from_millis(250))
                            .trigger(warning_trigger)
                            .content(move |_, _, _| {
                                v_flex().id("warning-tooltip-content")
                                    .w(px(360.)).p_3().gap_1()
                                    .bg(colors.neutral_background_1)
                                    .border_1().border_color(colors.neutral_stroke_2)
                                    .rounded_md().shadow_md()
                                    .child(warning_tooltip_body(&tip_message, colors))
                            });
                        icons = icons.child(warning_tip);
                        icons.into_any_element()
                    }
                }
            }))
            .sort(Some(DataGridSort::new(self.sort_col, sort_dir)))
            .on_sort_change(cx.listener(|this, sort: &DataGridSort, _, cx| {
                this.sort_col = sort.column();
                this.sort_desc = matches!(sort.direction(), DataGridSortDirection::Descending);
                this.page = 1;
                this.refresh_messages(cx);
            }))
            .on_row_activate(cx.listener(|this, event: &DataGridRowActivation, _, cx| {
                let row = event.row();
                if let Some(m) = this.messages.results.get(row) {
                    let id = m.id.clone();
                    this.open_message(id);
                    cx.notify();
                }
            }));

        let loading = self.messages_loading;
        let has_prev = self.page > 1;
        let page_count = self.messages.page_count.max(1);
        let has_next = self.page < page_count;
        let page_label = format!(
            "{}–{} of {}  •  Page {} / {}",
            if self.messages.row_count == 0 { 0 } else { self.messages.first_row_on_page },
            self.messages.last_row_on_page,
            self.messages.row_count,
            self.messages.current_page.max(self.page),
            page_count
        );

        let relay_available = self.relay_available();
        let has_selected = self.selected_message.is_some();
        let has_mailbox = !self.selected_mailbox.is_empty();
        let split_vertical = self.split_vertical;
        let compact = split_pane_width(split_vertical, self.nav_collapsed, window, self.message_list_pane_size) < 620.0;
        let layout_label = if split_vertical { "Left/right" } else { "Top/bottom" };
        let layout_a11y = if split_vertical { "Switch to left/right layout" } else { "Switch to top/bottom layout" };
        let layout_icon: &'static [u8] = if split_vertical {
            include_bytes!("../../../assets/icons/layout-columns.svg").as_slice()
        } else {
            include_bytes!("../../../assets/icons/layout-rows.svg").as_slice()
        };
        let left = v_flex()
            .size_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .bg(colors.neutral_background_1)
            .child(
                v_flex().p_3().gap_2()
                    .child(
                        h_flex().gap_1().items_center().flex_wrap()
                            .child(Button::new("messages-compose").small().primary()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/edit.svg"), gpui_fluent_ui::Hsla::white()))
                                .label("Compose").disabled(!relay_available).on_click(
                                cx.listener(|this, _: &ClickEvent, window, cx| this.open_compose(window, cx)),
                            ))
                            .child(Button::new("messages-import").small()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/upload.svg"), colors.neutral_foreground_1))
                                .label("Import").disabled(!has_mailbox).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.choose_eml_files(cx)),
                            ))
                            .child(Button::new("messages-delete").small()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/delete.svg"), colors.neutral_foreground_1))
                                .label("Delete").disabled(!has_selected).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    if let Some(id) = this.selected_message.clone() {
                                        this.delete_selected_message(id, cx);
                                    }
                                }),
                            ))
                            .child(Button::new("messages-relay").small()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/d-arrow-right.svg"), colors.neutral_foreground_1))
                                .label("Relay...").disabled(!has_selected || !relay_available).on_click(
                                cx.listener(|this, _: &ClickEvent, window, cx| this.open_relay_for_selected(window, cx)),
                            ))
                            .child(Button::new("messages-refresh").small().subtle()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/refresh.svg"), colors.neutral_foreground_1))
                                .label("Refresh").disabled(loading || !has_mailbox).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_messages(cx)),
                            ))
                            .child(Button::new("messages-mark-all-read").small().subtle()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/finished.svg"), colors.neutral_foreground_1))
                                .label("Mark all as read").disabled(loading || !has_mailbox).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.mark_all_read(cx)),
                            ))
                            .child(Button::new("messages-clear").small().subtle()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/close.svg"), colors.neutral_foreground_1))
                                .label("Clear").disabled(!has_mailbox).on_click(
                                cx.listener(|this, _: &ClickEvent, window, cx| this.open_clear_dialog(window, cx)),
                            ))
                            .child(Button::new("messages-layout-toggle").small().subtle()
                                .icon_element(upstream_icon(layout_icon, colors.neutral_foreground_1))
                                .label(layout_label)
                                .accessibility_label(layout_a11y)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.split_vertical = !this.split_vertical;
                                    save_split_vertical(this.split_vertical);
                                    cx.notify();
                                }))),
                    )
                    .child(
                        h_flex().gap_2().items_center()
                            .child(SearchBox::new(&self.search).accessibility_label("Search messages").small().flex_1().on_change(
                                cx.listener(|this, text: &SharedString, _, cx| {
                                    if this.search_text == text.as_ref() { return; }
                                    this.search_text = text.to_string();
                                    this.page = 1;
                                    this.refresh_messages(cx);
                                }),
                            )),
                    ),
            )
            .child(
                div().flex_1().min_h(px(0.)).px_2()
                    .when_some(self.messages_error.clone(), |el, err| {
                        el.child(MessageBar::new("messages-error", err).with_intent(MessageBarIntent::Error).title("Could not load messages"))
                    })
                    .child(if loading && row_count == 0 {
                        v_flex().size_full().items_center().justify_center().child(Spinner::new("messages-loading").label("Loading messages")).into_any_element()
                    } else if row_count == 0 {
                        v_flex().size_full().items_center().justify_center().gap_2()
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child("No messages"))
                            .child(div().text_sm().text_color(colors.neutral_foreground_3).child(if self.search_text.is_empty() { "Messages captured by the SMTP server will appear here." } else { "No messages match your search." }))
                            .into_any_element()
                    } else if compact {
                        let rows: Vec<AnyElement> = self.messages.results.iter().cloned().map(|m| {
                            let subject = m.subject.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "(no subject)".into());
                            let from = m.from.clone().unwrap_or_default();
                            let to = m.to.join(", ");
                            let unread = m.is_unread;
                            let selected = self.selected_message.as_deref() == Some(m.id.as_str());
                            let attach_count = m.attachment_count;
                            let warning_count = if m.warning_count > 0 {
                                m.warning_count
                            } else {
                                m.analysis.get("warningCount").and_then(Value::as_i64).map(|v| v as i32)
                                    .unwrap_or(if m.has_warnings { 1 } else { 0 })
                            };
                            let pending = m.analysis_status == "pending"
                                || m.analysis.get("status").and_then(Value::as_str) == Some("pending");
                            let mut icons = h_flex().gap_1().items_center();
                            if attach_count > 0 {
                                icons = icons.child(Icon::new(IconName::Attach).text_color(colors.neutral_foreground_2));
                            }
                            if pending {
                                icons = icons.child(Spinner::new(format!("warn-pending-compact-{}", m.id)).small());
                            } else if warning_count > 0 {
                                let color = if m.is_spam == Some(true) { BadgeColor::Danger } else { BadgeColor::Warning };
                                let trigger = h_flex().gap_1().items_center()
                                    .child(Icon::new(IconName::Warning12Filled).text_color(warning_icon_color))
                                    .child(Badge::new(format!("warn-compact-{}", m.id)).with_color(color).label(warning_count.to_string()).small());
                                let tip_message = m.clone();
                                icons = icons.child(
                                    gpui_fluent_ui::base::HoverCard::new(format!("warn-tip-compact-{}", m.id))
                                        .anchor(gpui_fluent_ui::Anchor::TopLeft)
                                        .open_delay(std::time::Duration::from_millis(250))
                                        .trigger(trigger)
                                        .content(move |_, _, _| {
                                            v_flex().id("warning-tooltip-content")
                                                .w(px(360.)).p_3().gap_1()
                                                .bg(colors.neutral_background_1)
                                                .border_1().border_color(colors.neutral_stroke_2)
                                                .rounded_md().shadow_md()
                                                .child(warning_tooltip_body(&tip_message, colors))
                                        }),
                                );
                            }
                            let msg_id = m.id.clone();
                            v_flex()
                                .id(SharedString::from(format!("message-compact-{}", m.id)))
                                .w_full().px_3().py_2().gap_1()
                                .border_b_1().border_color(colors.neutral_stroke_2)
                                .when(selected, |el| el.bg(colors.neutral_background_2))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.open_message(msg_id.clone());
                                    cx.notify();
                                }))
                                .child(
                                    h_flex().w_full().items_center().gap_2()
                                        .child(div().flex_1().min_w(px(0.)).text_ellipsis()
                                            .when(unread, |el| el.font_weight(FontWeight::SEMIBOLD))
                                            .child(from))
                                        .child(div().flex_none().text_xs().text_color(colors.neutral_foreground_3).child(short_date(&m.received_date))),
                                )
                                .child(
                                    h_flex().w_full().items_center().gap_2()
                                        .child(div().flex_1().min_w(px(0.)).text_ellipsis()
                                            .when(unread, |el| el.font_weight(FontWeight::SEMIBOLD))
                                            .child(subject))
                                        .child(icons),
                                )
                                .child(div().w_full().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_3).text_ellipsis().child(to))
                                .into_any_element()
                        }).collect();
                        v_flex().id("messages-compact-list").size_full().min_h(px(0.)).overflow_y_scroll().children(rows).into_any_element()
                    } else {
                        messages_grid.into_any_element()
                    }),
            )
            .child(
                h_flex().justify_between().items_center().px_3().py_2().border_t_1().border_color(colors.neutral_stroke_2)
                    .child(div().text_xs().text_color(colors.neutral_foreground_3).child(page_label))
                    .child(
                        h_flex().gap_1()
                            .child(Button::new("page-prev").small().label("Previous").disabled(!has_prev || loading).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                if this.page > 1 { this.page -= 1; this.refresh_messages(cx); }
                            })))
                            .child(Button::new("page-next").small().label("Next").disabled(!has_next || loading).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.page += 1;
                                this.refresh_messages(cx);
                            }))),
                    ),
            );

        let detail = self.render_detail(window, cx);
        let detail_pane = v_flex().size_full().min_w(px(0.)).min_h(px(0.)).bg(colors.neutral_background_1).child(detail);
        let pane_fraction = (self.message_list_pane_size / 100.0).clamp(0.10, 0.90);
        let handle = split_drag_handle(split_vertical, colors.neutral_stroke_2);
        let split = if split_vertical {
            v_flex().size_full().min_h(px(0.))
                .child(div().w_full().h(relative(pane_fraction)).min_h(px(0.)).child(left))
                .child(handle)
                .child(v_flex().flex_1().w_full().min_h(px(0.)).child(detail_pane))
        } else {
            h_flex().size_full().min_h(px(0.)).items_stretch()
                .child(div().w(relative(pane_fraction)).min_w(px(0.)).h_full().child(left))
                .child(handle)
                .child(v_flex().flex_1().min_w(px(0.)).h_full().min_h(px(0.)).child(detail_pane))
        };
        split.id("messages-splitter")
            .on_drag_move::<PanelResizeDrag>(cx.listener(move |this, event: &gpui_fluent_ui::DragMoveEvent<PanelResizeDrag>, _, cx| {
                let vertical = this.split_vertical;
                let (origin, size, position) = if vertical {
                    (
                        f32::from(event.bounds.origin.y),
                        f32::from(event.bounds.size.height),
                        f32::from(event.event.position.y),
                    )
                } else {
                    (
                        f32::from(event.bounds.origin.x),
                        f32::from(event.bounds.size.width),
                        f32::from(event.event.position.x),
                    )
                };
                let percent = ((position - origin) / size.max(1.0) * 100.0).clamp(10., 90.);
                if (this.message_list_pane_size - percent).abs() > 0.05 {
                    this.message_list_pane_size = percent;
                    save_panel_percent(MESSAGE_LIST_PANESIZE_KEY, percent);
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.fluent().colors;
        if self.selected_message.is_none() {
            browser_preview::hide();
            return v_flex().size_full().items_center().justify_center().gap_3().p_8()
                .child(Icon::new(IconName::Document))
                .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("Select a message to view it"))
                .child(div().text_sm().text_color(colors.neutral_foreground_3).child("Captured messages include rendered HTML, plain text, headers, source and analysis results."))
                .into_any_element();
        }
        if self.detail_loading {
            browser_preview::hide();
            return v_flex().size_full().items_center().justify_center().child(Spinner::new("detail-loading").label("Loading message")).into_any_element();
        }
        if let Some(err) = &self.message_error {
            browser_preview::hide();
            return v_flex().size_full().p_4().child(MessageBar::new("detail-error", err.clone()).with_intent(MessageBarIntent::Error).title("Could not load message")).into_any_element();
        }
        let Some(d) = self.detail.clone() else {
            browser_preview::hide();
            return v_flex().size_full().items_center().justify_center().child(Spinner::new("detail-empty").label("Loading message")).into_any_element();
        };

        let subject = d.subject.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "(no subject)".into());
        let warning_count = d.warning_count;
        let is_spam = d.is_spam == Some(true);
        let detail_tab_val = self.detail_tab.clone();
        let tab_list = render_ui_tabs(
            vec![
                UiTab::new("view", "View").icon(upstream_tab_icon("view.svg", colors.neutral_foreground_1)),
                UiTab::new("headers", "Headers").icon(upstream_tab_icon("memo.svg", colors.neutral_foreground_1)),
                UiTab::new("parts", "Parts").icon(upstream_tab_icon("document-copy.svg", colors.neutral_foreground_1)),
                UiTab::new("analysis", "Analysis")
                    .icon(upstream_tab_icon("first-aid-kit.svg", colors.neutral_foreground_1))
                    .badge(warning_count as i64),
                UiTab::new("source", "Source").icon(upstream_tab_icon("document.svg", colors.neutral_foreground_1)),
            ],
            detail_tab_val.as_ref(),
            colors,
            cx,
            |this, value, cx| {
                this.detail_tab = value.to_string().into();
                if value == "analysis" {
                    if let Some(id) = this.selected_message.clone() { this.fetch_analysis(id); }
                }
                cx.notify();
            },
        );

        let body: AnyElement = match self.detail_tab.as_ref() {
            "headers" => {
                browser_preview::hide();
                let rows: Vec<AnyElement> = d.headers.iter().map(|h| {
                    h_flex().items_start().gap_3().px_4().py_1().border_b_1().border_color(colors.neutral_stroke_2)
                        .child(div().w(px(170.)).flex_none().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(colors.neutral_foreground_2).child(h.name.clone()))
                        .child(div().flex_1().min_w(px(0.)).text_xs().child(h.value.clone()))
                        .into_any_element()
                }).collect();
                v_flex().gap_0().children(rows).into_any_element()
            }
            "source" => {
                browser_preview::hide();
                let src = if self.raw_source.is_empty() { "(no source available)".to_string() } else { self.raw_source.clone() };
                div().p_4().child(div().text_xs().font_family(mono_font_family()).line_height(px(18.)).child(src)).into_any_element()
            }
            "parts" => {
                browser_preview::hide();
                let parts = flatten_parts(&d.parts);
                let selected_id = self.selected_part.clone();
                let rows: Vec<AnyElement> = parts.iter().map(|(depth, p)| {
                    let mime = p.headers.iter().find(|h| h.name.eq_ignore_ascii_case("Content-Type")).map(|h| h.value.clone()).unwrap_or_default();
                    let indent = 12 + depth * 20;
                    let pid = p.id.clone();
                    let part_headers = p.headers.clone();
                    let selected = selected_id.as_deref() == Some(pid.as_str());
                    h_flex().id(SharedString::from(format!("part-row-{pid}")))
                        .items_center().gap_2().pl(px(indent as f32)).pr_4().py_2()
                        .border_b_1().border_color(colors.neutral_stroke_2)
                        .when(selected, |el| el.bg(colors.neutral_background_2))
                        .child(div().w(px(70.)).flex_none().text_xs().font_family(mono_font_family()).text_color(colors.neutral_foreground_3).child(p.id.clone()))
                        .child(v_flex().flex_1().min_w(px(0.)).gap_0()
                            .child(div().text_sm().child(if p.name.is_empty() { "(unnamed part)".to_string() } else { p.name.clone() }))
                            .child(div().text_xs().text_color(colors.neutral_foreground_3).child(format!("{}  •  {}", mime, human_size(p.size as i32)))))
                        .when(p.is_attachment, |el| el.child(Badge::new(format!("attach-{}", p.id)).label("Attachment").with_color(BadgeColor::Informative).small()))
                        .when(!p.attachments.is_empty(), |el| el.child(Badge::new(format!("attach-list-{}", p.id)).label(format!("{} file(s)", p.attachments.len())).small()))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select_part(pid.clone(), part_headers.clone(), cx)))
                        .into_any_element()
                }).collect();
                let list: AnyElement = if rows.is_empty() {
                    div().p_4().text_sm().text_color(colors.neutral_foreground_3).child("No parts").into_any_element()
                } else {
                    v_flex().children(rows).into_any_element()
                };
                let panel: AnyElement = if let Some(pid) = selected_id.clone() {
                    let part_headers = parts.iter().find(|(_, p)| p.id == pid).map(|(_, p)| p.headers.clone()).unwrap_or_default();
                    let part_tabs = TabList::new("part-tabs")
                        .small()
                        .selected_value(self.part_tab.clone())
                        .on_select(cx.listener(|this, value: &SharedString, _, cx| {
                            this.part_tab = value.clone();
                            cx.notify();
                        }))
                        .tab(Tab::new("preview").icon(upstream_tab_icon("view.svg", colors.neutral_foreground_1)).label("Preview"))
                        .tab(Tab::new("headers").icon(upstream_tab_icon("memo.svg", colors.neutral_foreground_1)).label("Headers"))
                        .tab(Tab::new("source").icon(upstream_tab_icon("document.svg", colors.neutral_foreground_1)).label("Source"))
                        .tab(Tab::new("raw").icon(upstream_tab_icon("document.svg", colors.neutral_foreground_1)).label("Source (Encoded)"));
                    let content: AnyElement = match self.part_tab.as_ref() {
                        "headers" => {
                            let hrows: Vec<AnyElement> = part_headers.iter().map(|h| {
                                h_flex().items_start().gap_3().px_4().py_1().border_b_1().border_color(colors.neutral_stroke_2)
                                    .child(div().w(px(170.)).flex_none().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(colors.neutral_foreground_2).child(h.name.clone()))
                                    .child(div().flex_1().min_w(px(0.)).text_xs().child(h.value.clone()))
                                    .into_any_element()
                            }).collect();
                            v_flex().gap_0().children(hrows).into_any_element()
                        }
                        "source" => div().p_4().child(div().text_xs().font_family(mono_font_family()).line_height(px(18.)).child(self.part_source.clone())).into_any_element(),
                        "raw" => div().p_4().child(div().text_xs().font_family(mono_font_family()).line_height(px(18.)).child(self.part_raw.clone())).into_any_element(),
                        _ => {
                            if self.part_loading {
                                v_flex().p_8().items_center().justify_center().child(Spinner::new("part-loading").label("Loading part…")).into_any_element()
                            } else if let Some(err) = self.part_error.clone() {
                                v_flex().p_4().child(MessageBar::new("part-error", err).with_intent(MessageBarIntent::Error)).into_any_element()
                            } else {
                                match self.part_preview.clone() {
                                    Some(PartPreview::Image(img)) => render_part_image(&img),
                                    Some(PartPreview::NotPreviewable) => empty_preview("Not previewable.", colors.neutral_foreground_3),
                                    None => empty_preview("Loading part…", colors.neutral_foreground_3),
                                }
                            }
                        }
                    };
                    v_flex().gap_0().mt_3().border_t_1().border_color(colors.neutral_stroke_2)
                        .child(div().px_4().py_2().child(part_tabs))
                        .child(content)
                        .into_any_element()
                } else {
                    v_flex().p_8().items_center().justify_center().child(div().text_sm().text_color(colors.neutral_foreground_3).child("No part selected.")).into_any_element()
                };
                v_flex().gap_0().child(list).child(panel).into_any_element()
            }
            "analysis" => {
                browser_preview::hide();
                render_analysis(self, cx)
            }
            _ => {
                let preview = self.preview_tab.clone();
                let inner_tabs = TabList::new("preview-tabs")
                    .small()
                    .selected_value(preview.clone())
                    .on_select(cx.listener(|this, value: &SharedString, _, cx| {
                        this.preview_tab = value.clone();
                        cx.notify();
                    }))
                    .tab(Tab::new("html").label("HTML preview"))
                    .tab(Tab::new("plain").label("Plain text"));
                let content: AnyElement = if preview.as_ref() == "plain" {
                    browser_preview::hide();
                    if self.plain_body.is_empty() {
                        empty_preview("This message does not have a plain text body.", colors.neutral_foreground_3)
                    } else {
                        v_flex().p_5().child(div().max_w(px(840.)).text_sm().line_height(px(22.)).child(self.plain_body.clone())).into_any_element()
                    }
                } else if self.html_body.is_empty() {
                    browser_preview::hide();
                    empty_preview("This message does not have an HTML body.", colors.neutral_foreground_3)
                } else if let Some(doc) = self.html_doc.clone() {
                    // Compute the detail pane size from the same split contract as
                    // the message split view (saved percentage, current orientation).
                    let total_w = f32::from(window.viewport_size().width);
                    let total_h = f32::from(window.viewport_size().height);
                    let nav_w = if self.nav_collapsed { 0.0 } else { 220.0 };
                    let shell_w = (total_w - nav_w).max(1.0);
                    let shell_h = (total_h - 48.0 - 9.0).max(1.0);
                    let (preview_w, preview_min_h) = if self.split_vertical {
                        let top_h = shell_h * self.message_list_pane_size / 100.0;
                        let detail_h = (shell_h - top_h).max(120.0);
                        ((shell_w - 32.0).max(240.0), (detail_h - 270.0).max(180.0))
                    } else {
                        let left_w = shell_w * self.message_list_pane_size / 100.0;
                        let detail_w = (shell_w - left_w).max(240.0);
                        ((detail_w - 32.0).max(240.0), (shell_h - 270.0).max(220.0))
                    };
                    let supports_dark = doc.supports_dark_mode;
                    let dark_forced = self.preview_dark_forced(supports_dark);

                    let viewport = html_preview::viewport::viewport_by_id(self.preview_viewport.as_ref())
                        .unwrap_or_else(|| html_preview::viewport::VIEWPORT_SIZES[0]);
                    let zoom = html_preview::viewport::zoom_scale(self.preview_zoom.as_ref());

                    let viewport_options: Vec<ListboxOption> = html_preview::viewport::VIEWPORT_SIZES
                        .iter()
                        .map(|v| ListboxOption::new(v.id, v.label))
                        .collect();
                    let viewport_select = Select::new("preview-viewport-select", &self.preview_viewport_select)
                        .small()
                        .w(px(210.))
                        .accessibility_label("Viewport size")
                        .options(viewport_options)
                        .selected_value(self.preview_viewport.clone())
                        .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                            this.preview_viewport = value.clone();
                            if html_preview::viewport::viewport_by_id(value.as_ref()).map(|v| v.fill).unwrap_or(true) {
                                this.preview_rotate = false;
                            }
                            cx.notify();
                        }));
                    let scheme_options = vec![
                        ListboxOption::new("auto", "Auto"),
                        ListboxOption::new("auto-force", "Auto (force)"),
                        ListboxOption::new("light", "Light (force)"),
                        ListboxOption::new("dark", if supports_dark { "Dark" } else { "Dark (force)" }),
                    ];
                    let scheme_select = Select::new("preview-scheme-select", &self.preview_scheme_select)
                        .small()
                        .w(px(150.))
                        .accessibility_label("Email color scheme")
                        .options(scheme_options)
                        .selected_value(self.preview_color_scheme.clone())
                        .on_change(cx.listener(|this, value: &SharedString, _, cx| this.set_preview_color_scheme(value.as_ref(), cx)));
                    let zoom_options: Vec<ListboxOption> = html_preview::viewport::ZOOM_LEVELS
                        .iter()
                        .map(|(name, _)| ListboxOption::new(*name, *name))
                        .collect();
                    let zoom_select = Select::new("preview-zoom-select", &self.preview_zoom_select)
                        .small()
                        .w(px(96.))
                        .accessibility_label("Zoom level")
                        .options(zoom_options)
                        .selected_value(self.preview_zoom.clone())
                        .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                            this.preview_zoom = value.clone();
                            cx.notify();
                        }));
                    let viewport_control = h_flex().items_center().gap_1()
                        .child(upstream_icon(include_bytes!("../../../assets/icons/monitor.svg"), colors.neutral_foreground_2))
                        .child(viewport_select);
                    let scheme_control = h_flex().items_center().gap_1()
                        .child(Icon::new(IconName::DarkTheme).text_color(colors.neutral_foreground_2))
                        .child(scheme_select);
                    let zoom_control = h_flex().items_center().gap_1()
                        .child(upstream_icon(include_bytes!("../../../assets/icons/zoom-out.svg"), colors.neutral_foreground_2))
                        .child(zoom_select);
                    let mut toolbar = h_flex().gap_2().items_center().flex_wrap().w_full()
                        .child(viewport_control)
                        .child(scheme_control)
                        .child(zoom_control);
                    if dark_forced {
                        toolbar = toolbar.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Dark mode forced"));
                    }
                    if !viewport.fill {
                        toolbar = toolbar.child(
                            Switch::new("preview-rotate")
                                .checked(self.preview_rotate)
                                .label("Rotate")
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.preview_rotate = *checked;
                                    cx.notify();
                                })),
                        );
                    }

                    let mut col = v_flex().p_4().gap_2().flex_1().min_w(px(0.)).min_h(px(preview_min_h));
                    col = col.child(toolbar);
                    if self.html_was_sanitized {
                        let bar = MessageBar::new("html-sanitized-warning", "")
                            .with_intent(MessageBarIntent::Warning)
                            .title("Message HTML was sanitized for display.")
                            .action(
                                Button::new("html-disable-sanitization")
                                    .small()
                                    .primary()
                                    .label("Disable (DANGER!)")
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.disable_html_sanitization(cx))),
                            );
                        col = col.child(bar);
                    }
                    if !self.html_sanitize_enabled {
                        col = col.child(
                            h_flex().gap_2().items_center()
                                .child(Badge::new("html-unsanitized-badge").label("Sanitisation disabled").with_color(BadgeColor::Warning).small()),
                        );
                    }
                    let preview_area: AnyElement = if self.any_dialog_open() {
                        browser_preview::hide();
                        empty_preview("Rendering HTML preview...", colors.neutral_foreground_3)
                    } else if !browser_preview::available(window) {
                        browser_preview::hide();
                        empty_preview("HTML preview is unavailable in this environment.", colors.neutral_foreground_3)
                    } else if let Some(html) = self.browser_preview_html() {
                        let spec = std::sync::Arc::new(browser_preview::PreviewSpec::new(html, zoom, dark_forced));
                        if viewport.fill {
                            browser_preview_stage(spec, preview_w * zoom, preview_min_h * zoom, 0.0)
                        } else {
                            let base_w = if self.preview_rotate { viewport.height } else { viewport.width };
                            let base_h = if self.preview_rotate { viewport.width } else { viewport.height };
                            // Reference htmlFrameStyles sizes the frame at
                            // width/height * zoom and then CSS-transforms it
                            // with scale(zoom); the 5px black frame scales too.
                            let inner_w = base_w * zoom * zoom;
                            let inner_h = base_h * zoom * zoom;
                            let border = 5.0 * zoom;
                            h_flex().w_full().justify_center().items_start()
                                .child(browser_preview_stage(spec, inner_w, inner_h, border))
                                .into_any_element()
                        }
                    } else {
                        browser_preview::hide();
                        empty_preview("Rendering HTML preview...", colors.neutral_foreground_3)
                    };
                    col.child(preview_area).into_any_element()
                } else {
                    browser_preview::hide();
                    empty_preview("Rendering HTML preview...", colors.neutral_foreground_3)
                };
                let attachments = collect_attachments(&d.parts);
                let message_id = d.id.clone();
                let attachment_bar: AnyElement = v_flex().p_4().gap_2().border_b_1().border_color(colors.neutral_stroke_2)
                    .children(attachments.iter().map(|a| {
                        let url = if !a.url.trim().is_empty() {
                            a.url.clone()
                        } else {
                            format!("/api/Messages/{}/part/{}/content?download=true", message_id, a.id)
                        };
                        Button::new(format!("attachment-{}", a.id)).small().primary().icon(IconName::Attach)
                            .label(a.file_name.clone().unwrap_or_else(|| "attachment".into()))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_attachment(url.clone(), cx)))
                            .into_any_element()
                    }))
                    .into_any_element();
                v_flex().gap_0()
                    .when(!attachments.is_empty(), |el| el.child(attachment_bar))
                    .child(div().px_4().py_2().border_b_1().border_color(colors.neutral_stroke_2).child(inner_tabs))
                    .child(content)
                    .into_any_element()
            }
        };

        let scroll = self.detail_scroll.clone();
        v_flex().size_full().min_h(px(0.))
            .child(
                v_flex().p_4().gap_2().border_b_1().border_color(colors.neutral_stroke_2)
                    .child(h_flex().items_start().justify_between().gap_3()
                        .child(div().flex_1().min_w(px(0.)).text_xl().font_weight(FontWeight::SEMIBOLD).child(subject))
                        .child(h_flex().gap_1().items_center()
                            .when(is_spam, |el| el.child(Badge::new("spam-badge").label("Spam").with_color(BadgeColor::Danger)))
                            .when(warning_count > 0, |el| el.child(Badge::new("warnings-badge").label(format!("{warning_count} warning(s)")).with_color(BadgeColor::Warning)))
                            .when(d.secure_connection, |el| el.child(Badge::new("secure-badge").label("TLS").with_color(BadgeColor::Success)))))
                    .child(detail_line("From", d.from.clone().unwrap_or_default(), colors.neutral_foreground_3))
                    .child(recipient_line("To", &d.to, &d.delivered_to, colors.neutral_foreground_3))
                    .when(!d.cc.is_empty(), |el| el.child(recipient_line("Cc", &d.cc, &d.delivered_to, colors.neutral_foreground_3)))
                    .when(!d.bcc.is_empty(), |el| el.child(recipient_line("Bcc", &d.bcc, &d.delivered_to, colors.neutral_foreground_3)))
                    .child(detail_line("Received", short_date(&d.received_date), colors.neutral_foreground_3))
                    .when(!d.delivered_to.is_empty(), |el| el.child(detail_line("Delivered to", d.delivered_to.join(", "), colors.neutral_foreground_3)))
                    .when_some(d.relay_error.clone().filter(|e| !e.is_empty()), |el, e| el.child(MessageBar::new("relay-error", e).with_intent(MessageBarIntent::Error).title("Message relay error")))
                    .when_some(d.mime_parse_error.clone().filter(|e| !e.is_empty()), |el, e| el.child(MessageBar::new("parse-error", format!("Message parse error: {e}")).with_intent(MessageBarIntent::Error)))
                    .children(d.warnings.iter().enumerate().map(|(i, w)| {
                        MessageBar::new(format!("message-warning-{i}"), format!("Warning: {}", w.details))
                            .with_intent(MessageBarIntent::Warning)
                            .into_any_element()
                    }))
                    .child(
                        h_flex().gap_2().flex_wrap()
                            .child(Button::new("reply-btn").small().primary()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/back.svg"), gpui_fluent_ui::Hsla::white()))
                                .label("Reply").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_reply(false, window, cx))))
                            .child(Button::new("reply-all-btn").small()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/back.svg"), colors.neutral_foreground_1))
                                .label("Reply all").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_reply(true, window, cx))))
                            .child(Button::new("relay-btn").small()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/d-arrow-right.svg"), colors.neutral_foreground_1))
                                .label("Relay...").disabled(!self.relay_available()).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_relay(window, cx))))
                            .child(Button::new("download-btn").small()
                                .icon_element(upstream_icon(include_bytes!("../../../assets/icons/download.svg"), colors.neutral_foreground_1))
                                .label("Download").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.download_selected_message(cx)))),
                    ),
            )
            .child(div().px_4().border_b_1().border_color(colors.neutral_stroke_2).child(tab_list))
            .child(
                div().flex_1().min_h(px(0.)).w_full()
                    .on_children_prepainted(|bounds, _, _| {
                        if let Some(clip) = bounds.first().copied() {
                            browser_preview::set_clip_bounds(clip);
                        }
                    })
                    .child(
                        v_flex().id("detail-scroll").flex_1().min_h(px(0.)).overflow_y_scroll().track_scroll(&scroll)
                            .child(body),
                    ),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------------
    // Sessions
    // ---------------------------------------------------------------------
    pub(crate) fn render_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.fluent().colors;
        let row_count = self.sessions.results.len();
        let grid = DataGrid::new("sessions-grid", &self.session_grid)
            .accessibility_label("Sessions")
            .small()
            .with_row_height(px(68.))
            .columns([
                DataGridColumn::new("started", "Started").with_width(px(128.)),
                DataGridColumn::new("client", "Client").with_width(px(150.)),
                DataGridColumn::new("messages", "Messages").with_width(px(88.)),
                DataGridColumn::new("size", "Size").with_width(px(72.)),
                DataGridColumn::new("ended", "Ended").with_width(px(128.)),
                DataGridColumn::new("status", "Status").with_width(px(88.)),
            ])
            .row_count(row_count)
            .cell(cx.processor(|this, cell: DataGridCell, _, _| {
                let Some(s) = this.sessions.results.get(cell.row()).cloned() else { return cell.layout("").into_any_element(); };
                match cell.column() {
                    0 => clamped_cell(cell, short_date(&s.start_date)),
                    1 => {
                        let client = s.client_name.clone().filter(|c| !c.is_empty()).or(s.client_address.clone()).unwrap_or_else(|| "Unknown".into());
                        clamped_cell(cell, client)
                    }
                    2 => clamped_cell(cell, s.number_of_messages.to_string()),
                    3 => clamped_cell(cell, human_size(s.size)),
                    4 => clamped_cell(cell, s.end_date.as_deref().map(short_date).unwrap_or_else(|| "Active".into())),
                    _ => {
                        if s.terminated_with_error {
                            h_flex().child(Badge::new(format!("session-err-{}", cell.row())).label("Error").with_color(BadgeColor::Danger).small()).into_any_element()
                        } else if s.has_warnings {
                            h_flex().child(Badge::new(format!("session-warn-{}", cell.row())).label("Warnings").with_color(BadgeColor::Warning).small()).into_any_element()
                        } else {
                            cell.layout(if s.end_date.is_some() { "Closed" } else { "Active" }).into_any_element()
                        }
                    }
                }
            }))
            .on_row_activate(cx.listener(|this, event: &DataGridRowActivation, _, cx| {
                if let Some(s) = this.sessions.results.get(event.row()) {
                    this.open_session(s.id.clone());
                    cx.notify();
                }
            }));

        let split_vertical = self.split_vertical;
        let compact = split_pane_width(split_vertical, self.nav_collapsed, window, self.session_list_pane_size) < 700.0;
        let layout_label = if split_vertical { "Left/right" } else { "Top/bottom" };
        let layout_a11y = if split_vertical { "Switch to left/right layout" } else { "Switch to top/bottom layout" };
        let layout_icon: &'static [u8] = if split_vertical {
            include_bytes!("../../../assets/icons/layout-columns.svg").as_slice()
        } else {
            include_bytes!("../../../assets/icons/layout-rows.svg").as_slice()
        };
        let left = v_flex().size_full().min_w(px(0.)).min_h(px(0.)).bg(colors.neutral_background_1)
            .child(h_flex().p_3().gap_2().items_center().justify_between()
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(format!("SMTP sessions ({})", self.sessions.row_count)))
                .child(h_flex().gap_1().items_center()
                    .child(Button::new("sessions-layout-toggle").small().subtle()
                        .icon_element(upstream_icon(layout_icon, colors.neutral_foreground_1))
                        .label(layout_label)
                        .accessibility_label(layout_a11y)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.split_vertical = !this.split_vertical;
                            save_split_vertical(this.split_vertical);
                            cx.notify();
                        })))
                    .child(Button::new("sessions-refresh").small().subtle().icon(IconName::ArrowClockwise24).label("Refresh").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_sessions(cx))))))
            .child(div().flex_1().min_h(px(0.)).px_2()
                .when_some(self.sessions_error.clone(), |el, e| el.child(MessageBar::new("sessions-error", e).with_intent(MessageBarIntent::Error)))
                .child(if row_count == 0 {
                    v_flex().size_full().items_center().justify_center().child(div().text_sm().text_color(colors.neutral_foreground_3).child("No SMTP sessions yet")).into_any_element()
                } else if compact {
                    let rows: Vec<AnyElement> = self.sessions.results.iter().cloned().map(|s| {
                        let selected = self.selected_session.as_deref() == Some(s.id.as_str());
                        let client = s.client_name.clone().filter(|c| !c.is_empty())
                            .or(s.client_address.clone())
                            .unwrap_or_else(|| "Unknown".into());
                        let status: Option<AnyElement> = if s.terminated_with_error {
                            Some(Badge::new(format!("session-compact-err-{}", s.id)).label("Error").with_color(BadgeColor::Danger).small().into_any_element())
                        } else if s.has_warnings {
                            Some(Badge::new(format!("session-compact-warn-{}", s.id)).label("Warnings").with_color(BadgeColor::Warning).small().into_any_element())
                        } else {
                            None
                        };
                        let started = short_date(&s.start_date);
                        let ended = s.end_date.as_deref().map(short_date).unwrap_or_else(|| "Active".into());
                        let summary = format!(
                            "{} message{} • {}",
                            s.number_of_messages,
                            if s.number_of_messages == 1 { "" } else { "s" },
                            human_size(s.size)
                        );
                        let session_id = s.id.clone();
                        v_flex()
                            .id(SharedString::from(format!("session-compact-{}", s.id)))
                            .w_full().px_3().py_2().gap_1()
                            .border_b_1().border_color(colors.neutral_stroke_2)
                            .when(selected, |el| el.bg(colors.neutral_background_2))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.open_session(session_id.clone());
                                cx.notify();
                            }))
                            .child(
                                h_flex().w_full().items_center().gap_2()
                                    .child(div().flex_1().min_w(px(0.)).text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(client))
                                    .children(status),
                            )
                            .child(div().w_full().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_3).text_ellipsis()
                                .child(format!("Started {started} • Ended {ended}")))
                            .child(div().w_full().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_3).text_ellipsis().child(summary))
                            .into_any_element()
                    }).collect();
                    v_flex().id("sessions-compact-list").size_full().min_h(px(0.)).overflow_y_scroll().children(rows).into_any_element()
                } else { grid.into_any_element() }));

        let right: AnyElement = if self.session_loading {
            v_flex().size_full().items_center().justify_center().child(Spinner::new("session-loading").label("Loading session")).into_any_element()
        } else if let Some(d) = self.session_detail.clone() {
            let log_scroll = ScrollHandle::new();
            v_flex().size_full().min_h(px(0.))
                .child(v_flex().p_4().gap_1().border_b_1().border_color(colors.neutral_stroke_2)
                    .child(h_flex().justify_between().items_center()
                        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("Session"))
                        .child(Button::new("session-delete").small().subtle().icon(IconName::Delete).label("Delete").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.delete_session(d.id.clone(), cx)))))
                    .child(detail_line("Client", d.client_name.clone().filter(|s| !s.is_empty()).or(d.client_address.clone()).unwrap_or_else(|| "Unknown".into()), colors.neutral_foreground_3))
                    .child(detail_line("Started", short_date(&d.start_date), colors.neutral_foreground_3))
                    .when_some(d.error.clone(), |el, e| el.child(MessageBar::new("session-error", e).with_intent(MessageBarIntent::Error).title("Session error"))))
                .child(v_flex().p_4().gap_1().border_b_1().border_color(colors.neutral_stroke_2)
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Session log"))
                    .child(div().id("session-log-scroll").max_h(px(300.)).overflow_y_scroll().track_scroll(&log_scroll)
                        .child(div().text_xs().font_family(mono_font_family()).line_height(px(18.)).child(if self.session_log.is_empty() { "(no log)".into() } else { self.session_log.clone() }))))
                .into_any_element()
        } else {
            v_flex().size_full().items_center().justify_center().gap_2()
                .child(Icon::new(IconName::Clock))
                .child(div().text_sm().text_color(colors.neutral_foreground_3).child("Select a session to view its log"))
                .into_any_element()
        };

        let right_pane = v_flex().size_full().min_w(px(0.)).min_h(px(0.)).bg(colors.neutral_background_1).child(right);
        let pane_fraction = (self.session_list_pane_size / 100.0).clamp(0.10, 0.90);
        let handle = split_drag_handle(split_vertical, colors.neutral_stroke_2);
        let split = if split_vertical {
            v_flex().size_full().min_h(px(0.))
                .child(div().w_full().h(relative(pane_fraction)).min_h(px(0.)).child(left))
                .child(handle)
                .child(v_flex().flex_1().w_full().min_h(px(0.)).child(right_pane))
        } else {
            h_flex().size_full().min_h(px(0.)).items_stretch()
                .child(div().w(relative(pane_fraction)).min_w(px(0.)).h_full().child(left))
                .child(handle)
                .child(v_flex().flex_1().min_w(px(0.)).h_full().min_h(px(0.)).child(right_pane))
        };
        split.id("sessions-splitter")
            .on_drag_move::<PanelResizeDrag>(cx.listener(move |this, event: &gpui_fluent_ui::DragMoveEvent<PanelResizeDrag>, _, cx| {
                let vertical = this.split_vertical;
                let (origin, size, position) = if vertical {
                    (
                        f32::from(event.bounds.origin.y),
                        f32::from(event.bounds.size.height),
                        f32::from(event.event.position.y),
                    )
                } else {
                    (
                        f32::from(event.bounds.origin.x),
                        f32::from(event.bounds.size.width),
                        f32::from(event.event.position.x),
                    )
                };
                let percent = ((position - origin) / size.max(1.0) * 100.0).clamp(10., 90.);
                if (this.session_list_pane_size - percent).abs() > 0.05 {
                    this.session_list_pane_size = percent;
                    save_panel_percent(SESSION_LIST_PANESIZE_KEY, percent);
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    // ---------------------------------------------------------------------
    // Server log
    // ---------------------------------------------------------------------
    pub(crate) fn render_logs(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.fluent().colors;
        let mut level_opts = vec![ListboxOption::new("", "All levels")];
        level_opts.extend(self.log_levels.iter().map(|l| ListboxOption::new(l.clone(), l.clone())));
        let mut source_opts = vec![ListboxOption::new("", "All sources")];
        source_opts.extend(self.log_sources.iter().map(|s| ListboxOption::new(s.clone(), s.clone())));

        let entries: Vec<AnyElement> = self.logs.iter().map(|e| {
            let level_color = match e.level.to_ascii_lowercase().as_str() {
                "error" | "fatal" => colors.status_danger_foreground_1,
                "warn" | "warning" => colors.status_warning_foreground_1,
                _ => colors.neutral_foreground_2,
            };
            let text = if e.exception.is_empty() { e.message.clone() } else { format!("{}\n{}", e.message, e.exception) };
            h_flex().items_start().gap_2().px_3().py_1().border_b_1().border_color(colors.neutral_stroke_1)
                .child(div().w(px(138.)).flex_none().text_xs().font_family(mono_font_family()).text_color(colors.neutral_foreground_3).child(short_date(&e.timestamp)))
                .child(div().w(px(82.)).flex_none().text_xs().font_family(mono_font_family()).font_weight(FontWeight::SEMIBOLD).text_color(level_color).child(e.level.clone()))
                .child(div().w(px(92.)).flex_none().text_xs().text_color(colors.neutral_foreground_3).child(e.source.clone()))
                .child(div().flex_1().min_w(px(0.)).text_xs().font_family(mono_font_family()).child(text))
                .into_any_element()
        }).collect();

        let scroll = self.log_scroll.clone();
        v_flex().size_full().min_h(px(0.)).bg(colors.neutral_background_1)
            .child(
                h_flex().p_3().gap_2().items_center().border_b_1().border_color(colors.neutral_stroke_2)
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child("Server log"))
                    .child(div().flex_1())
                    .child(SearchBox::new(&self.log_search).small().w(px(220.)).on_change(cx.listener(|this, text: &SharedString, _, cx| {
                        if this.log_search_text == text.as_ref() { return; }
                        this.log_search_text = text.to_string();
                        this.refresh_logs(cx);
                    })))
                    .child(Select::new("log-level-select", &self.log_level_select).small().w(px(130.)).accessibility_label("Log level").options(level_opts).selected_value(self.log_level.clone()).on_change(cx.listener(|this, v: &SharedString, _, cx| {
                        this.log_level = v.to_string();
                        this.refresh_logs(cx);
                    })))
                    .child(Select::new("log-source-select", &self.log_source_select).small().w(px(140.)).accessibility_label("Log source").options(source_opts).selected_value(self.log_source.clone()).on_change(cx.listener(|this, v: &SharedString, _, cx| {
                        this.log_source = v.to_string();
                        this.refresh_logs(cx);
                    })))
                    .child(Button::new("logs-refresh").small().subtle().icon(IconName::ArrowClockwise24).label("Refresh").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_logs(cx))))
                    .child(Button::new("logs-clear").small().subtle().label("Clear").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let api = this.api.clone();
                        let tx = this.tx.clone();
                        spawn(tx, async move {
                            let _ = api.delete("/api/ServerLog").await;
                            Msg::Tick
                        });
                        this.refresh_logs(cx);
                    }))),
            )
            .when_some(self.logs_error.clone(), |el, e| el.child(div().p_3().child(MessageBar::new("logs-error", e).with_intent(MessageBarIntent::Error))))
            .child(
                v_flex().id("log-scroll").flex_1().min_h(px(0.)).overflow_y_scroll().track_scroll(&scroll)
                    .when(entries.is_empty(), |el| el.child(div().p_4().text_sm().text_color(colors.neutral_foreground_3).child("No log entries match the current filters.")))
                    .children(entries),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------------
    // Compose and relay dialogs
    // ---------------------------------------------------------------------
    pub(crate) fn render_compose_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.fluent().colors;
        let title = if self.compose_is_reply { "Reply to message" } else { "New message" };
        let cancel_handle = self.compose_dialog.clone();
        let dialog = Dialog::new("compose-dialog", &self.compose_dialog)
            .title(title)
            .description("Messages are sent through the configured relay SMTP server.")
            .with_max_width(px(760.))
            .action(Button::new("compose-cancel").label("Cancel").on_click(move |_, window, cx| cancel_handle.close(window, cx)))
            .action(Button::new("compose-send").primary().label(if self.compose_sending { "Sending…" } else { "Send" }).disabled(self.compose_sending).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.send_compose(window, cx))))
            .child(
                v_flex().gap_3().min_w(px(0.))
                    .child(compose_field("From", &self.compose_from))
                    .child(compose_field("To", &self.compose_to))
                    .child(h_flex().gap_3().items_start().child(div().flex_1().child(compose_field("Cc", &self.compose_cc))).child(div().flex_1().child(compose_field("Bcc", &self.compose_bcc))))
                    .child(compose_field("Subject", &self.compose_subject))
                    .child(v_flex().gap_2()
                        .child(h_flex().gap_2().items_center()
                            .child(Button::new("compose-add-attachments").small().icon(IconName::Attach).label("Add attachments…").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_attachments(cx))))
                            .when(self.compose_attachments.is_empty(), |el| el.child(div().text_xs().text_color(colors.neutral_foreground_3).child("No attachments")))
                            .child(div().flex_1())
                            .children(self.compose_attachments.iter().enumerate().map(|(i, att)| {
                                let size = base64::engine::general_purpose::STANDARD.decode(&att.base64).map(|b| b.len()).unwrap_or(0);
                                h_flex().gap_1().items_center()
                                    .child(Badge::new(format!("compose-att-{i}")).label(format!("{} ({})", att.file_name, human_size(size as i32))).with_color(BadgeColor::Informative).small())
                                    .child(Button::new(format!("compose-att-remove-{i}")).small().subtle().icon(IconName::Dismiss).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        if i < this.compose_attachments.len() { this.compose_attachments.remove(i); }
                                        cx.notify();
                                    })))
                                    .into_any_element()
                            }))))
                    .child(v_flex().gap_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(colors.neutral_foreground_2).child("Body (HTML)"))
                        .child(Textarea::new(&self.compose_body).accessibility_label("Body").h(px(230.)).w_full()))
                    .when_some(self.compose_error.clone(), |el, e| el.child(MessageBar::new("compose-error", e).with_intent(MessageBarIntent::Error))),
            );
        dialog.into_any_element()
    }

    pub(crate) fn render_relay_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let cancel_handle = self.relay_dialog.clone();
        let dialog = Dialog::new("relay-dialog", &self.relay_dialog)
            .title("Relay message")
            .description("Relay the captured message to the configured recipients. Leave empty to use automatic relay rules.")
            .with_max_width(px(620.))
            .action(Button::new("relay-cancel").label("Cancel").on_click(move |_, window, cx| cancel_handle.close(window, cx)))
            .action(Button::new("relay-send").primary().label(if self.relay_sending { "Relaying…" } else { "Relay" }).disabled(self.relay_sending).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.send_relay(window, cx))))
            .child(
                v_flex().gap_3()
                    .child(compose_field("Recipients", &self.relay_to))
                    .when_some(self.relay_error.clone(), |el, e| el.child(MessageBar::new("relay-error-dialog", e).with_intent(MessageBarIntent::Error))),
            );
        dialog.into_any_element()
    }

    pub(crate) fn render_clear_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let cancel_handle = self.clear_dialog.clone();
        let mailbox = self.pending_clear_mailbox.clone().unwrap_or_default();
        let dialog = Dialog::new("clear-dialog", &self.clear_dialog)
            .title("Clear mailbox")
            .description(format!("Delete all messages in mailbox '{mailbox}'?"))
            .with_max_width(px(520.))
            .action(Button::new("clear-cancel").label("Cancel").on_click(move |_, window, cx| cancel_handle.close(window, cx)))
            .action(Button::new("clear-confirm").primary().label("Delete all").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.confirm_clear_mailbox(window, cx))))
            .child(div().text_sm().child("This action cannot be undone."));
        dialog.into_any_element()
    }

    pub(crate) fn render_expression_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use smtp4dev_expr_help as help;
        let colors = cx.fluent().colors;
        let key = self.expr_field.unwrap_or("");
        let ty = help::expression_type_for_field(key);
        let invalid = matches!(self.expr_validation, Some((false, _)));
        let cancel_handle = self.expr_dialog.clone();
        let header = v_flex().gap_1()
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(help::expression_title(ty)))
            .child(div().text_xs().text_color(colors.neutral_foreground_2).child(help::expression_description(ty)))
            .child(h_flex().gap_1().text_xs()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Return Values:"))
                .child(div().text_color(colors.neutral_foreground_2).child(help::return_value_description(ty))))
            .into_any_element();
        let validation_msg: AnyElement = match &self.expr_validation {
            Some((true, msg)) => div().text_xs().text_color(colors.neutral_foreground_1).child(msg.clone()).into_any_element(),
            Some((false, msg)) => div().text_xs().text_color(colors.status_danger_foreground_1).child(msg.clone()).into_any_element(),
            None => div().into_any_element(),
        };
        let left = v_flex().flex_1().min_w(px(0.)).gap_2()
            .child(Textarea::new(&self.expr_input).accessibility_label("Expression").h(px(240.)).w_full())
            .child(h_flex().gap_2().items_center()
                .child(Button::new("expr-validate").small().label("Validate").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.validate_expression_editor(cx))))
                .child(div().flex_1())
                .child(validation_msg))
            .into_any_element();

        let mut panel: Vec<AnyElement> = Vec::new();
        let headers = ["Available Variables", "Standard API Functions", "JavaScript Operators", "Example Expressions"];
        for (idx, title) in headers.iter().enumerate() {
            let open = self.expr_sections[idx];
            panel.push(Button::new(format!("expr-section-{idx}")).small().subtle()
                .label(format!("{} {}", if open { "▾" } else { "▸" }, title))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_expr_section(idx, cx)))
                .into_any_element());
            if !open { continue; }
            match idx {
                0 => {
                    for var in help::top_level_variables(ty) {
                        let is_open = self.expr_expanded == Some(var.name);
                        panel.push(h_flex().gap_2().items_center().pl_2()
                            .child(Button::new(format!("expr-var-toggle-{}", var.name)).small().subtle().label(if is_open { "▾" } else { "▸" })
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_expr_variable(var.name, cx))))
                            .child(Button::new(format!("expr-var-{}", var.name)).small().subtle().label(var.name)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.insert_expression_text(var.name.to_string(), window, cx))))
                            .child(div().text_xs().text_color(colors.neutral_foreground_3).child(var.ty))
                            .child(div().text_xs().text_color(colors.neutral_foreground_2).child(var.description))
                            .into_any_element());
                        if is_open && !var.properties.is_empty() {
                            let mut rows: Vec<AnyElement> = Vec::new();
                            for prop in var.properties {
                                let full_name = format!("{}.{}", var.name, prop.name);
                                let click_text = full_name.clone();
                                rows.push(h_flex().gap_2().items_start().pl_5()
                                    .child(Button::new(format!("expr-prop-{}-{}", var.name, prop.name)).small().subtle().label(prop.name)
                                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.insert_expression_text(click_text.clone(), window, cx))))
                                    .child(div().w(px(84.)).flex_none().text_xs().text_color(colors.neutral_foreground_3).child(prop.ty))
                                    .child(div().flex_1().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_2).child(prop.description))
                                    .into_any_element());
                            }
                            panel.push(v_flex().gap_1().children(rows).into_any_element());
                        }
                    }
                }
                1 => {
                    for func in help::standard_api_functions() {
                        let click_text = func.name.to_string();
                        panel.push(h_flex().gap_2().items_center().pl_2()
                            .child(Button::new(format!("expr-func-{}", func.name)).small().subtle().label(func.name)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.insert_expression_text(click_text.clone(), window, cx))))
                            .child(div().w(px(64.)).flex_none().text_xs().text_color(colors.neutral_foreground_3).child(func.returns))
                            .child(div().flex_1().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_2).child(func.description))
                            .into_any_element());
                    }
                }
                2 => {
                    for op in help::javascript_operators() {
                        let click_text = op.operator.to_string();
                        panel.push(h_flex().gap_2().items_center().pl_2()
                            .child(Button::new(format!("expr-op-{}", op.name)).small().subtle().label(op.operator)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.insert_expression_text(click_text.clone(), window, cx))))
                            .child(div().w(px(96.)).flex_none().text_xs().child(op.name))
                            .child(div().flex_1().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_2).child(op.description))
                            .into_any_element());
                    }
                }
                _ => {
                    let examples = help::example_expressions(ty);
                    if examples.is_empty() {
                        panel.push(div().pl_2().text_xs().text_color(colors.neutral_foreground_3).child("No examples for this expression type").into_any_element());
                    } else {
                        for ex in examples {
                            let click_text = ex.code.to_string();
                            panel.push(v_flex().gap_1().pl_2().pb_2().border_b_1().border_color(colors.neutral_stroke_1)
                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(ex.title))
                                .child(Button::new(format!("expr-example-{}", ex.title)).small().subtle().label(ex.code)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.insert_expression_text(click_text.clone(), window, cx))))
                                .child(div().text_xs().text_color(colors.neutral_foreground_2).child(ex.description))
                                .into_any_element());
                        }
                    }
                }
            }
        }
        let help_panel = v_flex().w(px(440.)).flex_none().h(px(360.)).id("expression-help-scroll").overflow_y_scroll().gap_2().p_2().rounded_md().border_1().border_color(colors.neutral_stroke_1)
            .children(panel).into_any_element();

        let dialog = Dialog::new("expression-dialog", &self.expr_dialog)
            .title("JavaScript Expression Editor")
            .with_max_width(px(980.))
            .action(Button::new("expr-cancel").label("Cancel").on_click(move |_, window, cx| cancel_handle.close(window, cx)))
            .action(Button::new("expr-save").primary().label("Save Expression").disabled(invalid).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.save_expression_editor(window, cx))))
            .child(
                v_flex().gap_2().min_w(px(0.))
                    .child(header)
                    .child(h_flex().gap_3().items_start().child(left).child(help_panel)),
            );
        dialog.into_any_element()
    }

    pub(crate) fn render_getting_started_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.fluent().colors;
        let dismiss_tx = self.tx.clone();
        let smtp_port = self.server.get("port").and_then(Value::as_i64).unwrap_or(25);
        let imap_port = self.server.get("imapPort").and_then(Value::as_i64).filter(|v| *v > 0);
        let pop3_port = self.server.get("pop3Port").and_then(Value::as_i64).filter(|v| *v > 0);
        let host = self.server.get("hostName").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).unwrap_or("localhost").to_string();
        let web_address = self.api.base_url()
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim_end_matches('/')
            .to_string();

        let hero = h_flex().gap_4().items_center().p_4().rounded_lg()
            .bg(colors.brand_background_2)
            .border_1().border_color(colors.compound_brand_stroke)
            .child(
                div().w(px(168.)).h(px(68.)).flex_none().rounded_md()
                    .bg(gpui_fluent_ui::rgba(0xffffffff))
                    .items_center().justify_center()
                    .child(img(super::app_logo()).w(px(152.)).h(px(58.))),
            )
            .child(
                v_flex().gap_1().min_w(px(0.))
                    .child(div().text_2xl().font_weight(FontWeight::BOLD).child("Your local inbox for email testing"))
                    .child(div().text_sm().text_color(colors.neutral_foreground_2)
                        .child("Capture email locally without sending it to real recipients. Point your app or mail client at the details below and messages will appear here instantly.")),
            );

        let info_card = |title: &'static str, value: String, hint: &'static str| {
            v_flex().flex_1().min_w(px(170.)).gap_1().p_3().rounded_md()
                .bg(colors.neutral_background_2)
                .border_1().border_color(colors.neutral_stroke_2)
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(colors.neutral_foreground_3).child(title))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).font_family(mono_font_family()).child(value))
                .child(div().text_xs().text_color(colors.neutral_foreground_3).child(hint))
                .into_any_element()
        };
        let mut connection_cards: Vec<AnyElement> = vec![
            info_card("SMTP server", format!("{host}:{smtp_port}"), "Send mail here from your app"),
            info_card("Web interface", web_address, "Open in your browser"),
        ];
        if let Some(port) = imap_port {
            connection_cards.push(info_card("IMAP", format!("{host}:{port}"), "Optional mailbox access"));
        }
        if let Some(port) = pop3_port {
            connection_cards.push(info_card("POP3", format!("{host}:{port}"), "Optional mailbox access"));
        }

        let docs_card = |id: &'static str, title: &'static str, description: &'static str, url: &'static str| {
            let url = url.to_string();
            div().id(id).flex_1().min_w(px(230.)).p_3().gap_1().rounded_md()
                .bg(colors.neutral_background_1)
                .border_1().border_color(colors.neutral_stroke_2)
                .cursor_pointer()
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(&url)))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_xs().text_color(colors.neutral_foreground_2).child(description))
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(colors.brand_foreground_link).child("Open guide →"))
                .into_any_element()
        };
        let docs_cards = vec![
            docs_card("getting-started-docs-windows", "Windows", "Winget, desktop app, standalone and Windows service", "https://smtp4dev.github.io/docs/installation/#how-to-install-smtp4dev-with-winget"),
            docs_card("getting-started-docs-macos", "macOS", "Install with the .NET tool or a standalone release", "https://smtp4dev.github.io/docs/installation/#how-to-run-smtp4dev-as-a-dotnet-global-tool"),
            docs_card("getting-started-docs-linux", "Linux", "Standalone binaries for x64 and ARM64", "https://smtp4dev.github.io/docs/installation/#downloading-from-github-releases"),
            docs_card("getting-started-docs-docker", "Docker", "Run smtp4dev in a container with persistent storage", "https://smtp4dev.github.io/docs/installation/#how-to-run-smtp4dev-in-docker"),
            docs_card("getting-started-docs-clients", "Apps & clients", "SMTP, IMAP and POP3 settings for your applications", "https://smtp4dev.github.io/docs/configuring-clients/"),
            docs_card("getting-started-docs-configuration", "Configuration", "Options, environment variables and configuration files", "https://smtp4dev.github.io/docs/configuration/"),
        ];

        let body = v_flex().gap_3().min_w(px(0.))
            .child(hero)
            .child(
                v_flex().gap_2()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Connect your application"))
                    .child(h_flex().gap_2().flex_wrap().items_stretch().children(connection_cards)),
            )
            .child(
                v_flex().gap_2()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Choose your platform"))
                    .child(h_flex().gap_2().flex_wrap().items_stretch().children(docs_cards)),
            )
            .child(
                h_flex().gap_2().items_center().p_3().rounded_md()
                    .bg(colors.neutral_background_2)
                    .border_1().border_color(colors.neutral_stroke_2)
                    .child(Icon::new(IconName::Info).text_color(colors.brand_foreground_1))
                    .child(div().flex_1().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_2)
                        .child("Tip: send a message from your app to see it appear instantly. This getting started guide closes automatically when your first SMTP session starts.")),
            );

        let dialog = Dialog::new("getting-started-dialog", &self.getting_started_dialog)
            .title("Getting started with smtp4dev")
            .description("Everything you need to capture your first email.")
            .with_max_width(px(880.))
            .on_open_change(move |open, _, _| {
                if !*open {
                    let _ = dismiss_tx.send(Msg::GettingStartedDismissed);
                }
            })
            .start_action(
                Button::new("getting-started-docs").label("Documentation")
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                        cx.open_url("https://smtp4dev.github.io/docs/");
                    })),
            )
            .action(
                Button::new("getting-started-close").primary().label("Get started")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        let handle = this.getting_started_dialog.clone();
                        handle.close(window, cx);
                        if !this.getting_started_seen {
                            this.mark_getting_started_seen();
                        }
                        cx.notify();
                    })),
            )
            .child(body);
        dialog.into_any_element()
    }
}

fn compose_field(label: &'static str, state: &Entity<InputState>) -> AnyElement {
    // Field labels are drawn directly; the input is named by its placeholder.
    v_flex().gap_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(label)).child(Input::new(state).w_full()).into_any_element()
}

fn warning_tooltip_body(m: &crate::models::MessageSummary, colors: gpui_fluent_ui::tokens::ColorTokens) -> AnyElement {
    let mut body = v_flex().gap_1()
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Message analysis"));
    let status = if !m.analysis_status.is_empty() {
        m.analysis_status.clone()
    } else {
        m.analysis.get("status").and_then(Value::as_str).unwrap_or("").to_string()
    };
    if status == "pending" {
        return body.child(div().text_xs().text_color(colors.neutral_foreground_3).child("Analysis in progress…")).into_any_element();
    }
    if status == "notAnalyzed" || status.is_empty() {
        return body.child(div().text_xs().text_color(colors.neutral_foreground_3).child("Not analysed yet")).into_any_element();
    }
    let categories = m.analysis.get("categories").and_then(Value::as_object);
    let mut any = false;
    if let Some(categories) = categories {
        for (key, label) in [
            ("mime", "MIME"),
            ("spam", "Spam"),
            ("grammar", "Grammar"),
            ("htmlCompatibility", "HTML Compatibility"),
            ("htmlValidation", "HTML Validation"),
        ] {
            let Some(cat) = categories.get(key) else { continue; };
            let count = cat.get("count").and_then(Value::as_i64).unwrap_or(0);
            let cat_status = cat.get("status").and_then(Value::as_str).unwrap_or("");
            let summary = cat.get("summary").and_then(Value::as_str).unwrap_or("");
            let details = cat.get("details").and_then(Value::as_array).cloned().unwrap_or_default();
            if cat_status.is_empty() && count == 0 && summary.is_empty() && details.is_empty() { continue; }
            any = true;
            let status_text = if cat_status == "complete" {
                format!("{count} warning{}", if count == 1 { "" } else { "s" })
            } else {
                cat_status.to_string()
            };
            let mut block = v_flex().gap_0().mt_1()
                .child(h_flex().justify_between().gap_3()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(label))
                    .child(div().text_xs().text_color(colors.neutral_foreground_3).child(status_text)));
            if !summary.is_empty() {
                block = block.child(div().text_xs().text_color(colors.neutral_foreground_3).child(summary.to_string()));
            }
            for detail in details {
                if let Some(text) = detail.as_str() {
                    block = block.child(div().text_xs().text_color(colors.neutral_foreground_3).child(format!("• {text}")));
                }
            }
            body = body.child(block);
        }
    }
    if !any {
        body = body.child(div().text_xs().text_color(colors.neutral_foreground_3).child(
            if m.has_warnings { "Message has warnings" } else { "No warnings found" },
        ));
    }
    body.into_any_element()
}

fn upstream_tab_icon(name: &str, color: gpui_fluent_ui::Hsla) -> Icon {
    Icon::from_path(format!("upstream-icons/{name}"))
        .with_color(color)
        .with_edge(px(16.))
}

struct UiTab {
    value: &'static str,
    label: &'static str,
    icon: Option<AnyElement>,
    badge: i64,
}

impl UiTab {
    fn new(value: &'static str, label: &'static str) -> Self {
        Self { value, label, icon: None, badge: 0 }
    }

    fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    fn badge(mut self, count: i64) -> Self {
        self.badge = count;
        self
    }
}

fn render_ui_tabs(
    tabs: Vec<UiTab>,
    selected: &str,
    colors: gpui_fluent_ui::tokens::ColorTokens,
    cx: &mut Context<DesktopApp>,
    on_select: impl Fn(&mut DesktopApp, &str, &mut Context<DesktopApp>) + Clone + 'static,
) -> AnyElement {
    let mut row = h_flex().items_center().gap_4().h(px(32.));
    for tab in tabs {
        let is_selected = selected == tab.value;
        let value = tab.value;
        let handler = on_select.clone();
        let mut item = h_flex()
            .id(SharedString::from(format!("ui-tab-{}", tab.value)))
            .items_center().gap_1().h_full().px(px(2.)).cursor_pointer()
            .border_b_2()
            .border_color(if is_selected { colors.brand_background } else { gpui_fluent_ui::transparent_black() })
            .text_sm()
            .when(is_selected, |el| el.font_weight(FontWeight::SEMIBOLD).text_color(colors.neutral_foreground_1))
            .when(!is_selected, |el| el.text_color(colors.neutral_foreground_2))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| handler(this, value, cx)));
        if let Some(icon) = tab.icon {
            item = item.child(icon);
        }
        item = item.child(div().child(tab.label));
        if tab.badge > 0 {
            item = item.child(
                Badge::new(format!("ui-tab-badge-{}", tab.value))
                    .label(tab.badge.to_string())
                    .with_color(BadgeColor::Warning)
                    .icon(IconName::Warning12Filled)
                    .small(),
            );
        }
        row = row.child(item);
    }
    row.into_any_element()
}

fn detail_line(label: &'static str, value: String, muted: impl Into<gpui_fluent_ui::Hsla>) -> AnyElement {
    h_flex().items_start().gap_2()
        .child(div().w(px(84.)).flex_none().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(muted).child(label))
        .child(div().flex_1().min_w(px(0.)).text_xs().child(value))
        .into_any_element()
}

fn recipient_line(label: &'static str, recipients: &[String], delivered: &[String], muted: impl Into<gpui_fluent_ui::Hsla>) -> AnyElement {
    let color = muted.into();
    h_flex().items_start().gap_2()
        .child(div().w(px(84.)).flex_none().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(color.clone()).child(label))
        .child(h_flex().flex_1().min_w(px(0.)).flex_wrap().gap_x_1()
            .children(recipients.iter().map(|r| {
                let is_delivered = delivered.iter().any(|d| d == r);
                div().text_xs()
                    .when(is_delivered, |el| el.font_weight(FontWeight::SEMIBOLD))
                    .child(format!("{r},"))
                    .into_any_element()
            })))
        .into_any_element()
}

fn collect_attachments(parts: &[Part]) -> Vec<Attachment> {
    fn walk(parts: &[Part], out: &mut Vec<Attachment>) {
        for part in parts {
            out.extend(part.attachments.iter().cloned());
            walk(&part.child_parts, out);
        }
    }
    let mut out = Vec::new();
    walk(parts, &mut out);
    out
}

fn render_part_image(image: &html_preview::LoadedImage) -> AnyElement {
    v_flex().p_4().items_start()
        .child(gpui_fluent_ui::img(image.render.clone())
            .w(px(image.width as f32))
            .h(px(image.height as f32)))
        .into_any_element()
}

fn empty_preview(msg: &'static str, muted: impl Into<gpui_fluent_ui::Hsla>) -> AnyElement {
    v_flex().p_8().items_center().justify_center().child(div().text_sm().text_color(muted).child(msg)).into_any_element()
}

fn clamped_cell(cell: DataGridCell, text: String) -> AnyElement {
    if text.is_empty() {
        return div().into_any_element();
    }
    let label = cell.text(text);
    div()
        .w_full()
        .min_w(px(0.))
        .text_ellipsis()
        .line_clamp(3)
        .child(label)
        .into_any_element()
}

struct PanelResizeDrag;
struct PanelResizeGhost;

impl gpui_fluent_ui::Render for PanelResizeGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn split_drag_handle(vertical: bool, line: gpui_fluent_ui::Hsla) -> AnyElement {
    let handle = if vertical {
        v_flex().w_full().h(px(9.)).flex_none().items_center().justify_center().cursor_row_resize()
            .child(div().w_full().h(px(1.)).bg(line))
    } else {
        h_flex().w(px(9.)).h_full().flex_none().items_center().justify_center().cursor_col_resize()
            .child(div().w(px(1.)).h_full().bg(line))
    };
    handle.id("split-drag-handle")
        .on_drag(PanelResizeDrag, |_, _, _, cx| cx.new(|_| PanelResizeGhost))
        .into_any_element()
}

fn split_pane_width(vertical: bool, nav_collapsed: bool, window: &Window, percent: f32) -> f32 {
    let viewport = window.viewport_size();
    let nav_w = if nav_collapsed { 0.0 } else { 220.0 };
    let shell_w = (f32::from(viewport.width) - nav_w).max(1.0);
    if vertical { shell_w } else { shell_w * percent / 100.0 }
}

fn browser_preview_stage(
    spec: std::sync::Arc<browser_preview::PreviewSpec>,
    inner_w: f32,
    inner_h: f32,
    border: f32,
) -> AnyElement {
    let outer_w = (inner_w + border * 2.0).max(1.0);
    let outer_h = (inner_h + border * 2.0).max(1.0);
    let inner_w = inner_w.max(1.0);
    let inner_h = inner_h.max(1.0);
    div()
        .w(px(outer_w))
        .h(px(outer_h))
        .flex_none()
        .p(px(border))
        .bg(if border > 0.0 {
            gpui_fluent_ui::rgba(0x000000ff)
        } else {
            gpui_fluent_ui::rgba(0xffffffff)
        })
        .on_children_prepainted(move |bounds, window, cx| {
            if let Some(inner) = bounds.first().copied() {
                browser_preview::sync_surface(spec.clone(), inner, window, cx);
            }
        })
        .child(div().w(px(inner_w)).h(px(inner_h)))
        .into_any_element()
}

fn flatten_parts(parts: &[Part]) -> Vec<(usize, Part)> {
    fn walk(parts: &[Part], depth: usize, out: &mut Vec<(usize, Part)>) {
        for p in parts {
            out.push((depth, p.clone()));
            walk(&p.child_parts, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(parts, 0, &mut out);
    out
}

// -------------------------------------------------------------------------
// Analysis pane
// -------------------------------------------------------------------------
fn render_analysis(app: &mut DesktopApp, cx: &mut Context<DesktopApp>) -> AnyElement {
    let colors = cx.fluent().colors;
    if let Some(err) = &app.analysis_error {
        return v_flex().p_4().child(MessageBar::new("analysis-error", err.clone()).with_intent(MessageBarIntent::Error).title("Analysis failed")).into_any_element();
    }
    let Some(a) = app.analysis.clone() else {
        return v_flex().p_8().items_center().justify_center().child(Spinner::new("analysis-loading").label("Running analysis…")).into_any_element();
    };
    let cat_count = |k: &str| a.summary.get("categories").and_then(|c| c.get(k)).and_then(|x| x.get("count")).and_then(Value::as_i64).unwrap_or(0);
    let spam_count = cat_count("spam");
    let grammar_count = cat_count("grammar");
    let compat_count = cat_count("htmlCompatibility");
    let valid_count = cat_count("htmlValidation");
    let status = a.status.clone();

    let current = app.analysis_tab.clone();
    let tabs = render_ui_tabs(
        vec![
            UiTab::new("spam", "Spam").badge(spam_count),
            UiTab::new("grammar", "Grammar").badge(grammar_count),
            UiTab::new("compat", "HTML Compatibility").badge(compat_count),
            UiTab::new("validation", "HTML Validation").badge(valid_count),
        ],
        current.as_ref(),
        colors,
        cx,
        |this, value, cx| {
            this.analysis_tab = value.to_string().into();
            cx.notify();
        },
    );

    let checks = &a.checks;
    let content: AnyElement = match current.as_ref() {
        "grammar" => render_grammar(checks.get("grammar").cloned().unwrap_or(Value::Null), status.as_str(), colors),
        "compat" => render_compat(checks.get("htmlCompatibility").cloned().unwrap_or(Value::Null), status.as_str(), colors),
        "validation" => render_validation(checks.get("htmlValidation").cloned().unwrap_or(Value::Null), status.as_str(), colors),
        _ => render_spam(checks.get("spam").cloned().unwrap_or(Value::Null), status.as_str(), colors),
    };

    v_flex().gap_0()
        .child(div().px_4().py_2().border_b_1().border_color(colors.neutral_stroke_2).child(tabs))
        .child(div().p_4().child(content))
        .into_any_element()
}

fn status_card(title: &'static str, body: impl Into<SharedString>, intent: MessageBarIntent) -> AnyElement {
    MessageBar::new(format!("analysis-{title}"), body.into()).with_intent(intent).title(title).into_any_element()
}

fn render_spam(spam: Value, analysis_status: &str, colors: gpui_fluent_ui::tokens::ColorTokens) -> AnyElement {
    if analysis_status == "pending" || analysis_status == "notAnalyzed" || analysis_status.is_empty() {
        return v_flex().gap_2().child(Spinner::new("spam-pending").label("Spam scoring in progress…")).into_any_element();
    }
    let status = spam.get("status").and_then(Value::as_str).unwrap_or("pending");
    if status != "complete" {
        let msg = match status {
            "disabled" => "Spam scoring is disabled in Settings.",
            "skipped" => "Spam scoring is unavailable because the bundled runtime is missing.",
            "failed" => "Spam scoring failed for this message.",
            _ => "This message was not scored by the bundled spam scanner.",
        };
        return status_card("Spam scoring", msg, MessageBarIntent::Info);
    }
    let score = spam.get("score").and_then(Value::as_f64).unwrap_or(0.0);
    let threshold = spam.get("threshold").and_then(Value::as_f64).unwrap_or(0.0);
    let is_spam = spam.get("isSpam").and_then(Value::as_bool).unwrap_or(false);
    let action = spam.get("action").and_then(Value::as_str).unwrap_or("").to_string();
    let mut max_v: f64 = score.max(1.0);
    let thresholds: Vec<(String, f64)> = spam.get("thresholds").and_then(Value::as_object).map(|o| o.iter().filter_map(|(k, v)| v.as_f64().map(|f| (k.clone(), f))).collect()).unwrap_or_default();
    for (_, v) in &thresholds { if *v > max_v { max_v = *v; } }
    let meter_max = max_v * 1.15;
    let symbols: Vec<(String, f64, String)> = spam.get("symbols").and_then(Value::as_array).map(|arr| arr.iter().filter_map(|s| Some((s.get("name")?.as_str()?.to_string(), s.get("score").and_then(Value::as_f64).unwrap_or(0.0), s.get("description").and_then(Value::as_str).unwrap_or("").to_string()))).collect()).unwrap_or_default();
    let rules: Vec<String> = spam.get("rules").and_then(Value::as_array).map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();

    let symbol_rows: Vec<AnyElement> = symbols.iter().map(|(name, sc, desc)| {
        h_flex().items_start().gap_3().px_3().py_2().border_b_1().border_color(colors.neutral_stroke_2)
            .child(div().w(px(160.)).flex_none().text_xs().font_family(mono_font_family()).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
            .child(div().w(px(52.)).flex_none().text_xs().font_family(mono_font_family()).child(format!("{sc:+.2}")))
            .child(div().flex_1().min_w(px(0.)).text_xs().text_color(colors.neutral_foreground_3).child(desc.clone()))
            .into_any_element()
    }).collect();

    v_flex().gap_3().max_w(px(900.))
        .child(if is_spam {
            status_card("Spam classified", "This message was classified as spam.", MessageBarIntent::Warning)
        } else {
            status_card("Not spam", "This message was not classified as spam.", MessageBarIntent::Success)
        })
        .child(h_flex().gap_3().items_center().flex_wrap()
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("Score {score:.2} / Spam threshold {threshold:.2}")))
            .when(!action.is_empty(), |el| el.child(Badge::new("spam-action").label(format!("Action: {action}")).with_color(BadgeColor::Informative).small())))
        .child(div().h(px(12.)).w_full().child(ProgressBar::new("spam-meter").value((score / meter_max) as f32).max(1.0).with_color(if is_spam { ProgressBarColor::Error } else { ProgressBarColor::Success }).accessibility_label("Spam score")))
        .child(h_flex().gap_2().flex_wrap().children(thresholds.iter().map(|(k, v)| Badge::new(format!("thr-{k}")).label(format!("{k}: {v:.1}")).with_appearance(gpui_fluent_ui::component::BadgeAppearance::Tint).small())))
        .when(!rules.is_empty(), |el| el.child(h_flex().gap_2().flex_wrap().children(rules.iter().map(|r| Badge::new(format!("rule-{r}")).label(r.clone()).with_color(BadgeColor::Informative).small()))))
        .child(v_flex().gap_1()
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("Triggered rules and symbols ({})", symbols.len())))
            .when(symbol_rows.is_empty(), |el| el.child(div().text_sm().text_color(colors.neutral_foreground_3).child("No spam rules were triggered.")))
            .child(v_flex().border_1().border_color(colors.neutral_stroke_2).rounded_md().children(symbol_rows)))
        .into_any_element()
}

fn render_grammar(grammar: Value, analysis_status: &str, colors: gpui_fluent_ui::tokens::ColorTokens) -> AnyElement {
    if analysis_status == "pending" || analysis_status == "notAnalyzed" || analysis_status.is_empty() {
        return Spinner::new("grammar-pending").label("Grammar checking in progress…").into_any_element();
    }
    let status = grammar.get("status").and_then(Value::as_str).unwrap_or("pending");
    if status == "failed" { return status_card("Grammar check failed", grammar.get("error").and_then(Value::as_str).unwrap_or("The grammar checker failed.").to_string(), MessageBarIntent::Error); }
    if status == "disabled" { return status_card("Grammar check disabled", "Grammar checking is disabled.", MessageBarIntent::Info); }
    if status != "complete" { return status_card("Grammar checking unavailable", "Grammar checking is unavailable for this message.", MessageBarIntent::Info); }
    let lints = grammar.get("lints").and_then(Value::as_array).cloned().unwrap_or_default();
    if lints.is_empty() { return status_card("No grammar issues", "No grammar issues were found.", MessageBarIntent::Success); }
    let rows: Vec<AnyElement> = lints.iter().enumerate().map(|(i, l)| {
        let msg = l.get("message").and_then(Value::as_str).unwrap_or("");
        let kind = l.get("kind").and_then(Value::as_str).unwrap_or("");
        let pt = l.get("problemText").and_then(Value::as_str).unwrap_or("");
        let sugg: Vec<String> = l.get("suggestions").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        h_flex().items_start().gap_3().px_3().py_2().border_b_1().border_color(colors.neutral_stroke_2)
            .child(div().w(px(24.)).flex_none().text_xs().text_color(colors.neutral_foreground_3).child(format!("{}", i + 1)))
            .child(v_flex().flex_1().min_w(px(0.)).gap_1()
                .child(h_flex().gap_2().items_center()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(msg.to_string()))
                    .when(!kind.is_empty(), |el| el.child(Badge::new(format!("lint-kind-{i}")).label(kind.to_string()).small())))
                .when(!pt.is_empty(), |el| el.child(div().text_xs().font_family(mono_font_family()).text_color(colors.neutral_foreground_2).child(format!("\"{pt}\""))))
                .when(!sugg.is_empty(), |el| el.child(h_flex().gap_1().flex_wrap().child(div().text_xs().text_color(colors.neutral_foreground_3).child("Suggestions:")).children(sugg.iter().enumerate().map(|(j, s)| Badge::new(format!("lint-sugg-{i}-{j}")).label(s.clone()).with_color(BadgeColor::Success).small())))))
            .into_any_element()
    }).collect();
    v_flex().gap_2()
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("{} grammar issue(s) found", lints.len())))
        .child(v_flex().border_1().border_color(colors.neutral_stroke_2).rounded_md().children(rows))
        .child(div().text_xs().text_color(colors.neutral_foreground_3).child("Grammar checked on the server with Harper WebAssembly. No message content leaves this machine."))
        .into_any_element()
}

fn render_compat(compat: Value, analysis_status: &str, colors: gpui_fluent_ui::tokens::ColorTokens) -> AnyElement {
    if analysis_status == "pending" || analysis_status == "notAnalyzed" || analysis_status.is_empty() {
        return Spinner::new("compat-pending").label("HTML compatibility checking in progress…").into_any_element();
    }
    let status = compat.get("status").and_then(Value::as_str).unwrap_or("pending");
    if status == "disabled" { return status_card("HTML compatibility check disabled", "HTML compatibility checking is disabled in Settings.", MessageBarIntent::Info); }
    if status == "failed" { return status_card("HTML compatibility check failed", "The HTML compatibility check failed.", MessageBarIntent::Error); }
    if status != "complete" { return status_card("HTML compatibility unavailable", "HTML compatibility checking is unavailable for this message.", MessageBarIntent::Info); }
    let warnings = compat.get("warnings").and_then(Value::as_array).cloned().unwrap_or_default();
    if warnings.is_empty() { return status_card("No compatibility warnings", "There are no HTML compatibility warnings.", MessageBarIntent::Success); }
    let rows: Vec<AnyElement> = warnings.iter().enumerate().map(|(i, w)| {
        let feature = w.get("feature").and_then(Value::as_str).unwrap_or("");
        let typ = w.get("type").and_then(Value::as_str).unwrap_or("");
        let msg = w.get("message").and_then(Value::as_str).unwrap_or("");
        let is_err = w.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let browsers: Vec<String> = w.get("browsers").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        v_flex().gap_1().px_3().py_2().border_b_1().border_color(colors.neutral_stroke_2)
            .child(h_flex().gap_2().items_center()
                .child(div().text_xs().font_family(mono_font_family()).font_weight(FontWeight::SEMIBOLD).child(feature.to_string()))
                .when(!typ.is_empty(), |el| el.child(Badge::new(format!("compat-type-{i}")).label(typ.to_string()).with_color(if is_err { BadgeColor::Danger } else { BadgeColor::Warning }).small())))
            .when(!msg.is_empty(), |el| el.child(div().text_xs().text_color(colors.neutral_foreground_3).child(msg.to_string())))
            .when(!browsers.is_empty(), |el| el.child(h_flex().gap_1().flex_wrap().children(browsers.iter().enumerate().map(|(j, b)| Badge::new(format!("compat-browser-{i}-{j}")).label(b.clone()).small()))))
            .into_any_element()
    }).collect();
    v_flex().gap_2()
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("{} HTML compatibility warning(s)", warnings.len())))
        .child(v_flex().border_1().border_color(colors.neutral_stroke_2).rounded_md().children(rows))
        .into_any_element()
}

fn render_validation(validation: Value, analysis_status: &str, colors: gpui_fluent_ui::tokens::ColorTokens) -> AnyElement {
    if analysis_status == "pending" || analysis_status == "notAnalyzed" || analysis_status.is_empty() {
        return Spinner::new("validation-pending").label("HTML validation in progress…").into_any_element();
    }
    let status = validation.get("status").and_then(Value::as_str).unwrap_or("pending");
    if status == "disabled" { return status_card("HTML validation disabled", "HTML validation is disabled in Settings.", MessageBarIntent::Info); }
    if status == "failed" { return status_card("HTML validation failed", "HTML validation failed for this message.", MessageBarIntent::Error); }
    if status != "complete" { return status_card("HTML validation unavailable", "HTML validation is unavailable for this message.", MessageBarIntent::Info); }
    let messages = validation.get("messages").and_then(Value::as_array).cloned().unwrap_or_default();
    if messages.is_empty() { return status_card("No validation warnings", "There are no HTML validation warnings.", MessageBarIntent::Success); }
    let rows: Vec<AnyElement> = messages.iter().enumerate().map(|(_i, m)| {
        let msg = m.get("message").and_then(Value::as_str).unwrap_or("");
        let line = m.get("line").and_then(Value::as_i64).unwrap_or(0);
        let col = m.get("column").and_then(Value::as_i64).unwrap_or(0);
        let rule = m.get("ruleUrl").and_then(Value::as_str).unwrap_or("");
        h_flex().items_start().gap_3().px_3().py_2().border_b_1().border_color(colors.neutral_stroke_2)
            .child(div().flex_1().min_w(px(0.)).text_xs().child(msg.to_string()))
            .when(!rule.is_empty(), |el| el.child(div().text_xs().text_color(colors.neutral_foreground_3).child(rule.to_string())))
            .child(div().w(px(60.)).flex_none().text_xs().font_family(mono_font_family()).text_color(colors.neutral_foreground_3).child(format!("{line}:{col}")))
            .into_any_element()
    }).collect();
    v_flex().gap_2()
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("{} HTML validation warning(s)", messages.len())))
        .child(v_flex().border_1().border_color(colors.neutral_stroke_2).rounded_md().children(rows))
        .into_any_element()
}
