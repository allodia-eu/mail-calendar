// A ToggleSwitch draws "On" and "Off" in the Windows display language unless its content is
// blank, so a switch left at the defaults reads "Aan" / "Uit" inside an English app. Every C#
// switch comes from ControlComponents.BareSwitch and every XAML switch blanks both contents.

using System.Text.RegularExpressions;
using Xunit;

namespace Allodia.Mailcal.Tests;

public sealed class ToggleSwitchContentTests
{
    private const string FactoryFile = "Controls/ControlComponentsHeld.cs";

    [Fact]
    public void Every_switch_draws_no_word_beside_it()
    {
        var root = Path.Combine(RepoRoot(), "clients", "windows", "Mailcal");
        var failures = new List<string>();
        foreach (var file in Sources(root))
        {
            var relative = Path.GetRelativePath(root, file).Replace(Path.DirectorySeparatorChar, '/');
            var text = File.ReadAllText(file);
            if (file.EndsWith(".cs", StringComparison.Ordinal))
            {
                if (relative == FactoryFile)
                {
                    continue;
                }
                foreach (Match m in Regex.Matches(text, @"new\s+ToggleSwitch\b"))
                {
                    failures.Add($"{relative}:{LineOf(text, m.Index)}: new ToggleSwitch outside {FactoryFile}");
                }
            }
            else
            {
                foreach (Match m in Regex.Matches(text, @"<ToggleSwitch\b[^>]*>", RegexOptions.Singleline))
                {
                    if (!m.Value.Contains("OnContent=\"\"") || !m.Value.Contains("OffContent=\"\""))
                    {
                        failures.Add($"{relative}:{LineOf(text, m.Index)}: <ToggleSwitch> without OnContent=\"\" and OffContent=\"\"");
                    }
                }
            }
        }
        Assert.True(failures.Count == 0, string.Join(Environment.NewLine, failures));
    }

    private static IEnumerable<string> Sources(string root) =>
        Directory.EnumerateFiles(root, "*.*", SearchOption.AllDirectories)
            .Where(f => f.EndsWith(".cs", StringComparison.Ordinal) || f.EndsWith(".xaml", StringComparison.Ordinal))
            .Where(f => !f.Contains($"{Path.DirectorySeparatorChar}obj{Path.DirectorySeparatorChar}")
                && !f.Contains($"{Path.DirectorySeparatorChar}bin{Path.DirectorySeparatorChar}"));

    private static int LineOf(string text, int index) => text.Take(index).Count(c => c == '\n') + 1;

    private static string RepoRoot()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            if (File.Exists(Path.Combine(dir.FullName, "AGENTS.md")))
            {
                return dir.FullName;
            }
        }
        throw new InvalidOperationException($"no repository above {AppContext.BaseDirectory}");
    }
}
