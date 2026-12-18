// The Labels submenu of the row menu and the command bar (docs/labels.md rule 27,
// docs/row-actions.md rule 11), drawn as the core built it: each label of the account checked,
// unchecked or mixed, then New label… and Manage labels…. The core decides every state and what a
// pick does; this file draws the items and hands the pick back.

import MailcalBindings
import SwiftUI

struct LabelsSubmenu: View {
    let submenu: RowSubmenu
    let enabled: Bool
    let pick: (SubmenuItem) -> Void

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Menu {
            ForEach(Array(submenu.sections.enumerated()), id: \.offset) { index, section in
                if index > 0 { Divider() }
                ForEach(Array(section.items.enumerated()), id: \.offset) { _, item in
                    entry(item)
                }
            }
        } label: {
            Label(L10n.action_labels_menu(), systemImage: RowAction.labels.systemImage)
        }
        .disabled(!enabled)
    }

    @ViewBuilder
    private func entry(_ item: SubmenuItem) -> some View {
        switch item {
        case let .label(label):
            // Sources that disagree are the menu's own mixed state, a dash where a check would be.
            Toggle(sources: sources(label, item), isOn: \.self) {
                Label {
                    Text(label.look.name)
                } icon: {
                    LabelMenuDot.image(scheme == .dark ? label.look.dark : label.look.light)
                }
            }
            .accessibilityValue(label.state == .mixed ? L10n.labels_mixed() : "")
        case .newLabel:
            Button { pick(item) } label: { Label(L10n.labels_picker_new(), systemImage: "plus") }
        case .manageLabels:
            Button { pick(item) } label: { Label(L10n.labels_manage(), systemImage: "gearshape") }
        case .recentFolder, .folder:
            // The Move submenu's (`MoveSubmenu`); the core never puts one under Labels.
            EmptyView()
        }
    }

    /// The label's state as the core gave it; a pick on any of it is one pick.
    private func sources(_ label: PickerLabel, _ item: SubmenuItem) -> [Binding<Bool>] {
        let picked = Binding<Bool>(get: { label.state != .off }, set: { _ in pick(item) })
        return label.state == .mixed ? [picked, .constant(false)] : [picked]
    }
}

/// A label's colour as a menu item's image. A menu draws a symbol in its own text colour, so the
/// dot is a drawn image that keeps its colours.
enum LabelMenuDot {
    private static let side: CGFloat = 12

    static func image(_ swatch: Swatch) -> Image {
        let fill = parseHexColor(swatch.background)
        let border = parseHexColor(swatch.border)
        let rect = CGRect(x: 0, y: 0, width: side, height: side).insetBy(dx: 0.5, dy: 0.5)
        #if os(macOS)
        let image = NSImage(size: NSSize(width: side, height: side), flipped: false) { _ in
            let dot = NSBezierPath(ovalIn: rect)
            NSColor(fill).setFill()
            dot.fill()
            NSColor(border).setStroke()
            dot.lineWidth = 1
            dot.stroke()
            return true
        }
        image.isTemplate = false
        return Image(nsImage: image)
        #else
        let image = UIGraphicsImageRenderer(size: CGSize(width: side, height: side)).image { _ in
            let dot = UIBezierPath(ovalIn: rect)
            UIColor(fill).setFill()
            dot.fill()
            UIColor(border).setStroke()
            dot.lineWidth = 1
            dot.stroke()
        }
        return Image(uiImage: image.withRenderingMode(.alwaysOriginal))
        #endif
    }
}
