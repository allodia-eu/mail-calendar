//! What a data directory remembers of the documents stored in it.

use super::*;
use crate::credential_store::{
    StoredCredential, config_from_credential_record, credential_record_from_config,
};

#[test]
fn a_document_nobody_here_stored_is_used_as_it_is() {
    let documents = Documents::default();
    documents.read("a", "one");
    assert_eq!(documents.newest("one").as_deref(), Some("one"));
    assert_eq!(documents.newest("other").as_deref(), Some("other"));
}

#[test]
fn an_older_document_gives_the_last_one_until_the_host_hands_that_in() {
    let documents = Documents::default();
    documents.read("a", "one");
    documents.stored("a", "two");
    documents.stored("a", "three");
    for older in ["one", "two", "one"] {
        assert_eq!(documents.newest(older).as_deref(), Some("three"));
        documents.read("a", older);
    }

    documents.read("a", "three");

    let accounts = documents.accounts();
    assert!(accounts["a"].latest.is_none(), "the text is still held");
}

#[test]
fn an_erased_account_stays_erased_until_it_is_stored_again() {
    let documents = Documents::default();
    documents.read("a", "one");
    documents.erased("a");
    assert_eq!(documents.newest("one"), None);

    documents.stored("a", "one");
    assert_eq!(documents.newest("one").as_deref(), Some("one"));
}

/// A host that keeps records gives back the document it was handed, written out anew.
#[test]
fn a_document_is_recognised_however_it_is_written_out() {
    let (stored, read) = (
        "[a]\nx = 1\nscopes = [\"one\", \"two\"]\n[b]\ny = 'z'\n",
        "# read\nb.y = \"z\"\n[a]\nscopes = [\n  \"one\",\n  \"two\",\n]\nx = 1\n",
    );
    let documents = Documents::default();
    documents.read("a", "[a]\nx = 0\n");
    documents.stored("a", stored);

    assert!(!documents.read("a", read), "it was taken for another's");
    assert!(
        documents.accounts()["a"].latest.is_none(),
        "the text is still held"
    );
    assert_ne!(
        documents.hash("[a]\nx = 1\n"),
        documents.hash("[a]\nx = 2\n")
    );
    assert_ne!(
        documents.hash("not = = toml"),
        documents.hash("nor = = this")
    );
}

/// Windows keeps an account in slots as a record, which has the grant's token apart from the
/// rest.
#[test]
fn a_document_kept_as_a_record_is_recognised() {
    let grant = "refresh_token = \"t1\"\nscopes = [\"mail\"]\nclient_id = \"c\"\n";
    for (rest, table) in [
        ("", "microsoft"),
        ("capabilities = [\"mail\"]\n", "google"),
        ("", "zoom"),
        ("", "allodia"),
        ("[imap]\nusername = \"a\"\n", "oauth"),
        ("[jmap]\nemail = \"a@example.org\"\n", "jmap.oauth"),
    ] {
        let stored = format!("{rest}[{table}]\n{grant}");
        let record = credential_record_from_config(stored.clone(), None).expect("a record");
        let StoredCredential::Config { config_toml } = config_from_credential_record(record) else {
            panic!("[{table}] did not come back");
        };
        let documents = Documents::default();
        documents.stored("a", &stored);
        assert!(!documents.read("a", &config_toml), "[{table}] is another's");
    }
}

/// Another process of the same user stored it after the last one stored here.
#[test]
fn a_document_never_seen_here_is_the_newest() {
    let documents = Documents::default();
    documents.read("a", "one");
    documents.stored("a", "two");
    documents.refuse("a", false);
    for _ in 0..2 {
        let theirs = documents.newest("somebody else's");
        assert_eq!(theirs.as_deref(), Some("somebody else's"));
        if documents.read("a", "somebody else's") {
            documents.overtaken("a", "somebody else's");
        }
    }
    assert_eq!(
        documents.every_refused(Offer::Everything),
        Vec::<String>::new()
    );
}

/// Somebody else stored it, and another core has the account already, so its last document stays.
#[test]
fn what_the_store_has_is_not_known_once_somebody_else_stored_there() {
    let documents = Documents::default();
    documents.read("a", "[imap]\npassword = \"one\"\n");
    documents.supersede("a", "[imap]\npassword = \"two\"\n");
    documents.refuse("a", true);
    documents.read("a", "[imap]\npassword = \"theirs\"\n");

    documents.supersede("a", "[imap]\npassword = \"one\"\n");
    assert!(!documents.is_undone("a"), "theirs would stay stored");
}
