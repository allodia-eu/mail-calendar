//! Where an IMAP account's mail rules are: a ManageSieve service (RFC 5804) on the IMAP server's
//! own host, at the port the protocol registers, unless the account stores another address.
//!
//! There is no discovery: RFC 5804's SRV lookup is not done, and a server that does not answer
//! there offers no rules. STARTTLS is the protocol's one transport, so no security setting goes
//! with it.

use crate::{ImapAccount, join_server_address, server_address_host};

/// ManageSieve's registered port.
const PORT: &str = "4190";

/// The `host:port` an IMAP account's mail rules are reached at: what it stores, or its IMAP
/// host at port 4190. The TLS name presented there is the IMAP server's.
#[must_use]
pub fn managesieve_addr(imap: &ImapAccount) -> String {
    imap.managesieve
        .clone()
        .unwrap_or_else(|| join_server_address(server_address_host(&imap.addr), PORT))
}

/// Writes the stored ManageSieve address, where there is one, into the account's `[imap]` table.
pub(crate) fn write_into(table: &mut toml::Table, imap: &ImapAccount) {
    if let Some(addr) = &imap.managesieve {
        table.insert("managesieve".into(), addr.clone().into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ConnectionSecurity;

    fn imap(addr: &str, managesieve: Option<&str>) -> ImapAccount {
        ImapAccount {
            addr: addr.to_owned(),
            server_name: "mail.example.org".to_owned(),
            username: "alice@example.org".to_owned(),
            password: None,
            security: ConnectionSecurity::ImplicitTls,
            managesieve: managesieve.map(str::to_owned),
        }
    }

    #[test]
    fn the_rules_are_on_the_imap_host_at_the_registered_port() {
        assert_eq!(
            managesieve_addr(&imap("mail.example.org:993", None)),
            "mail.example.org:4190"
        );
        assert_eq!(managesieve_addr(&imap("[::1]:993", None)), "[::1]:4190");
        assert_eq!(
            managesieve_addr(&imap("mail.example.org", None)),
            "mail.example.org:4190"
        );
    }

    #[test]
    fn a_stored_address_wins_and_is_written_back() {
        let account = imap("127.0.0.1:12993", Some("127.0.0.1:12190"));
        assert_eq!(managesieve_addr(&account), "127.0.0.1:12190");
        let mut table = toml::Table::new();
        write_into(&mut table, &account);
        assert_eq!(table["managesieve"].as_str(), Some("127.0.0.1:12190"));
        let mut none = toml::Table::new();
        write_into(&mut none, &imap("mail.example.org:993", None));
        assert_eq!(none, toml::Table::new());
    }

    #[test]
    fn a_stored_address_stays_with_the_server_it_was_stored_beside() {
        let config = crate::load_str(
            r#"
[imap]
addr = "imap.example.org:993"
server_name = "imap.example.org"
username = "alice@example.org"
password = "secret"
managesieve = "imap.example.org:14190"
"#,
        )
        .unwrap();
        let unchanged = config.with_endpoints(&config.endpoints()).unwrap();
        let toml = unchanged.config.to_toml().unwrap();
        assert!(
            toml.contains("managesieve = \"imap.example.org:14190\""),
            "{toml}"
        );

        let mut moved = config.endpoints();
        moved.imap_host = Some("mail.example.net".to_owned());
        let edited = config.with_endpoints(&moved).unwrap();
        assert_eq!(edited.config.imap.as_ref().unwrap().managesieve, None);
    }
}
