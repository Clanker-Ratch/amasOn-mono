//! The employees' mailboxes against a real Stalwart server (ADR 0011).
//!
//! Ignored by default: it needs a disposable server whose domain and
//! environment account were set up as `infra/deploy/mail/render-plan.py` does.
//! `docs/development.md` explains how to start one with Docker.

use std::env;

use domain::mail::Folder;
use mail_service::{
    Addresses, MailFile, MailboxConfig, Mailboxes, NewMail, StalwartMailboxes, Verdict,
};

fn config() -> MailboxConfig {
    let var = |name: &str| env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let domain = var("MAIL_TEST_DOMAIN");
    MailboxConfig {
        host: var("MAIL_TEST_HOST"),
        imap_port: var("MAIL_TEST_IMAP_PORT").parse().unwrap(),
        smtp_port: var("MAIL_TEST_SMTP_PORT").parse().unwrap(),
        admin_url: var("MAIL_TEST_ADMIN_URL"),
        account: format!("{}@{domain}", var("MAIL_TEST_ACCOUNT")),
        account_password: var("MAIL_TEST_ACCOUNT_PASSWORD"),
        account_key: "test key of this environment".to_owned(),
        addresses: Addresses {
            internal_domain: "amason.com".to_owned(),
            public_domain: domain,
        },
        verifier: "mail.invalid".to_owned(),
    }
}

#[tokio::test]
#[ignore = "requires a disposable Stalwart server (see docs/development.md)"]
async fn employees_write_to_each_other_through_their_own_mailboxes() {
    let config = config();
    let domain = config.addresses.public_domain.clone();
    let boxes = StalwartMailboxes::new(config);
    // New names on every run, so the server needs no cleaning.
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let ana = format!("ana{run}@{domain}");
    let bob = format!("bob{run}@{domain}");
    for mailbox in [&ana, &bob, &ana] {
        boxes
            .ensure(mailbox)
            .await
            .expect("the mailbox is created once");
    }

    let pdf = MailFile {
        name: "offer.pdf".to_owned(),
        mime_type: "application/pdf".to_owned(),
        bytes: b"%PDF-1.4 offer".to_vec(),
    };
    let sent = boxes
        .send(
            &ana,
            NewMail {
                to: vec![bob.clone()],
                subject: "Stock check".to_owned(),
                body: "Hello".to_owned(),
                attachments: vec![pdf.clone()],
            },
        )
        .await
        .expect("the message is sent");

    let copy = boxes
        .get(&ana, sent)
        .await
        .unwrap()
        .expect("a copy in Sent");
    assert_eq!(copy.seen, None);
    assert_eq!(copy.to, std::slice::from_ref(&bob));
    assert_eq!(boxes.list(&ana, Folder::Sent).await.unwrap().len(), 1);
    assert!(boxes.list(&ana, Folder::Inbox).await.unwrap().is_empty());

    // Local delivery takes a moment.
    let mut inbox = Vec::new();
    for _ in 0..50 {
        inbox = boxes.list(&bob, Folder::Inbox).await.unwrap();
        if !inbox.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(inbox.len(), 1, "the message reaches the colleague");
    let received = &inbox[0];
    assert_eq!(received.from, ana);
    assert_eq!(received.subject, "Stock check");
    assert_eq!(received.seen, Some(false));
    assert_eq!(received.verdict, Verdict::Local);
    assert!(received.attachments.is_empty(), "lists leave the files out");

    let opened = boxes.get(&bob, received.id).await.unwrap().unwrap();
    assert_eq!(opened.body, "Hello");
    assert_eq!(opened.attachments, [pdf]);
    assert_eq!(opened.seen, Some(false), "opening does not mark it read");

    assert!(boxes.set_seen(&bob, received.id, true).await.unwrap());
    assert_eq!(
        boxes.list(&bob, Folder::Inbox).await.unwrap()[0].seen,
        Some(true)
    );
    assert!(boxes.set_seen(&bob, received.id, false).await.unwrap());
    // Sent has nothing to read, and a mailbox never opens another's messages.
    assert!(!boxes.set_seen(&ana, sent, true).await.unwrap());
    assert!(boxes.get(&ana, received.id).await.unwrap().is_none());
}

#[tokio::test]
#[ignore = "requires a disposable Stalwart server (see docs/development.md)"]
async fn a_client_password_opens_imap_until_it_is_replaced() {
    use mail_service::{ImapConfig, ImapInbox, Inbox};

    let config = config();
    let host = config.host.clone();
    let port = config.imap_port;
    let domain = config.addresses.public_domain.clone();
    let boxes = StalwartMailboxes::new(config);
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let eva = format!("eva{run}@{domain}");
    boxes.ensure(&eva).await.unwrap();

    // What a standard client does: log in over IMAP with the password.
    let login = |password: String| {
        ImapInbox::new(ImapConfig {
            host: host.clone(),
            port,
            username: eva.clone(),
            password,
            internal_domain: "amason.com".to_owned(),
            public_domain: Some(domain.clone()),
            verifier: "mail.invalid".to_owned(),
        })
    };
    let first = boxes.client_password(&eva).await.unwrap();
    assert!(login(first.password.clone()).fetch_unread().await.is_ok());

    let second = boxes.client_password(&eva).await.unwrap();
    assert_ne!(first.password, second.password);
    assert!(login(second.password).fetch_unread().await.is_ok());
    assert!(
        login(first.password).fetch_unread().await.is_err(),
        "the old password stops working"
    );
}
