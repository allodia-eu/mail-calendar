// Whether this process is running with MSIX package identity (the Store/packaged shape) or as the
// unpackaged dev-loop exe. It decides two things that must agree: which custom URI scheme this
// build claims for OAuth redirects (MicrosoftOAuthConfig.Scheme), and who registers it, the
// package manifest for a packaged build, Program.RegisterProtocolForUnpackaged for a dev one.
//
// It is deliberately NOT `#if DEBUG`: the discriminator is packaging, not configuration. A
// Release-configuration unpackaged build (build-and-run.ps1 -Configuration Release) is still a dev
// build sitting beside an installed Store app, and must not claim the Store app's scheme.

using System;

namespace Allodia.Mailcal.Services;

/// <summary>Which shape this build is running in, packaged (Store/MSIX) or unpackaged (dev loop).</summary>
internal static class AppIdentity
{
    // Package.Current THROWS when there is no package identity, so this cannot be a plain property
    // read; resolve it once and cache, since it can't change within a process.
    private static readonly Lazy<bool> Packaged = new(() =>
    {
        try
        {
            return Windows.ApplicationModel.Package.Current is not null;
        }
        catch (InvalidOperationException)
        {
            return false;
        }
    });

    /// <summary>
    /// Whether this process has MSIX package identity. <c>true</c> for the Store/packaged build
    /// (<c>package.ps1</c>), <c>false</c> for the unpackaged dev-loop exe (<c>build-and-run.ps1</c>).
    /// </summary>
    public static bool IsPackaged => Packaged.Value;

    // The same read, for the package VERSION. It lives here rather than at the call site so the
    // WinRT dependency stays in this one file: `Log` composes the session marker from it, and a
    // marker built from a parameter is a rule the plain net10.0 suite can pin (SessionMarkerTests)
    // A `Package.Current` read could only ever be exercised inside an actual MSIX.
    //
    // It catches wider than IsPackaged does, and the asymmetry is deliberate. That answer is
    // load-bearing, a wrong `false` would claim the unpackaged OAuth scheme from inside the Store
    // app, so anything beyond the documented no-identity throw should surface rather than be
    // guessed at. This one only decorates a log line, and it is read on the startup path OUTSIDE
    // Log.Init's own try/catch, so an unexpected failure here must cost the second version number
    // and nothing else. A logger may never take startup down.
    private static readonly Lazy<string?> Version = new(() =>
    {
        try
        {
            var version = Windows.ApplicationModel.Package.Current.Id.Version;
            return $"{version.Major}.{version.Minor}.{version.Build}.{version.Revision}";
        }
        catch (Exception)
        {
            return null;
        }
    });

    /// <summary>
    /// The MSIX package version (<c>major.minor.build.revision</c>) when this process is packaged,
    /// or <c>null</c> for the unpackaged dev loop. It is the only version that moves per package:
    /// the assembly version comes from <c>/VERSION</c>, which holds the last <em>released</em>
    /// version (<c>docs/versioning.md</c>).
    /// </summary>
    public static string? PackageVersion => Version.Value;

    // The same read again, for the Application User Model ID. Here for the reason the version is:
    // every `Package.Current` touch stays in this one file, so the plain net10.0 test suite can
    // reach everything around it.
    private static readonly Lazy<string?> ModelId = new(() =>
    {
        try
        {
            return Windows.ApplicationModel.AppInfo.Current?.AppUserModelId;
        }
        catch (Exception)
        {
            return null;
        }
    });

    /// <summary>
    /// This app's Application User Model ID when packaged, or <c>null</c> for the unpackaged dev
    /// loop, which has none.
    /// </summary>
    /// <remarks>
    /// It is what deep-links Windows' Default apps page to this app rather than to the top of the
    /// list (<see cref="DefaultMailApp"/>). A <c>null</c> costs the deep link and nothing else:
    /// the page still opens.
    /// </remarks>
    public static string? Aumid => ModelId.Value;

    // The `.appinstaller` this copy was installed from, which is also the thing that updates it.
    // Null for a Store build and for a package sideloaded from a bare .msixbundle, and that
    // distinction is the whole of `Updates.ChannelFor`.
    private static readonly Lazy<Uri?> Installer = new(() =>
    {
        try
        {
            return Windows.ApplicationModel.Package.Current.GetAppInstallerInfo()?.Uri;
        }
        catch (Exception)
        {
            return null;
        }
    });

    /// <summary>
    /// The URL this copy updates from, or <c>null</c> when nothing here does (a Store build, or
    /// the unpackaged dev loop).
    /// </summary>
    public static Uri? UpdateSource => Installer.Value;

    /// <summary>Whether App Installer has put a newer version on this device that Windows installs
    /// as the app is next opened. A local question, unlike <see cref="CheckForUpdateAsync"/>, which
    /// cannot tell such a version from one that is only published.</summary>
    /// <remarks>
    /// ⚠️ It takes the package's full name, whatever its parameter is called: the family name
    /// throws.
    /// </remarks>
    public static bool UpdateIsStaged()
    {
        try
        {
            return Microsoft.Windows.Management.Deployment.PackageDeploymentManager.GetDefault()
                .IsPackageRegistrationPending(Windows.ApplicationModel.Package.Current.Id.FullName);
        }
        catch (Exception problem)
        {
            Log.Warn($"looking for a waiting update failed: {problem.GetType().Name} 0x{problem.HResult:X8}");
            return false;
        }
    }

    /// <summary>Ask Windows whether a newer version is waiting at <see cref="UpdateSource"/>.</summary>
    /// <remarks>
    /// This asks; it does not download. App Installer fetches on its own schedule and applies the
    /// result at the next launch, which is what the About page's copy says happens.
    ///
    /// <c>Required</c> is folded into <c>Available</c> rather than given a state of its own: the
    /// `.appinstaller` this app publishes never forces a downgrade, so the two differ in nothing a
    /// reader could act on. <c>Unknown</c> joins <c>Error</c>, because a check that could not reach
    /// a conclusion has not established that this copy is current, and saying it had would be the
    /// one wrong answer here.
    /// </remarks>
    public static async System.Threading.Tasks.Task<UpdateOutcome> CheckForUpdateAsync()
    {
        try
        {
            var result = await Windows.ApplicationModel.Package.Current.CheckUpdateAvailabilityAsync();
            switch (result.Availability)
            {
                case Windows.ApplicationModel.PackageUpdateAvailability.NoUpdates:
                    return UpdateOutcome.UpToDate;
                case Windows.ApplicationModel.PackageUpdateAvailability.Available
                    or Windows.ApplicationModel.PackageUpdateAvailability.Required:
                    return UpdateOutcome.Available;
                default:
                    // The only failure that throws nothing, so the only place its cause is visible.
                    Log.Warn($"update check failed: App Installer answered {result.Availability}"
                        + $" 0x{result.ExtendedError?.HResult ?? 0:X8}");
                    return UpdateOutcome.Failed;
            }
        }
        catch (Exception problem)
        {
            // A check is a network call, and every reason it fails is one the user can act on only
            // by trying again. It may never take Settings down with it.
            Log.Warn($"update check failed: {problem.GetType().Name} 0x{problem.HResult:X8}");
            return UpdateOutcome.Failed;
        }
    }
}
