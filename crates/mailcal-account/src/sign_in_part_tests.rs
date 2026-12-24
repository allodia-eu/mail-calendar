//! Which changes of an account's document are of its sign-in.

use engine_api::Affiliation;

use super::sign_in_part;
use crate::AccountShape;

/// Every key an [`AccountShape`] writes.
const CHOSEN: &str = r#"
id = "alice@example.org@imap.example.org"
capabilities = ["mail"]

[links]
calendar = "alice@dav:cloud.example.org"
contacts = "alice@dav:cloud.example.org"
mail = "bob@example.org@imap.example.org"

[[shared_store]]
handle = "f"
name = "support@example.org"
address = "support@example.org"
holds = ["mail"]
"#;
const PASSWORD: &str =
    "[imap]\naddr = \"imap.example.org:993\"\nusername = \"a\"\npassword = \"one\"\n";
const GRANT: &str = "client_id = \"c\"\nrefresh_token = \"one\"\nscopes = [\"mail\"]\n";

/// Fails for a key the shape writes that [`sign_in_part`] does not know.
#[test]
fn nothing_an_account_is_used_for_is_part_of_its_sign_in() {
    let mut root = toml::Table::new();
    let shape = AccountShape::read(CHOSEN).unwrap();
    assert!(shape.id.is_some() && shape.capabilities.is_some() && !shape.links.is_empty());
    assert_eq!(shape.shared_stores.len(), 1);
    shape.write_into(&mut root);
    assert_eq!(sign_in_part(&root.to_string()).as_deref(), Some(""));

    let changed = format!("{CHOSEN}\n{PASSWORD}");
    assert_eq!(sign_in_part(&changed), sign_in_part(PASSWORD));
    let older = format!("[[shared_mailbox]]\nhandle = \"f\"\nname = \"s\"\n{PASSWORD}");
    assert_eq!(sign_in_part(&older), sign_in_part(PASSWORD));
}

#[test]
fn a_password_a_token_and_a_server_are_part_of_it() {
    let grants = [
        "microsoft",
        "google",
        "oauth",
        "jmap.oauth",
        "zoom",
        "allodia",
    ];
    let mut documents: Vec<String> = grants
        .iter()
        .map(|table| format!("[{table}]\n{GRANT}"))
        .collect();
    documents.push(PASSWORD.to_owned());
    for document in documents {
        let renewed = document.replace("\"one\"", "\"two\"");
        assert_ne!(renewed, document);
        assert_ne!(
            sign_in_part(&renewed),
            sign_in_part(&document),
            "{document}"
        );
    }
    assert_ne!(
        sign_in_part(PASSWORD),
        sign_in_part(&PASSWORD.replace("993", "994"))
    );
}

/// Written by the configs themselves, so a key that is renamed there is missed here.
#[test]
fn what_a_provider_answered_is_not_part_of_it() {
    let microsoft = |text: &str| {
        let mut config = crate::load_microsoft_str(text).unwrap();
        config.granted_scopes = Some(vec!["mail".to_owned()]);
        config.affiliation = Some(Affiliation::Personal);
        config.to_toml().unwrap()
    };
    let google = |text: &str| {
        let mut config = crate::load_google_str(text).unwrap();
        config.granted_scopes = Some(vec!["mail".to_owned()]);
        config.affiliation = Some(Affiliation::Personal);
        config.to_toml().unwrap()
    };
    for table in ["microsoft", "google"] {
        let stored = format!(
            "[{table}]\nemail = \"a@example.org\"\nredirect_uri = \"r\"\ntenant = \"t\"\n{GRANT}"
        );
        let known = match table {
            "microsoft" => microsoft(&stored),
            _ => google(&stored),
        };
        assert!(known.contains("affiliation") && known.contains("granted_scopes"));
        let known: toml::Table = toml::from_str(&sign_in_part(&known).unwrap()).unwrap();
        let known = known[table].as_table().unwrap();
        assert!(!known.contains_key("affiliation") && !known.contains_key("granted_scopes"));
        assert_eq!(known["refresh_token"].as_str(), Some("one"));
    }
}

#[test]
fn a_document_that_is_not_toml_has_none() {
    assert_eq!(sign_in_part("not = = toml"), None);
}
