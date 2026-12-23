// What the app still saves as it ends, and in which order. WinUI-free, so Mailcal.Tests pins it.

namespace Allodia.Mailcal.Services;

internal static class ClosingSaves
{
    /// <summary>
    /// Writes a setting still being written, then waits for a renewed sign-in still being stored and
    /// offers Credential Manager once more each one it refused (docs/credential-record.md, section 4).
    /// Both wait on the calling thread, for three seconds together at most: nothing started here would
    /// run to its end. What cannot be saved is logged and never thrown, since the caller has more to
    /// do before the process ends.
    /// </summary>
    internal static void Run(Action finishSavingSettings, Func<bool> storeUnsavedSignIns, Action<string> warn)
    {
        try
        {
            finishSavingSettings();
        }
        catch (Exception error)
        {
            warn($"the settings still being saved could not be finished ({error.GetType().Name})");
        }
        try
        {
            if (!storeUnsavedSignIns())
            {
                warn(SignInNotSaved);
            }
        }
        catch (Exception error)
        {
            warn($"{SignInNotSaved} ({error.GetType().Name})");
        }
    }

    internal const string SignInNotSaved = "a renewed sign-in could not be saved; its account may ask to sign in again";
}
