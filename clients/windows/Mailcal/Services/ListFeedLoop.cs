// Waiting for the core's list feed (docs/list-feed.md), apart from what draws it.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

internal static class ListFeedLoop
{
    /// <summary>
    /// Asks <paramref name="feed"/> for one update after another until it ends, which
    /// <see cref="IListFeed.Stop"/> brings about: cancelling a task does not reach the core.
    /// </summary>
    /// <param name="feed">The feed to wait on, never from the UI thread.</param>
    /// <param name="apply">Takes an update in and answers what is held then. The next call waits
    /// for it, so a burst of changes arrives as one update.</param>
    internal static async Task RunAsync(IListFeed feed, Func<ListFeedUpdate, Task<ListFeedSeen>> apply)
    {
        var seen = new ListFeedSeen(null, null);
        while (await feed.Next(seen).ConfigureAwait(false) is { } update)
        {
            seen = await apply(update).ConfigureAwait(false);
        }
    }
}
