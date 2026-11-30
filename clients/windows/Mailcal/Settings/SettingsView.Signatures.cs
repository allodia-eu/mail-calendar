// The Signatures settings category (docs/signatures.md): the library above each account's two
// slots, "For new messages" and "For replies or forwards". It draws the core's SignaturesPage and
// keeps no rule of its own: every control comes through ControlComponents with the page's state,
// and every change is a SignatureIntent, which returns at once (docs/waiting.md).
//
// The library comes first because an account picker with nothing to pick is meaningless. "None"
// is a real option in both pickers rather than a separate switch: "None in both" already says
// "this account sends no signature".
//
// The body editor is its own partial (SettingsView.SignatureEditor.cs), because it hosts a
// WebView2 and its own gates.

using System.Linq;
using Allodia.Mailcal.Controls;
using Allodia.Mailcal.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Settings;

public sealed partial class SettingsView
{
    // What the inline editor is open on, or null when the category shows its list.
    private EditingSignature? _editingSignature;

    // The signature whose deletion is being asked about inline: the row asks in place, as the
    // database reset does.
    private string? _deletingSignature;

    private UIElement BuildSignatures()
    {
        var page = _model.SignaturesPage();
        if (_editingSignature is { } editing)
        {
            return BuildSignatureEditor(editing, page);
        }

        // Counts only, never a name or a body (docs/logging.md). An empty panel over a populated
        // core looks exactly like a core with nothing in it, and this line tells the two apart.
        Log.Info($"settings: signatures panel, {page.Signatures.Length} in the library, {page.Accounts.Length} account(s), connected={_model.HasCore}");
        var panel = PagePanel();
        panel.Children.Add(Section(
            L10n.SettingsSignaturesLibraryHeading(),
            L10n.SettingsSignaturesLibraryDescription(),
            SignatureLibrary(page)));
        panel.Children.Add(Section(
            L10n.SettingsSignaturesDefaultsHeading(),
            L10n.SettingsSignaturesDefaultsDescription(),
            AccountSignatureDefaults(page)));
        return panel;
    }

    // The page moved (Surface.Signatures or Surface.Settings). An open editor keeps what is typed
    // in it and reads only its controls and the outcome; the list is drawn again.
    private void OnSignaturesChanged()
    {
        if (_rebuilding || CurrentCategory() != "signatures")
        {
            return;
        }
        if (_editingSignature is { } editing)
        {
            RefreshSignatureEditor(editing, _model.SignaturesPage());
            return;
        }
        ShowCategory("signatures");
    }

    // Every signature the user has written, each editable and deletable, then New signature.
    private List<UIElement> SignatureLibrary(SignaturesPage page)
    {
        var panel = new List<UIElement>();
        if (page.Signatures.Length == 0)
        {
            panel.Add(Description(L10n.SettingsSignaturesEmpty()));
        }
        for (var at = 0; at < page.Signatures.Length; at++)
        {
            panel.Add(SignatureRowControl(page.Signatures[at], at));
        }

        var add = ControlComponents.Button(L10n.SettingsSignaturesAdd(), page.Add, "SignatureAdd", () =>
        {
            var now = _model.SignaturesPage();
            OpenSignatureEditor(new EditingSignature(
                SignatureEditorSession.New(now), L10n.SettingsSignaturesDefaultName(), string.Empty, IsNew: true));
        });
        add.Margin = new Thickness(0, 4, 0, 0);
        panel.Add(add);
        return panel;
    }

    // One library row: the name, Edit and Delete, and beneath it the question Delete asks. The
    // name is not itself clickable: Delete sits beside it, and a stray click that opens an editor is
    // recoverable while one that deletes is not.
    private UIElement SignatureRowControl(SignatureEntry signature, int at)
    {
        var edit = ControlComponents.Button(L10n.SettingsSignaturesEdit(), signature.Edit, $"SignatureEdit_{at}", () =>
        {
            var now = _model.SignaturesPage();
            OpenSignatureEditor(new EditingSignature(
                SignatureEditorSession.Edit(signature, now),
                signature.Name,
                _model.SignatureHtml(signature.Id) ?? string.Empty,
                IsNew: false));
        });

        // Deleting it clears it from every account that uses it, which the question says; the core
        // does that teardown, so no client can forget it.
        var confirm = new ConfirmDialog(
            _questions,
            L10n.SettingsSignaturesDeleteTitle(),
            L10n.SettingsSignaturesDeleteMessage(),
            L10n.SettingsSignaturesDelete(),
            $"SignatureDeleteAsk_{at}",
            yes =>
            {
                _deletingSignature = null;
                if (yes)
                {
                    _model.ChangeSignatures(new SignatureIntent.Delete(signature.Id));
                }
            });
        // Held while another change runs, as Delete is.
        confirm.Enabled = signature.Delete.Enabled;
        var delete = ControlComponents.Button(L10n.SettingsSignaturesDelete(), signature.Delete, $"SignatureDelete_{at}", () =>
        {
            _deletingSignature = signature.Id;
            confirm.Show();
        });
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        buttons.Children.Add(edit);
        buttons.Children.Add(delete);
        var row = Card("\uEE56", signature.Name, null, buttons);

        // Still asked when the page is drawn again.
        if (_deletingSignature == signature.Id)
        {
            confirm.Show();
        }
        return row;
    }

    // For each account used for mail, which signature a new message opens with and which a reply or
    // forward does, independently, each with "None".
    private List<UIElement> AccountSignatureDefaults(SignaturesPage page)
    {
        if (page.Accounts.Length == 0)
        {
            return [Description(L10n.SettingsAccountsEmpty())];
        }
        var panel = new List<UIElement>();
        for (var at = 0; at < page.Accounts.Length; at++)
        {
            var account = page.Accounts[at];
            var slots = new List<UIElement>();
            slots.Add(SignatureSlotPicker(
                L10n.SettingsSignaturesNewMessageLabel(),
                page.Signatures,
                account.NewMessage,
                $"SignatureSlotNew_{at}",
                id => new SignatureIntent.Assign(account.AccountId, SignatureSlotKind.NewMessage, id)));
            slots.Add(SignatureSlotPicker(
                L10n.SettingsSignaturesReplyForwardLabel(),
                page.Signatures,
                account.ReplyForward,
                $"SignatureSlotReply_{at}",
                id => new SignatureIntent.Assign(account.AccountId, SignatureSlotKind.ReplyForward, id)));
            // With one account the address is still shown: the setting is per account, and a user
            // who later adds a second must not have to relearn that.
            var card = Expander("\uE910", account.Email, null, slots.Select(slot => (UIElement)LabelledCard(null, slot)));
            card.IsExpanded = true;
            panel.Add(card);
        }
        return panel;
    }

    // One slot's picker: "None", then the library. The label sits above the control, because two
    // rows holding the same signature would otherwise be indistinguishable.
    private StackPanel SignatureSlotPicker(
        string label,
        SignatureEntry[] signatures,
        SignaturePicker picker,
        string automationId,
        Func<string?, SignatureIntent> assign)
    {
        var ids = new List<string?> { null };
        ids.AddRange(signatures.Select(s => s.Id));
        var labels = new List<string> { L10n.SettingsSignaturesNone() };
        labels.AddRange(signatures.Select(s => s.Name));
        return ControlComponents.ComboBox(
            label,
            labels,
            Math.Max(0, ids.IndexOf(picker.Selected)),
            picker.Control,
            automationId,
            pick => _model.ChangeSignatures(assign(ids[pick])));
    }

    // Opens the inline body editor and draws the category into it.
    private void OpenSignatureEditor(EditingSignature editing) => Apply(() =>
    {
        _deletingSignature = null;
        _editingSignature = editing;
    });

    /// <summary>What the inline signature editor is open on.</summary>
    /// <param name="Session">The signature it saves under and the outcomes it has seen.</param>
    /// <param name="Name">The name it opens with.</param>
    /// <param name="BodyHtml">The stored body an edit opens with; empty for a new signature.</param>
    /// <param name="IsNew">Whether it writes a new signature, which titles it.</param>
    private sealed record EditingSignature(SignatureEditorSession Session, string Name, string BodyHtml, bool IsNew);
}
