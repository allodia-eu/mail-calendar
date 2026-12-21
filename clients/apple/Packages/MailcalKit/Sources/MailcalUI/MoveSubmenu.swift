// The Move submenu of the row menu and the command bar (docs/row-actions.md rule 11,
// docs/folder-pane.md rule 24), drawn as the core built it: the folders the account's mail last
// went to, then its tree, a folder holding others opening them with itself first. The core decides
// every folder and whether it responds; this file draws them and hands the pick back.

import MailcalBindings
import SwiftUI

/// The submenu an item opens, by what the item does.
struct ItemSubmenu: View {
    let action: RowAction?
    let submenu: RowSubmenu
    let enabled: Bool
    let pick: (SubmenuItem) -> Void

    var body: some View {
        if action == .moveToFolder {
            MoveSubmenu(submenu: submenu, enabled: enabled, pick: pick)
        } else {
            LabelsSubmenu(submenu: submenu, enabled: enabled, pick: pick)
        }
    }
}

struct MoveSubmenu: View {
    let submenu: RowSubmenu
    let enabled: Bool
    let pick: (SubmenuItem) -> Void

    var body: some View {
        Menu {
            ForEach(Array(submenu.sections.enumerated()), id: \.offset) { index, section in
                if index > 0 { Divider() }
                let tree = section.items.compactMap(\.treeFolder)
                if tree.isEmpty {
                    ForEach(Array(section.items.enumerated()), id: \.offset) { _, item in
                        if case let .recentFolder(folder) = item {
                            recentButton(folder, item)
                        }
                    }
                } else {
                    MoveTreeLevel(folders: tree, parent: nil, pick: pick)
                }
            }
        } label: {
            Label(L10n.action_move(), systemImage: RowAction.moveToFolder.systemImage)
        }
        .disabled(!enabled)
    }

    /// A recent folder by its name, its path read aloud and shown on hover.
    private func recentButton(_ folder: MoveFolder, _ item: SubmenuItem) -> some View {
        Button { pick(item) } label: {
            Label(folder.words, systemImage: folderIcon(folder.role))
        }
        .disabled(!folder.enabled)
        .accessibilityLabel(folder.pathWords)
        .help(folder.pathWords)
    }
}

/// The folders of the tree drawn inside `parent`, each holding others as a submenu of its own.
private struct MoveTreeLevel: View {
    let folders: [MoveFolder]
    let parent: String?
    let pick: (SubmenuItem) -> Void

    var body: some View {
        ForEach(folders.filter { $0.parent == parent }, id: \.key) { folder in
            let inside = folders.contains { $0.parent == folder.key }
            if inside {
                Menu {
                    if folder.destination {
                        button(folder)
                        Divider()
                    }
                    MoveTreeLevel(folders: folders, parent: folder.key, pick: pick)
                } label: {
                    Label(folder.words, systemImage: folderIcon(folder.role))
                }
                .accessibilityLabel(folder.pathWords)
            } else {
                button(folder)
            }
        }
    }

    private func button(_ folder: MoveFolder) -> some View {
        Button { pick(.folder(folder: folder)) } label: {
            Label(folder.words, systemImage: folderIcon(folder.role))
        }
        .disabled(!folder.enabled)
        .accessibilityLabel(folder.pathWords)
    }
}

extension MoveFolder {
    /// The folder's name as the pane words it.
    var words: String { folderLabel(role: role, name: name) }

    /// The folders it sits in and its own name, `Clients / Acme`, each named as the pane names it.
    var pathWords: String {
        (path.map { folderLabel(role: $0.role, name: $0.name) } + [words]).joined(separator: " / ")
    }
}

extension SubmenuItem {
    /// The folder of the tree this item is, if it is one.
    fileprivate var treeFolder: MoveFolder? {
        if case let .folder(folder) = self { return folder }
        return nil
    }
}
