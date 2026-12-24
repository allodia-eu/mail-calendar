//! The one way a reconnecting mail wrapper streams a pass, whichever provider it wraps.
//!
//! Each chunk is handed on the moment the delegate yields it, because the sync commits per chunk:
//! a chunk held back until the pass ends is lost with the pass when a later page fails, and on a
//! provider that refuses partway (Gmail's per-minute quota) that is every pass.

use std::{future::Future, sync::Arc};

use engine_core::{
    ids::{AccountId, ProviderKey},
    sync::{MailboxWindows, SyncState, Widening},
};
use engine_provider::{EmailStream, PassMode, Provider, ProviderResult};
use futures::StreamExt;

/// Streams one pass from the delegate `delegate` hands out, forwarding each chunk as it arrives.
/// `delegate` answers what it was built on beside it, which `invalidate` is handed back, so a
/// failure drops only the connection it met.
///
/// A failure on a dead connection ([`should_reconnect`](crate::shared_client::should_reconnect):
/// a socket that died while the machine slept) drops the delegate through `invalidate` and runs the
/// pass again, once, on a fresh one. Any other failure, or a second drop, ends the pass with what
/// was already passed on committed, and a second drop still drops the delegate, so the next call
/// dials afresh.
///
/// The second attempt goes on from the last cursor passed on, which the sync has stored, and from
/// `cursor` where none was. Begun again from `cursor`, it would store its own first checkpoint
/// over a later one: an IMAP backfill's says from when the server is to name what was expunged,
/// so a message stored by the first attempt and expunged before the second would never be named.
///
/// The keys a listing ([`PassMode::Reconcile`]) saw are held back and passed on with its last
/// chunk, those of the attempt that ended alone. The sync adds up the keys of a pass's chunks and
/// removes every message they do not name, so a message that only the first attempt saw, destroyed
/// since, would be kept for good: no later pass reports it. Nothing is lost by dropping the first
/// attempt's keys: a listing passes on no cursor before its last chunk, so the second attempt
/// lists from the top. It lists even where the server, which could not say what changed since
/// `cursor`, now can: a delta after a listing is not passed on, and the pass is asked anew without
/// a cursor.
///
/// An IMAP backfill names its keys on its last chunk alone, and one that goes on from a checkpoint
/// names none: it removes nothing itself. Its cursor says so, and what was expunged before the
/// backfill began, from a folder already stored, is left to the engine's next pass, which
/// reconciles.
///
/// The total passed on is the largest any attempt gave, since an attempt that goes on from a
/// checkpoint counts only the messages it has left, and the sync counts the whole pass.
///
/// A delta that passes on no cursor before its last chunk is read again from `cursor`, and the
/// messages passed on already are written again. ⚠️ One destroyed between the two attempts may
/// stay: a server may leave out a message both created and destroyed since the cursor (JMAP's
/// may, RFC 8620 §5.2), and nothing else names it.
pub(crate) fn redialling_stream<'a, P, G, D, F>(
    delegate: D,
    invalidate: impl Fn(G) + Send + 'a,
    account: &AccountId,
    cursor: Option<&SyncState>,
    window: MailboxWindows,
    fetch_batch: usize,
    chunk_size: usize,
) -> EmailStream<'a>
where
    P: Provider + ?Sized + 'a,
    D: Fn() -> F + Send + 'a,
    G: Copy + Send + 'a,
    F: Future<Output = ProviderResult<(G, Arc<P>)>> + Send + 'a,
{
    let asked = Asked::Pass {
        cursor: cursor.cloned(),
        window,
    };
    redialling(
        delegate,
        invalidate,
        account,
        asked,
        fetch_batch,
        chunk_size,
    )
}

/// Streams what `widening` adds, as [`redialling_stream`] streams a pass: for an adapter that lists
/// the older mail alone ([`Capabilities::widens_mail_by_band`]).
///
/// That mail is only added, and the folder's own cursor stays where it was, so the next pass names
/// a message of it that was destroyed between the two attempts. The second attempt goes on from
/// the last cursor passed on, asked as a widening that resumes: without that the adapter ignores
/// the position in the cursor and starts over. It may resume, since nothing read the folder under
/// a narrower window in between. With no cursor passed on, it is the same widening again.
///
/// [`Capabilities::widens_mail_by_band`]: engine_provider::Capabilities::widens_mail_by_band
pub(crate) fn redialling_widening<'a, P, G, D, F>(
    delegate: D,
    invalidate: impl Fn(G) + Send + 'a,
    account: &AccountId,
    cursor: &SyncState,
    widening: &Widening,
    fetch_batch: usize,
    chunk_size: usize,
) -> EmailStream<'a>
where
    P: Provider + ?Sized + 'a,
    D: Fn() -> F + Send + 'a,
    G: Copy + Send + 'a,
    F: Future<Output = ProviderResult<(G, Arc<P>)>> + Send + 'a,
{
    let asked = Asked::Widening {
        cursor: cursor.clone(),
        widening: widening.clone(),
    };
    redialling(
        delegate,
        invalidate,
        account,
        asked,
        fetch_batch,
        chunk_size,
    )
}

/// What an attempt asks the delegate for.
#[derive(Clone)]
enum Asked {
    Pass {
        cursor: Option<SyncState>,
        window: MailboxWindows,
    },
    Widening {
        cursor: SyncState,
        widening: Widening,
    },
}

impl Asked {
    fn of<'a, P: Provider + ?Sized>(
        &'a self,
        provider: &'a P,
        account: &'a AccountId,
        fetch_batch: usize,
        chunk_size: usize,
    ) -> EmailStream<'a> {
        match self {
            Self::Pass { cursor, window } => {
                let (cursor, window) = (cursor.as_ref(), window.clone());
                provider.stream_email(account, cursor, window, fetch_batch, chunk_size)
            }
            Self::Widening { cursor, widening } => {
                provider.widen_email(account, cursor, widening, fetch_batch, chunk_size)
            }
        }
    }

    /// The same from `reached`, a cursor this read passed on.
    fn from(self, reached: SyncState) -> Self {
        match self {
            Self::Pass { window, .. } => Self::Pass {
                cursor: Some(reached),
                window,
            },
            Self::Widening { widening, .. } => Self::Widening {
                cursor: reached,
                widening: widening.resuming(),
            },
        }
    }

    /// The same pass with no cursor, where it was asked from one.
    fn anew(&self) -> Option<Self> {
        match self {
            Self::Pass {
                cursor: Some(_),
                window,
            } => Some(Self::Pass {
                cursor: None,
                window: window.clone(),
            }),
            Self::Pass { cursor: None, .. } | Self::Widening { .. } => None,
        }
    }
}

fn redialling<'a, P, G, D, F>(
    delegate: D,
    invalidate: impl Fn(G) + Send + 'a,
    account: &AccountId,
    asked: Asked,
    fetch_batch: usize,
    chunk_size: usize,
) -> EmailStream<'a>
where
    P: Provider + ?Sized + 'a,
    D: Fn() -> F + Send + 'a,
    G: Copy + Send + 'a,
    F: Future<Output = ProviderResult<(G, Arc<P>)>> + Send + 'a,
{
    let account = account.clone();
    let mut next = asked;
    Box::pin(async_stream::try_stream! {
        let mut retried = false;
        let mut listing = false;
        let mut total: Option<usize> = None;
        'attempt: loop {
            let (built_on, provider) = delegate().await?;
            let asked = next.clone();
            let mut present: Vec<ProviderKey> = Vec::new();
            let mut stream = asked.of(provider.as_ref(), &account, fetch_batch, chunk_size);
            while let Some(chunk) = stream.next().await {
                match chunk {
                    Ok(mut chunk) => {
                        if retried
                            && listing
                            && chunk.mode == PassMode::Additive
                            && let Some(anew) = asked.anew()
                        {
                            next = anew;
                            continue 'attempt;
                        }
                        listing = chunk.mode == PassMode::Reconcile && chunk.advance_to.is_none();
                        total = total.max(chunk.total);
                        chunk.total = total;
                        if chunk.mode == PassMode::Reconcile {
                            present.append(&mut chunk.present);
                        }
                        if chunk.is_reconcile_final() {
                            chunk.present = std::mem::take(&mut present);
                        }
                        if let Some(reached) = &chunk.advance_to {
                            next = asked.clone().from(reached.clone());
                        }
                        yield chunk;
                    }
                    Err(err) if crate::shared_client::should_reconnect(&err) => {
                        invalidate(built_on);
                        if retried {
                            Err(err)?;
                        }
                        retried = true;
                        continue 'attempt;
                    }
                    Err(err) => Err(err)?,
                }
            }
            break;
        }
    })
}

#[cfg(test)]
#[path = "stream_redial_synced.rs"]
mod synced;

#[cfg(test)]
#[path = "stream_redial_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stream_redial_listing_tests.rs"]
mod listing_tests;

#[cfg(test)]
#[path = "stream_redial_backfill_tests.rs"]
mod backfill_tests;
