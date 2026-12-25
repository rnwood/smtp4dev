//! Axum web host: compatible REST API, SignalR-compatible hub, GPUI WASM UI serving and auth.
pub mod api;
pub mod hubs;
pub mod server;

use api::AuthUser;
use axum::body::Body;
use axum::extract::{OriginalUri, Request, State};
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::Router;
use base64::Engine as _;
use smtp4dev_core::runtime::AppState;
use std::sync::Arc;
use tower_http::services::ServeDir;

#[derive(Clone)]
pub struct AppRouter {
    pub state: Arc<AppState>,
}

pub async fn build_router(state: Arc<AppState>) -> Router {
    let (base_path, content_root) = {
        let s = state.settings.read().await;
        (s.server.base_path.trim().to_string(), s.content_root.clone())
    };

    let api_router = Router::new().without_v07_checks()
        .route("/api/Messages", get(api::messages_list).put(api::messages_import))
        .route("/api/Messages/new", get(api::messages_new))
        .route("/api/Messages/*", delete(api::messages_delete_all))
        .route("/api/Messages/folders", get(api::messages_folders))
        .route("/api/Messages/unreadCounts", get(api::messages_unread_counts))
        .route("/api/Messages/send", post(api::message_send))
        .route("/api/Messages/markAllRead", post(api::messages_mark_all_read))
        .route("/api/Messages/{id}", get(api::message_detail).delete(api::message_delete))
        .route("/api/Messages/{id}/reply", post(api::message_reply))
        .route("/api/Messages/{id}/raw", get(api::message_raw))
        .route("/api/Messages/{id}/source", get(api::message_source))
        .route("/api/Messages/{id}/plaintext", get(api::message_plaintext))
        .route("/api/Messages/{id}/html", get(api::message_html))
        .route("/api/Messages/{id}/download", get(api::message_download))
        .route("/api/Messages/{id}/relay", post(api::message_relay))
        .route("/api/Messages/{id}/markRead", post(api::message_mark_read))
        .route("/api/Messages/{id}/analysis", get(api::message_analysis_get).post(api::message_analysis_post))
        .route("/api/Messages/{id}/grammar", get(api::message_grammar))
        .route("/api/Messages/{id}/html-compatibility", get(api::message_html_compat))
        .route("/api/Messages/{id}/html-validation", get(api::message_html_validation))
        .route("/api/Messages/{id}/part/{partid}/content", get(api::message_part_content))
        .route("/api/Messages/{id}/part/{partid}/source", get(api::message_part_source))
        .route("/api/Messages/{id}/part/{partid}/raw", get(api::message_part_raw))
        .route("/api/Sessions", get(api::sessions_list))
        .route("/api/Sessions/*", delete(api::sessions_delete_all))
        .route("/api/Sessions/{id}", get(api::session_detail).delete(api::session_delete))
        .route("/api/Sessions/{id}/log", get(api::session_log))
        .route("/api/Mailboxes", get(api::mailboxes_list))
        .route("/api/Server", get(api::server_get).post(api::server_post))
        .route("/api/ServerLog", get(api::serverlog_text).delete(api::serverlog_clear))
        .route("/api/ServerLog/entries", get(api::serverlog_entries))
        .route("/api/ServerLog/sources", get(api::serverlog_sources))
        .route("/api/ServerLog/levels", get(api::serverlog_levels))
        .route("/api/Version", get(api::version_get))
        .route("/api/ClientSettings", get(api::client_settings_get))
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware));

    let hub_router = Router::new().without_v07_checks()
        .route("/hubs/notifications", get(hubs::websocket))
        .route("/hubs/notifications/negotiate", post(hubs::negotiate).get(hubs::negotiate))
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware));

    let public_router = Router::new().without_v07_checks()
        .route("/", get(gpui_page))
        .route("/index.html", get(gpui_page))
        .route("/gpui", get(gpui_page))
        .route("/gpui.html", get(gpui_page))
        .route("/favicon.ico", get(favicon))
        .nest_service("/assets/gpui-web", ServeDir::new(content_root.join("wwwroot").join("assets").join("gpui-web")))
        .route("/api", get(swagger_redirect))
        .route("/api/index.html", get(swagger_ui))
        .route("/api/v1/swagger.json", get(api::swagger_json));

    let inner: Router<Arc<AppState>> = Router::new().without_v07_checks().merge(public_router).merge(api_router).merge(hub_router)
        .layer(middleware::from_fn(nosniff_middleware));

    let base_trim = base_path.trim_end_matches('/');
    if !base_path.is_empty() && base_trim != "" {
        let routed: Router<Arc<AppState>> = Router::new().without_v07_checks()
            .nest(base_trim, inner)
            .fallback(base_redirect)
            .layer(middleware::from_fn(nosniff_middleware));
        routed.with_state(state)
    } else {
        inner.with_state(state)
    }
}

async fn nosniff_middleware(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    resp.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    resp
}

async fn base_redirect(State(state): State<Arc<AppState>>, uri: Uri) -> Response {
    let base = {
        let s = state.settings.read().await;
        s.server.base_path.trim_end_matches('/').to_string()
    };
    if uri.path() == "/" || uri.path().is_empty() || uri.path().eq_ignore_ascii_case(&base) {
        let target = if uri.query().is_some() { format!("{base}/?{}", uri.query().unwrap()) } else { format!("{base}/") };
        let mut resp = Response::new(Body::empty());
        *resp.status_mut() = StatusCode::MOVED_PERMANENTLY;
        if let Ok(v) = HeaderValue::from_str(&target) { resp.headers_mut().insert(header::LOCATION, v); }
        return resp;
    }
    // `Router::nest` maps the nested `/` route to the prefix without a
    // trailing slash, so axum sends `/base/` to the outer fallback. Serve the
    // UI index there just like upstream's BasePath hosting.
    if uri.path() == format!("{base}/") {
        return gpui_index_response(&state).await;
    }
    (StatusCode::NOT_FOUND, "Not Found").into_response()
}

async fn auth_middleware(State(state): State<Arc<AppState>>, mut req: Request, next: Next) -> Response {
    let require = { state.settings.read().await.server.web_authentication_required };
    if !require {
        req.extensions_mut().insert(AuthUser(None));
        return next.run(req).await;
    }
    let header_val = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let Some(b64) = header_val.strip_prefix("Basic ").or_else(|| header_val.strip_prefix("basic ")) else {
        return unauthorized_response();
    };
    let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) else { return unauthorized_response(); };
    let decoded = String::from_utf8_lossy(&decoded);
    let Some((user, pass)) = decoded.split_once(':') else { return unauthorized_response(); };
    let users = { state.settings.read().await.server.users.clone() };
    if let Some(u) = users.iter().find(|u| u.username.eq_ignore_ascii_case(user) && u.password == pass) {
        req.extensions_mut().insert(AuthUser(Some(u.username.clone())));
        return next.run(req).await;
    }
    unauthorized_response()
}

fn unauthorized_response() -> Response {
    let mut resp = (StatusCode::UNAUTHORIZED, "Login required").into_response();
    resp.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"smtp4dev\""));
    resp
}

async fn swagger_redirect() -> Response {
    let mut resp = Response::new(Body::empty());
    *resp.status_mut() = StatusCode::FOUND;
    resp.headers_mut().insert(header::LOCATION, HeaderValue::from_static("/api/index.html"));
    resp
}

async fn swagger_ui(State(state): State<Arc<AppState>>) -> Response {
    let base = { state.settings.read().await.server.base_path.trim_end_matches('/').to_string() };
    let html = format!(r#"<!DOCTYPE html><html><head><meta charset="utf-8"><title>smtp4dev API</title><link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css"></head><body><div id="swagger-ui"></div><script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js"></script><script>window.onload=function(){{if(window.SwaggerUIBundle){{SwaggerUIBundle({{url:'{base}/api/v1/swagger.json',dom_id:'#swagger-ui'}});}}else{{document.getElementById('swagger-ui').innerHTML='<h2>smtp4dev API</h2><p>OpenAPI document: <a href="{base}/api/v1/swagger.json">{base}/api/v1/swagger.json</a></p>';}}}};</script></body></html>"#);
    let mut resp = Response::new(Body::from(html));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    resp
}

/// GPUI Fluent frontend compiled to WebAssembly. Both `/` and `/gpui` use the
/// same shared Rust UI and same-origin API transport.
async fn gpui_page(State(state): State<Arc<AppState>>, OriginalUri(uri): OriginalUri) -> Response {
    let base = {
        let raw = state.settings.read().await.server.base_path.clone();
        raw.trim_end_matches('/').to_string()
    };
    if !base.is_empty() && uri.path() == base {
        let target = if uri.query().is_some() { format!("{base}/?{}", uri.query().unwrap()) } else { format!("{base}/") };
        let mut resp = Response::new(Body::empty());
        *resp.status_mut() = StatusCode::MOVED_PERMANENTLY;
        if let Ok(v) = HeaderValue::from_str(&target) { resp.headers_mut().insert(header::LOCATION, v); }
        return resp;
    }
    gpui_index_response(&state).await
}

async fn gpui_index_response(state: &Arc<AppState>) -> Response {
    let base_raw = { state.settings.read().await.server.base_path.clone() };
    let base = base_raw.trim_end_matches('/');
    let base_href = format!("{base}/");
    let html = format!(r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>smtp4dev</title>
<link rel="icon" type="image/png" href="{base}/favicon.ico">
<base href="{base_href}">
<style>html,body{{margin:0;width:100%;height:100%;overflow:hidden}}</style>
</head>
<body>
<script type="module">
import init from "./assets/gpui-web/smtp4dev_gpui_web.js";
init().catch(error => {{ console.error("Could not start smtp4dev GPUI WebAssembly UI", error); }});
</script>
</body>
</html>"#);
    let mut resp = Response::new(Body::from(html));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    resp
}

async fn favicon() -> Response {
    let mut resp = Response::new(Body::from(&include_bytes!("../../../assets/logo.png")[..]));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
    resp
}
