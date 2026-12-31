// Holding a scrolled list on the rows it shows while rows come and go above them. The Mac's table
// does this itself; the list on iPhone and iPad keeps its offset, so new mail would push the rows
// being read down.

#if os(iOS)
import SwiftUI
import UIKit

@MainActor
final class ListHold {
    fileprivate weak var list: UICollectionView?

    /// Called as the rows change from `old` to `new`, before the list has taken them.
    /// `stillWanted` is asked once it has: a list opened at its top meanwhile stays there.
    func keep(from old: [String], to new: [String], stillWanted: @escaping @MainActor () -> Bool) {
        guard let list, list.contentOffset.y > -list.adjustedContentInset.top + 1 else { return }
        let places = Dictionary(new.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
        let top = list.contentOffset.y + list.adjustedContentInset.top
        let shown = list.indexPathsForVisibleItems.sorted()
            .compactMap { path in list.layoutAttributesForItem(at: path).map { (path, $0.frame) } }
            .first { path, frame in
                frame.maxY > top && old.indices.contains(path.item) && places[old[path.item]] != nil
            }
        guard let (path, frame) = shown, let place = places[old[path.item]], place != path.item else { return }
        let below = frame.minY - list.contentOffset.y
        let moved = IndexPath(item: place, section: path.section)
        let hold: @MainActor @Sendable () -> Void = { [weak list] in
            guard let list, stillWanted(), list.numberOfItems(inSection: moved.section) >= new.count,
                let now = list.layoutAttributesForItem(at: moved)
            else { return }
            let offset = now.frame.minY - below
            if abs(list.contentOffset.y - offset) > 0.5 { list.contentOffset.y = offset }
        }
        // As the list grows, so that no frame is drawn with the rows moved, and once more when the
        // new rows have their own height rather than an estimate.
        let growing = list.observe(\.contentSize) { _, _ in MainActor.assumeIsolated { hold() } }
        Task {
            list.layoutIfNeeded()
            hold()
            growing.invalidate()
        }
    }
}

/// Behind the list, to find the collection view SwiftUI draws it with.
struct ListHoldFinder: UIViewRepresentable {
    let hold: ListHold

    func makeUIView(context: Context) -> UIView { UIView() }

    func updateUIView(_ view: UIView, context: Context) {
        Task {
            var around = view.superview
            while let place = around, hold.list == nil {
                hold.list = Self.list(in: place)
                around = place.superview
            }
        }
    }

    private static func list(in view: UIView) -> UICollectionView? {
        if let list = view as? UICollectionView { return list }
        for child in view.subviews {
            if let list = list(in: child) { return list }
        }
        return nil
    }
}
#endif
