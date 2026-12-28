// What a mail list costs crossing from the core into C#: whole, as a window of rows, and as the
// changes to the window already held.
//
// Runs in the app's own process on its UI thread, in place of the window, so no account is opened.
// Counts and durations of a generated mailbox, one JSON line per call; docs/list-crossing.md.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

/// <summary>Times the crossing when <c>MAILCAL_LIST_CROSSING</c> names a file to write to.</summary>
internal static class ListCrossingTrace
{
    private const int PacedRounds = 40;
    private const int TightRounds = 200;

    /// <summary>The app gets at most one list signal in this time.</summary>
    private const int PaceMs = 250;

    private static readonly string? Output = Environment.GetEnvironmentVariable("MAILCAL_LIST_CROSSING");

    // What the app holds between two signals: the last answer stays alive until the next is here.
    private static object? _held;

    internal static bool On => !string.IsNullOrEmpty(Output);

    /// <summary>Times one case, named by <c>MAILCAL_LIST_CROSSING_CASE</c>, and ends the process.</summary>
    internal static async Task RunAsync()
    {
        var code = 0;
        var dir = Directory.CreateTempSubdirectory("mailcal-crossing-").FullName;
        try
        {
            var name = Environment.GetEnvironmentVariable("MAILCAL_LIST_CROSSING_CASE") ?? "Sync";
            // Seeding is the one long step, and no part of what is timed.
            using var lists = await Task.Run(() => new ListCrossing(dir));
            using var ready = lists.Prepare(Enum.Parse<CrossingCase>(name));
            File.AppendAllLines(Output!, await TimeAsync(ready, name));
        }
        catch (Exception failure)
        {
            Log.Error($"list crossing: {failure}");
            code = 1;
        }
        try
        {
            Directory.Delete(dir, recursive: true);
        }
        catch (IOException)
        {
            // The store may still be closing; the directory is a temporary one.
        }
        Environment.Exit(code);
    }

    private static async Task<List<string>> TimeAsync(ListCrossingCase ready, string name)
    {
        var before = ready.Held().Rows;
        List<SnapshotRow> rows = [];
        var calls = new (string Name, Func<object> Call)[]
        {
            ("whole", ready.Whole),
            ("window", ready.Window),
            ("changes", () => Apply(ready.Changes(), rows)),
            ("pane", ready.WholeWithoutRows),
        };
        var thread = Environment.CurrentManagedThreadId;
        var lines = new List<string>();
        for (var round = 0; round < PacedRounds + TightRounds; round++)
        {
            var paced = round < PacedRounds;
            Random.Shared.Shuffle(calls);
            foreach (var (call, run) in calls)
            {
                if (paced)
                {
                    await Task.Delay(PaceMs);
                }
                // The list the changes apply to, as it was before them. Its rows are shared.
                rows = [.. before];
                var collections = GC.CollectionCount(0);
                var allocated = GC.GetAllocatedBytesForCurrentThread();
                var start = Stopwatch.GetTimestamp();
                var answer = run();
                var elapsed = Stopwatch.GetElapsedTime(start);
                allocated = GC.GetAllocatedBytesForCurrentThread() - allocated;
                collections = GC.CollectionCount(0) - collections;
                _held = answer;
                lines.Add(FormattableString.Invariant(
                    $$"""{"process":{{Environment.ProcessId}},"case":"{{name}}","call":"{{call}}","paced":{{(paced ? "true" : "false")}},"round":{{(paced ? round : round - PacedRounds)}},"us":{{elapsed.TotalMicroseconds:F1}},"bytes":{{allocated}},"collections":{{collections}}}"""));
            }
        }
        // Afterwards, so that working the changes out warms nothing that is timed.
        for (var round = 0; round < 20; round++)
        {
            lines.Add(FormattableString.Invariant(
                $$"""{"process":{{Environment.ProcessId}},"case":"{{name}}","call":"diff","paced":false,"round":{{round}},"us":{{ready.DiffNanos() / 1000.0:F1}},"bytes":0,"collections":0}"""));
        }
        return thread == Environment.CurrentManagedThreadId
            ? lines
            : throw new InvalidOperationException("the calls left the UI thread");
    }

    private static List<SnapshotRow> Apply(ListChanges changes, List<SnapshotRow> rows)
    {
        foreach (var op in changes.Ops)
        {
            switch (op)
            {
                case ListOp.Remove remove:
                    rows.RemoveAt((int)remove.At);
                    break;
                case ListOp.Insert insert:
                    rows.Insert((int)insert.At, insert.Row);
                    break;
                case ListOp.Replace replace:
                    rows[(int)replace.At] = replace.Row;
                    break;
            }
        }
        return rows;
    }
}
