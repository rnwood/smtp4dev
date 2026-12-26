//! smtp4dev Desktop library: native Fluent 2 front end plus REST client models.
pub mod api;
pub mod app;
pub mod browser_preview;
pub mod html_preview;
pub mod models;
#[cfg(windows)]
pub mod tray;

/// Application asset source: bundled Fluent assets plus the upstream smtp4dev
/// Element Plus icons used by the shared GPUI UI (navigation, toolbar, message
/// tabs).
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl gpui_fluent_ui::AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui_fluent_ui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if let Some(name) = path.strip_prefix("upstream-icons/") {
            let bytes: Option<&'static [u8]> = match name {
                "back.svg" => Some(include_bytes!("../../../assets/icons/back.svg")),
                "close.svg" => Some(include_bytes!("../../../assets/icons/close.svg")),
                "connection.svg" => Some(include_bytes!("../../../assets/icons/connection.svg")),
                "d-arrow-right.svg" => Some(include_bytes!("../../../assets/icons/d-arrow-right.svg")),
                "delete.svg" => Some(include_bytes!("../../../assets/icons/delete.svg")),
                "document-copy.svg" => Some(include_bytes!("../../../assets/icons/document-copy.svg")),
                "document.svg" => Some(include_bytes!("../../../assets/icons/document.svg")),
                "download.svg" => Some(include_bytes!("../../../assets/icons/download.svg")),
                "edit.svg" => Some(include_bytes!("../../../assets/icons/edit.svg")),
                "files.svg" => Some(include_bytes!("../../../assets/icons/files.svg")),
                "finished.svg" => Some(include_bytes!("../../../assets/icons/finished.svg")),
                "first-aid-kit.svg" => Some(include_bytes!("../../../assets/icons/first-aid-kit.svg")),
                "folder-opened.svg" => Some(include_bytes!("../../../assets/icons/folder-opened.svg")),
                "folder.svg" => Some(include_bytes!("../../../assets/icons/folder.svg")),
                "info-filled.svg" => Some(include_bytes!("../../../assets/icons/info-filled.svg")),
                "layout-columns.svg" => Some(include_bytes!("../../../assets/icons/layout-columns.svg")),
                "layout-rows.svg" => Some(include_bytes!("../../../assets/icons/layout-rows.svg")),
                "memo.svg" => Some(include_bytes!("../../../assets/icons/memo.svg")),
                "message-box.svg" => Some(include_bytes!("../../../assets/icons/message-box.svg")),
                "message.svg" => Some(include_bytes!("../../../assets/icons/message.svg")),
                "monitor.svg" => Some(include_bytes!("../../../assets/icons/monitor.svg")),
                "moon.svg" => Some(include_bytes!("../../../assets/icons/moon.svg")),
                "more.svg" => Some(include_bytes!("../../../assets/icons/more.svg")),
                "question-filled.svg" => Some(include_bytes!("../../../assets/icons/question-filled.svg")),
                "refresh.svg" => Some(include_bytes!("../../../assets/icons/refresh.svg")),
                "search.svg" => Some(include_bytes!("../../../assets/icons/search.svg")),
                "service.svg" => Some(include_bytes!("../../../assets/icons/service.svg")),
                "setting.svg" => Some(include_bytes!("../../../assets/icons/setting.svg")),
                "sunny.svg" => Some(include_bytes!("../../../assets/icons/sunny.svg")),
                "upload.svg" => Some(include_bytes!("../../../assets/icons/upload.svg")),
                "view.svg" => Some(include_bytes!("../../../assets/icons/view.svg")),
                "warning.svg" => Some(include_bytes!("../../../assets/icons/warning.svg")),
                "zoom-out.svg" => Some(include_bytes!("../../../assets/icons/zoom-out.svg")),
                _ => None,
            };
            return match bytes {
                Some(bytes) => Ok(Some(std::borrow::Cow::Borrowed(bytes))),
                None => Err(anyhow::anyhow!("could not find asset at path \"{path}\"")),
            };
        }
        use gpui_fluent_ui::AssetSource as _;
        gpui_fluent_ui::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_fluent_ui::Result<Vec<gpui_fluent_ui::SharedString>> {
        if "upstream-icons/".starts_with(path) || path.starts_with("upstream-icons/") {
            let names = [
                "back.svg", "close.svg", "connection.svg", "d-arrow-right.svg", "delete.svg",
                "document-copy.svg", "document.svg", "download.svg", "edit.svg", "files.svg",
                "finished.svg", "first-aid-kit.svg", "folder-opened.svg", "folder.svg",
                "info-filled.svg", "layout-columns.svg", "layout-rows.svg", "memo.svg", "message-box.svg", "message.svg", "monitor.svg",
                "moon.svg", "more.svg", "question-filled.svg", "refresh.svg", "search.svg",
                "service.svg", "setting.svg", "sunny.svg", "upload.svg", "view.svg", "warning.svg",
                "zoom-out.svg",
            ];
            return Ok(names.iter()
                .map(|n| format!("upstream-icons/{n}"))
                .filter(|p| p.starts_with(path))
                .map(gpui_fluent_ui::SharedString::from)
                .collect());
        }
        use gpui_fluent_ui::AssetSource as _;
        gpui_fluent_ui::assets::Assets.list(path)
    }
}
