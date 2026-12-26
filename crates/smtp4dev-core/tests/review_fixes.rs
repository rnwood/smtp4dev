use chrono::{Duration as ChronoDuration, TimeZone, Utc};
use smtp4dev_core::db::{Database, MessageQuery, NewMessage, SessionDb};
use smtp4dev_core::mime;
use smtp4dev_core::model::ServerDto;
use smtp4dev_core::relay::{
    build_outgoing_eml, parse_outgoing_address, parse_outgoing_addresses, sanitize_header_value,
    validate_envelope_address, OutgoingAttachment, OutgoingMessage,
};
use uuid::Uuid;

#[test]
fn addresses_with_commas_are_preserved_and_injection_is_rejected() {
    let parsed = parse_outgoing_addresses("\"Doe, Jane\" <jane@example.com>, bob@example.com").unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].address, "jane@example.com");
    assert_eq!(parsed[0].formatted, "\"Doe, Jane\" <jane@example.com>");
    assert_eq!(parsed[1].address, "bob@example.com");
    assert_eq!(parsed[1].formatted, "bob@example.com");

    assert!(parse_outgoing_address("a@example.com\r\nBcc: evil@example.com").is_err());
    assert!(parse_outgoing_addresses("a@example.com\n, b@example.com").is_err());
    assert!(parse_outgoing_address("two@example.com, three@example.com").is_err());
    assert!(validate_envelope_address("a@example.com\r\nRCPT TO:<x@example.com>").is_err());
    assert!(validate_envelope_address("not an address").is_err());
    assert!(validate_envelope_address("").is_err());
}

#[test]
fn outgoing_message_sanitizes_headers_and_attachment_metadata() {
    let msg = OutgoingMessage {
        from: "Me\r\nX-Evil: injected <me@example.com>".into(),
        to: vec!["You\r\nBcc: victim@example.com <you@example.com>".into()],
        cc: vec!["cc@example.com".into()],
        subject: "Hello\r\nBcc: hidden@example.com".into(),
        body_html: "<p>body</p>".into(),
        attachments: vec![OutgoingAttachment {
            file_name: "evil\"\r\nX-Injected: yes.txt".into(),
            content_type: "text/plain\r\nX-Injected: yes".into(),
            data: b"payload".to_vec(),
        }],
        headers: vec![
            ("X-Good".into(), "value\r\nX-Injected: yes".into()),
            ("Bad\r\nName".into(), "value".into()),
            (":".into(), "ignored".into()),
        ],
    };
    let raw = String::from_utf8(build_outgoing_eml(&msg, "host\r\nX-Evil: yes")).unwrap();
    assert!(!raw.contains("\r\nBcc:"));
    assert!(!raw.contains("\r\nX-Injected:"));
    assert!(!raw.contains("\r\nX-Evil:"));
    assert!(raw.contains("Subject: Hello  Bcc: hidden@example.com\r\n"));
    assert!(raw.contains("From: Me  X-Evil: injected <me@example.com>\r\n"));
    assert!(raw.contains("To: You  Bcc: victim@example.com <you@example.com>\r\n"));
    assert!(raw.contains("X-Good: value  X-Injected: yes\r\n"));
    assert!(!raw.contains("\r\nBad Name:"));
    assert!(raw.contains("filename=\"evil\\\"  X-Injected: yes.txt\""));
    assert!(raw.contains("Content-Type: text/plain  X-Injected: yes; name="));
    assert_eq!(sanitize_header_value(" a\r\nb\0c "), "a  b c");
}

#[test]
fn absent_content_disposition_with_filename_is_treated_as_attachment() {
    let raw = concat!(
        "From: sender@example.com\r\n",
        "To: \"Doe, John\" <john@example.com>, \"Smith, Jane\" <jane@example.com>\r\n",
        "Subject: Attachment without disposition\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/mixed; boundary=\"b\"\r\n",
        "\r\n",
        "--b\r\n",
        "Content-Type: text/plain\r\n",
        "\r\n",
        "hello\r\n",
        "--b\r\n",
        "Content-Type: application/pdf; name=\"report.pdf\"\r\n",
        "Content-Transfer-Encoding: base64\r\n",
        "\r\n",
        "JVBERi0=\r\n",
        "--b--\r\n"
    );
    let db = smtp4dev_core::db::MessageDb {
        id: Uuid::new_v4(),
        to: Some("john@example.com, jane@example.com".into()),
        data: raw.as_bytes().to_vec(),
        ..Default::default()
    };
    let dto = mime::build_message_dto(&db);
    assert_eq!(
        dto.to,
        vec![
            "\"Doe, John\" <john@example.com>".to_string(),
            "\"Smith, Jane\" <jane@example.com>".to_string()
        ]
    );
    let root = &dto.parts[0];
    let attachment = root
        .child_parts
        .iter()
        .find(|p| p.name.contains("report.pdf"))
        .expect("attachment part present");
    assert!(attachment.is_attachment);
    assert!(root
        .attachments
        .iter()
        .any(|a| a.file_name.as_deref() == Some("report.pdf")));
    assert!(root
        .warnings
        .iter()
        .any(|w| w.details.contains("should have \"Content-Disposition: attachment\"")));
    let text = root
        .child_parts
        .iter()
        .find(|p| p.name.contains("text/plain"))
        .expect("text part present");
    assert!(!text.is_attachment);

    let converted = mime::convert_message(
        raw.as_bytes(),
        Some("sender@example.com"),
        &["john@example.com".into(), "jane@example.com".into()],
        &["john@example.com".into(), "jane@example.com".into()],
        false,
        false,
        false,
        Utc::now(),
    )
    .unwrap();
    assert_eq!(converted.attachment_count, 1);
}

fn insert_message(
    db: &Database,
    mailbox: &str,
    folder: &str,
    subject: &str,
    received: chrono::DateTime<Utc>,
    unread: bool,
) -> Uuid {
    let mb = db.ensure_mailbox_and_folders(mailbox).unwrap();
    let folder_id = mb
        .folders
        .iter()
        .find(|f| f.name.as_deref() == Some(folder))
        .unwrap()
        .id;
    db.insert_message(
        NewMessage {
            id: Uuid::new_v4(),
            from: Some("from@example.com".into()),
            to: "to@example.com".into(),
            delivered_to: "to@example.com".into(),
            received_date: received,
            subject: Some(subject.into()),
            data: format!("From: from@example.com\r\nTo: to@example.com\r\nSubject: {subject}\r\n\r\nbody").into_bytes(),
            mailbox_id: mb.id,
            mailbox_folder_id: Some(folder_id),
            is_unread: unread,
            analysis_status: Some("complete".into()),
            ..Default::default()
        },
        0,
    )
    .unwrap()
    .id
}

#[test]
fn summary_and_new_message_queries_omit_raw_eml_data() {
    let db = Database::open(None, true).unwrap();
    let base = Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
    let m1 = insert_message(&db, "Default", "INBOX", "one", base, true);
    let m2 = insert_message(&db, "Default", "INBOX", "two", base + ChronoDuration::seconds(1), true);
    let m3 = insert_message(&db, "Default", "INBOX", "three", base + ChronoDuration::seconds(2), false);
    let m4 = insert_message(&db, "Default", "Sent", "sent", base + ChronoDuration::seconds(3), true);

    let (rows, count) = db
        .query_messages(&MessageQuery {
            mailbox_name: "Default".into(),
            folder_name: "INBOX".into(),
            search_terms: None,
            sort_column: "receivedDate".into(),
            sort_descending: true,
            page: 1,
            page_size: 10,
        })
        .unwrap();
    assert_eq!(count, 3);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|m| m.data.is_empty()), "summary query must not load EML blobs");
    assert_eq!(rows[0].id, m3);

    let newer = db.new_messages("Default", Some(m2), 10).unwrap();
    assert_eq!(newer.iter().map(|m| m.id).collect::<Vec<_>>(), vec![m3]);
    assert!(newer[0].data.is_empty());

    let after_first = db.new_messages("Default", Some(m1), 10).unwrap();
    assert_eq!(after_first.iter().map(|m| m.id).collect::<Vec<_>>(), vec![m3, m2]);
    assert!(after_first.iter().all(|m| m.data.is_empty()));

    let latest_two = db.new_messages("Default", None, 2).unwrap();
    assert_eq!(latest_two.len(), 2);
    assert_eq!(latest_two[0].id, m3);
    assert_eq!(latest_two[1].id, m2);
    assert!(!latest_two.iter().any(|m| m.id == m4));
    assert!(db.new_messages("Default", Some(m2), 0).unwrap().is_empty());
}

#[test]
fn mailbox_cleanup_removes_stale_mailboxes_and_their_messages() {
    let db = Database::open(None, true).unwrap();
    let base = Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
    insert_message(&db, "Default", "INBOX", "keep", base, true);
    insert_message(&db, "Extra", "INBOX", "remove", base, true);
    assert_eq!(db.mailboxes().unwrap().len(), 2);

    let deleted = db.delete_mailboxes_not_named(&["Default".into()]).unwrap();
    assert_eq!(deleted, vec!["Extra".to_string()]);
    let names: Vec<String> = db.mailboxes().unwrap().into_iter().map(|m| m.name).collect();
    assert_eq!(names, vec!["Default".to_string()]);
    let (extra_rows, extra_count) = db
        .query_messages(&MessageQuery {
            mailbox_name: "Extra".into(),
            folder_name: "INBOX".into(),
            search_terms: None,
            sort_column: "receivedDate".into(),
            sort_descending: true,
            page: 1,
            page_size: 10,
        })
        .unwrap();
    assert_eq!(extra_count, 0);
    assert!(extra_rows.is_empty());
}

#[test]
fn trimming_sessions_keeps_active_sessions_and_newest_ended() {
    let db = Database::open(None, true).unwrap();
    let base = Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
    let active = SessionDb {
        id: Uuid::new_v4(),
        start_date: base,
        end_date: None,
        number_of_messages: 0,
        ..Default::default()
    };
    for i in 0..4 {
        let ended = SessionDb {
            id: Uuid::new_v4(),
            start_date: base + ChronoDuration::minutes(i),
            end_date: Some(base + ChronoDuration::minutes(i) + ChronoDuration::seconds(30)),
            number_of_messages: 1,
            ..Default::default()
        };
        db.insert_session(&ended, 0).unwrap();
    }
    db.insert_session(&active, 0).unwrap();
    db.trim_sessions(2).unwrap();
    let (sessions, count) = db.sessions(1, 100).unwrap();
    assert_eq!(count, 3);
    assert!(sessions.iter().any(|s| s.id == active.id));
    let ended_ids: Vec<Uuid> = sessions.iter().filter(|s| s.end_date.is_some()).map(|s| s.id).collect();
    assert_eq!(ended_ids.len(), 2);
    for session in &sessions {
        if session.id != active.id {
            assert!(session.end_date.is_some());
            assert!(session.start_date >= base + ChronoDuration::minutes(2));
        }
    }
}

#[test]
fn self_signed_pfx_round_trips_certificate_and_key() {
    let certified = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert_der = certified.cert.der().as_ref();
    let key_der = certified.signing_key.serialize_der();
    let pfx = smtp4dev_core::certstore::write_pfx(cert_der, &key_der).unwrap();
    assert!(!pfx.is_empty());
    let loaded = smtp4dev_core::certstore::load_pfx(&pfx, "").unwrap();
    assert_eq!(loaded.certs.len(), 1);
    assert_eq!(loaded.certs[0].as_ref(), cert_der);
    assert!(!loaded.key.secret_der().is_empty());
}

#[test]
fn partial_server_dto_deserializes_with_defaults() {
    let dto: ServerDto = serde_json::from_str(r#"{"hostName":"partial-host"}"#).unwrap();
    assert_eq!(dto.host_name, "partial-host");
    assert_eq!(dto.port, 0);
    assert!(!dto.is_running);
    assert!(dto.locked_settings.is_empty());
    let empty: ServerDto = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, ServerDto::default());
}
