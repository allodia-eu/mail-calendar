//! Free/busy and the room listing of the reconnecting wrappers that serve a calendar: both are
//! reads, so a call is made once more on a provider connected again after a dead connection. A
//! wrapper offers them where the provider connected last does.

use engine_api::{FreeBusy, Provider, ProviderError, ProviderResult, Rooms};

/// `provider`'s free/busy, or a failure when the binding no longer offers it.
pub(crate) fn free_busy_of<P: Provider + ?Sized>(provider: &P) -> ProviderResult<&dyn FreeBusy> {
    provider
        .free_busy()
        .ok_or_else(|| ProviderError::invalid_state("the account no longer offers busy times"))
}

/// `provider`'s room listing, or a failure when the binding no longer offers it.
pub(crate) fn rooms_of<P: Provider + ?Sized>(provider: &P) -> ProviderResult<&dyn Rooms> {
    provider
        .rooms()
        .ok_or_else(|| ProviderError::invalid_state("the account no longer offers a room listing"))
}

/// Implements [`FreeBusy`] and [`Rooms`] for a wrapper whose delegate is the field `$field`
/// (something with `retrying` and `last`), forwarding both as reads.
macro_rules! forward_free_busy {
    ($wrapper:ty, $field:ident) => {
        #[async_trait::async_trait]
        impl engine_api::FreeBusy for $wrapper {
            async fn busy_times(
                &self,
                account: &engine_api::AccountId,
                query: &engine_api::FreeBusyQuery,
            ) -> engine_api::ProviderResult<engine_api::FreeBusyReport> {
                self.$field
                    .retrying(|provider| async move {
                        $crate::free_busy_forward::free_busy_of(&*provider)?
                            .busy_times(account, query)
                            .await
                    })
                    .await
            }
        }

        #[async_trait::async_trait]
        impl engine_api::Rooms for $wrapper {
            async fn list_rooms(
                &self,
                account: &engine_api::AccountId,
            ) -> engine_api::ProviderResult<engine_api::RoomList> {
                self.$field
                    .retrying(|provider| async move {
                        $crate::free_busy_forward::rooms_of(&*provider)?
                            .list_rooms(account)
                            .await
                    })
                    .await
            }
        }
    };
}

pub(crate) use forward_free_busy;

/// The accessors every such wrapper writes the same way, as `Provider` methods.
macro_rules! offer_free_busy {
    ($field:ident) => {
        /// This wrapper, where the provider connected last can ask for busy times
        /// (`free_busy_forward`).
        fn free_busy(&self) -> Option<&dyn engine_api::FreeBusy> {
            self.$field.last().free_busy().is_some().then_some(self)
        }

        /// This wrapper, where the provider connected last lists rooms (`free_busy_forward`).
        fn rooms(&self) -> Option<&dyn engine_api::Rooms> {
            self.$field.last().rooms().is_some().then_some(self)
        }
    };
}

pub(crate) use offer_free_busy;
