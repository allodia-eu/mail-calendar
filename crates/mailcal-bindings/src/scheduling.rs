//! The scheduling assistant on [`MailcalApp`] (`docs/scheduling-assistant.md`): what an
//! `Intent::Scheduling` does, and the pulls that read its snapshot and the account's rooms from
//! memory. Whatever reaches the network runs on the runtime, never on the caller's thread, and so
//! does the debounce timer.

use std::sync::Arc;

use crate::MailcalApp;

mod convert;
mod intent;
mod records;

pub use intent::SchedulingIntent;
pub use records::*;

impl MailcalApp {
    /// Handles an `Intent::Scheduling`. Returns at once.
    pub(crate) fn dispatch_scheduling(&self, intent: SchedulingIntent) {
        if self.app.scheduling_intent(intent.into()) {
            let app = Arc::clone(&self.app);
            self.runtime
                .spawn(async move { app.run_scheduling().await });
        }
    }

    /// Lets the core start the ask it queues itself when the debounce ends, and wake itself after
    /// the delay, both on the runtime. Each holds the core weakly and the runtime by its handle,
    /// never this object, whose last handle must not be dropped on a thread of that runtime.
    pub(crate) fn install_scheduling(&self) {
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app.set_scheduling_runner(move || {
            if let Some(core) = core.upgrade() {
                runtime.spawn(async move { core.run_scheduling().await });
            }
        });
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app.set_scheduling_timer(move |after, generation| {
            let core = core.clone();
            runtime.spawn(async move {
                tokio::time::sleep(after).await;
                if let Some(core) = core.upgrade() {
                    core.scheduling_timer_fired(generation);
                }
            });
        });
    }
}

#[uniffi::export]
impl MailcalApp {
    /// The scheduling assistant as the open event editor shows it, or `None` while no editor is
    /// open or it has not yet sent what time it holds (pulled after `Surface::Scheduling`). Read
    /// from memory, so a UI thread may ask it.
    pub fn scheduling_snapshot(&self) -> Option<SchedulingSnapshot> {
        self.app.scheduling_grid().map(convert::snapshot)
    }

    /// The rooms of the editor's account, once `SchedulingIntent::ListRooms` was sent (pulled
    /// after `Surface::Scheduling`). Read from memory.
    pub fn scheduling_rooms(&self) -> SchedulingRooms {
        convert::rooms(self.app.scheduling_rooms())
    }
}

#[cfg(test)]
mod tests;
