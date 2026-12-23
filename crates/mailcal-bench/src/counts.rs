//! The counts the core takes beside its lists, started as a host starts them and waited for as the
//! rest of a cell's work.

use std::sync::{Arc, Mutex};

use mailcal_app::App;
use tokio::task::JoinHandle;

use crate::{server::Server, store::Failure};

/// Those started that nobody has waited for yet.
#[derive(Clone, Default)]
pub(crate) struct Counts(Arc<Mutex<Vec<JoinHandle<()>>>>);

impl Counts {
    /// Has `app` take its lists' counts beside whatever built the list.
    pub(crate) fn beside(app: &Arc<App<Server>>) -> Self {
        let counts = Self::default();
        let (core, started) = (Arc::downgrade(app), counts.clone());
        app.set_list_count_runner(move || {
            if let Some(core) = core.upgrade() {
                let count = tokio::spawn(async move { core.run_list_counts().await });
                started.0.lock().expect("counts").push(count);
            }
        });
        counts
    }

    /// Waits for every count started so far, and for those they lead to.
    pub(crate) async fn taken(&self) -> Result<(), Failure> {
        loop {
            let count = self.0.lock().expect("counts").pop();
            let Some(count) = count else { return Ok(()) };
            count.await?;
        }
    }
}
