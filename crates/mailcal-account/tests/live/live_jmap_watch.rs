//! Gated live check that a JMAP account's push stream reports a delivery as it happens.
//!
//! It skips unless `STALWART_HTTP_ADDR` is set. The message is appended to the account's inbox by
//! `scripts/dev/harness.sh deliver`, which is how every push check against the harness delivers.
//!
//! ```sh
//! STALWART_HTTP_ADDR=127.0.0.1:28080 STALWART_IMAP_ADDR=127.0.0.1:12993 \
//!   cargo test -p mailcal-account --test live -- live_jmap_watch:: --nocapture
//! ```

use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use engine_provider::WatchEvent;
use mailcal_account::{JmapAccountConfig, Secret, connect_jmap_watcher};

/// How long a delivery may take to reach the stream.
const WITHIN: Duration = Duration::from_secs(15);

#[tokio::test]
async fn a_delivery_to_the_inbox_wakes_the_watch_within_seconds() {
    let Ok(addr) = std::env::var("STALWART_HTTP_ADDR") else {
        eprintln!("skipping jmap watch live test: STALWART_HTTP_ADDR unset");
        return;
    };
    let config = JmapAccountConfig {
        email: "alice@test.local".to_owned(),
        base_url: format!("http://{addr}"),
        password: Some(Secret::new("harness-alice-pw".to_owned())),
        token: None,
        oauth: None,
        shape: mailcal_account::AccountShape::default(),
    };
    let mut watch = connect_jmap_watcher(&config, None, None)
        .await
        .expect("open the event stream");

    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/dev/harness.sh");
    let delivered = Instant::now();
    let status = Command::new(script)
        .args(["deliver", "--subject", "JMAP push check"])
        .status()
        .expect("run harness.sh deliver");
    assert!(status.success(), "the delivery failed: {status}");

    let woken = tokio::time::timeout(WITHIN, async {
        loop {
            if let WatchEvent::Changed = watch.next().await.expect("the stream stays open") {
                return;
            }
        }
    })
    .await;
    assert!(woken.is_ok(), "no change within {WITHIN:?} of the delivery");
    eprintln!(
        "the watch reported the delivery after {:?}",
        delivered.elapsed()
    );
}
