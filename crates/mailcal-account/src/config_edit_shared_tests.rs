//! A server moved to another host drops the shared stores it opened, and only those.

use super::STANDARDS;
use crate::load_str;

#[test]
fn a_mail_server_on_another_host_keeps_no_shared_mailbox_the_old_one_opened() {
    let shared = "\n[[shared_mailbox]]\nhandle = \"Shared Folders/support@example.org\"\nname = \"support\"\n";
    let config = load_str(&format!("{STANDARDS}{shared}")).unwrap();
    assert_eq!(config.shape.shared_stores.len(), 1);

    let mut edit = config.endpoints();
    edit.password = Some("new".to_owned());
    let kept = config.with_endpoints(&edit).unwrap();
    assert_eq!(kept.config.shape.shared_stores, config.shape.shared_stores);

    edit.imap_host = Some("mail.example.net".to_owned());
    let moved = config.with_endpoints(&edit).unwrap();
    assert_eq!(moved.config.shape.shared_stores, []);
}

#[test]
fn a_calendar_server_on_another_host_keeps_no_shared_calendar_the_old_one_opened() {
    let shared = "\n[[shared_store]]\nhandle = \"https://dav.example.org/principals/dave/\"\nname = \"dave\"\nholds = [\"calendar\"]\n\n[[shared_store]]\nhandle = \"Shared Folders/support@example.org\"\nname = \"support\"\nholds = [\"mail\"]\n";
    let config = load_str(&format!("{STANDARDS}{shared}")).unwrap();
    assert_eq!(config.shape.shared_stores.len(), 2);

    let mut edit = config.endpoints();
    edit.caldav_url = Some("https://calendar.example.net/".to_owned());
    let moved = config.with_endpoints(&edit).unwrap();
    // The mail server stayed, and so does the mailbox it opens.
    assert_eq!(
        moved.config.shape.shared_stores,
        config.shape.shared_stores[1..]
    );
}

#[test]
fn an_address_book_server_on_another_host_keeps_no_shared_book_the_old_one_opened() {
    let cards = "\n[carddav]\nbase_url = \"https://cards.example.org/\"\nusername = \"alice@example.org\"\npassword = \"old\"\n";
    let shared = "\n[[shared_store]]\nhandle = \"https://cards.example.org/principals/dave/\"\nname = \"dave\"\nholds = [\"contacts\"]\n\n[[shared_store]]\nhandle = \"https://dav.example.org/principals/dave/\"\nname = \"dave\"\nholds = [\"calendar\"]\n";
    let config = load_str(&format!("{STANDARDS}{cards}{shared}")).unwrap();
    assert_eq!(config.shape.shared_stores.len(), 2);

    let mut edit = config.endpoints();
    edit.carddav_url = Some("https://cards.example.net/".to_owned());
    let moved = config.with_endpoints(&edit).unwrap();
    // The calendar server stayed, and so does the calendar it opens.
    assert_eq!(
        moved.config.shape.shared_stores,
        config.shape.shared_stores[1..]
    );
}
