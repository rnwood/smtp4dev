//! Regression tests for the PR #2199 server-side HTML checks running in Boa.
use smtp4dev_core::analysis::HtmlChecksService;

const RECOMMENDED: &str = r#"{ "$schema": "https://html-validate.org/schemas/config.json", "extends": [ "html-validate:recommended" ]}"#;

#[tokio::test]
async fn html_validation_reports_real_warnings_for_invalid_markup() {
    let svc = HtmlChecksService;
    let html = "<html><body><p><div>bad</div></p><img src=\"x\" foo=\"bar\"></body></html>";
    let value = svc.validate_html(html, RECOMMENDED).await.expect("html validation must not fail inside the JS engine");
    let messages = value.as_array().expect("validation returns an array of messages");
    assert!(!messages.is_empty(), "invalid markup must produce validation warnings, got {value}");
    assert!(messages.iter().any(|m| m.get("ruleId").and_then(|v| v.as_str()).is_some()), "warnings carry ruleId: {value}");
}

#[tokio::test]
async fn html_validation_accepts_well_formed_markup() {
    let svc = HtmlChecksService;
    let html = "<!DOCTYPE html><html lang=\"en\"><head><title>Hi</title></head><body><p>Hello</p></body></html>";
    let value = svc.validate_html(html, RECOMMENDED).await.expect("html validation must run");
    let messages = value.as_array().cloned().unwrap_or_default();
    assert!(messages.is_empty(), "well-formed document should have no warnings, got {value}");
}

#[tokio::test]
async fn html_compatibility_reports_email_client_warnings() {
    let svc = HtmlChecksService;
    let html = "<html><body><h1>Hello</h1><p>Hi</p></body></html>";
    let warnings = svc.check_compatibility(html).await.expect("compatibility check must run");
    assert!(!warnings.is_empty(), "caniemail data should report at least one compatibility warning");
    assert!(warnings.iter().any(|w| w.feature.contains("body") || !w.message.is_empty()));
}

#[tokio::test]
async fn disabled_empty_config_returns_no_validation_warnings() {
    let svc = HtmlChecksService;
    let value = svc.validate_html("<html><body><img foo=\"bar\"></body></html>", "{}").await.expect("empty config must work");
    assert_eq!(value, serde_json::json!([]));
}
