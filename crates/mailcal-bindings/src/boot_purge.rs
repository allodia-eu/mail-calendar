//! The purge, at boot, of what the store holds for accounts the app no longer lists.

use std::sync::Arc;

use engine_api::Provider;
use mailcal_app::App;

use crate::runtime::FfiRuntime;

/// Purges what the store holds for accounts this launch does not list, off the boot path.
///
/// Only in the interactive core (`live`): a background worker reads its account list once, and
/// could purge an account the foreground added since. Skipped when a stored config could not be
/// read (`every_config_read` is false): that account has no id to keep.
pub(crate) fn forget_unlisted_accounts(
    runtime: &FfiRuntime,
    app: &Arc<App<Box<dyn Provider>>>,
    live: bool,
    every_config_read: bool,
) {
    if live && every_config_read {
        let app = Arc::clone(app);
        runtime.spawn(async move { app.forget_unlisted_accounts().await });
    }
}
