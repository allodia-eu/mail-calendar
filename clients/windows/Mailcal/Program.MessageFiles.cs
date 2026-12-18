// The message files an activation carries (docs/os-integration.md, "Opening a message file"), and
// handing them to the running app.
//
// Two shapes reach us. The packaged build is activated as a FILE activation, through the
// `windows.fileTypeAssociation` its manifest declares. The unpackaged dev build declares nothing,
// so Open With reaches it with the path on the command line, the same shape a test hands over.

using Allodia.Mailcal.Services;
using Microsoft.Windows.AppLifecycle;
using Windows.ApplicationModel.Activation;

namespace Allodia.Mailcal;

public static partial class Program
{
    // The message files an activation names, empty for any other activation. A share is a different
    // kind of activation and never comes this way.
    private static IReadOnlyList<string> MessageFilesFrom(AppActivationArguments activation) => activation switch
    {
        { Kind: ExtendedActivationKind.File, Data: IFileActivatedEventArgs file } =>
            file.Files.Select(item => item.Path).Where(path => !string.IsNullOrEmpty(path)).ToList(),
        { Kind: ExtendedActivationKind.Launch, Data: ILaunchActivatedEventArgs launch } =>
            MessageFiles.FromArgumentLine(launch.Arguments),
        _ => [],
    };

    // The files that started this process: the activation's, or the command line's when it named
    // none, the program itself left out.
    private static IReadOnlyList<string> ColdStartMessageFiles(AppActivationArguments activation) =>
        MessageFilesFrom(activation) is { Count: > 0 } files
            ? files
            : MessageFiles.FromArguments(Environment.GetCommandLineArgs().Skip(1));

    // Hands a running app the files an activation opened, or parks them when the window is not
    // reachable yet. Whether this activation was one.
    private static bool HandOverMessageFiles(AppActivationArguments activation)
    {
        var files = MessageFilesFrom(activation);
        if (files.Count == 0)
        {
            return false;
        }
        Log.Info($"message file activation: {files.Count} file(s)");
        if (App.Shell is MainWindow window)
        {
            // The file's window takes the front itself; a refusal brings the mailbox forward.
            window.DispatcherQueue.TryEnqueue(() => window.OpenMessageFiles(files));
        }
        else
        {
            MessageFileInbox.Add(files);
        }
        return true;
    }
}
