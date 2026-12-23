//! Runs the mail list's counts beside whatever built the list (`docs/folder-pane.md`, rule 36).

use std::sync::Arc;

use engine_api::Provider;
use mailcal_app::App;

use crate::runtime::FfiRuntime;

/// Lets `app` take the counts its list is owed on `runtime`. Call it before the first list is
/// built, or that one waits for its count. It holds the core weakly and the runtime by its
/// handle, as [`install_labels_runner`](crate::MailcalApp::install_labels_runner) does and why.
pub(crate) fn install_runner(app: &Arc<App<Box<dyn Provider>>>, runtime: &FfiRuntime) {
    let core = Arc::downgrade(app);
    let runtime = runtime.handle().clone();
    app.set_list_count_runner(move || {
        if let Some(core) = core.upgrade() {
            runtime.spawn(async move { core.run_list_counts().await });
        }
    });
}
