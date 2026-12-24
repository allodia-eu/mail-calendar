// swift-tools-version:6.4
import PackageDescription

// The shared Apple layer. The Rust core ships as a prebuilt XCFramework (binary target); the
// generated UniFFI bindings, the view models, and the shared SwiftUI views layer on top. The
// app target (managed by XcodeGen) depends only on MailcalUI.
//
// Run Scripts/build-core.sh before building, it produces artifacts/Mailcal.xcframework and the
// generated sources under Sources/MailcalBindings (both git-ignored, rebuilt from Rust).
let package = Package(
    name: "MailcalKit",
    platforms: [.macOS(.v15), .iOS(.v18)],
    products: [
        .library(name: "MailcalUI", targets: ["MailcalUI"]),
        // Exposed so the headless MailcalVerify tool can drive the FFI without the UI layer.
        .library(name: "MailcalBindings", targets: ["MailcalBindings"]),
        // Exposed so the Share Extension can reach the drop box without linking the core.
        .library(name: "MailcalShareBox", targets: ["MailcalShareBox"]),
    ],
    targets: [
        // The Rust core, all Apple slices. Vends the `mailcal_bindingsFFI` and `mailcal_rulesFFI` C
        // modules.
        .binaryTarget(name: "MailcalFFI", path: "artifacts/Mailcal.xcframework"),
        // Generated UniFFI Swift + L10n (git-ignored; produced by build-core.sh). The one target
        // that does NOT treat warnings as errors: its sources come out of a generator, so a warning
        // a UniFFI bump introduces is not ours to edit and would stop every Apple build with no fix
        // available in this tree. The Rust crate behind it opts out of the workspace lints for the
        // same reason (AGENTS.md).
        .target(name: "MailcalBindings", dependencies: ["MailcalFFI"]),
        // libresolv, wrapped so SystemMxResolver can send an MX query via the system resolver
        // for the autodetect MX fallback (the raw answer is parsed in Swift by DnsMessage).
        .systemLibrary(name: "CResolv", path: "Sources/CResolv"),
        // The test agent's one call into SwiftUI that Swift source cannot spell
        // (Sources/MailcalUI/TestAgent). Compiled empty outside a debug build.
        .target(name: "MailcalAgentShim"),
        // Where a share waits between the Share Extension staging it and the app opening a
        // composer for it (docs/os-integration.md). It has NO dependencies, and that is the
        // point: an iOS Share Extension has a far smaller memory budget than an app, so it links
        // this and not the core.
        .target(
            name: "MailcalShareBox",
            swiftSettings: [
                .enableUpcomingFeature("MemberImportVisibility"),
                .treatAllWarnings(as: .error),
            ]
        ),
        // The shared client: view models + SwiftUI views + the Platform* shims (this is where
        // the `#if os()` divergences live). Model and views stay in one module, they are
        // tightly coupled through observable state, so a Core/UI split would only add churn.
        .target(
            name: "MailcalUI",
            dependencies: ["MailcalBindings", "CResolv", "MailcalShareBox", "MailcalAgentShim"],
            resources: [
                // The rich-composer editor bundle (copied from clients/composer by
                // build-core.sh), loaded via Bundle.module.
                .copy("composer"),
                // The welcome screen's art. `.process` (not `.copy`) so actool compiles the
                // catalog and the @1x/@2x/@3x variants resolve; it is reached as
                // `Image("WelcomeArt", bundle: .module)`, a bare `Image("…")` inside this
                // module would look in the *main* bundle and render blank.
                .process("Assets.xcassets"),
            ],
            // A member must come from a module this FILE imports, not one a sibling happened to
            // import. It is the half of "swift build is not the app build" a fast loop can catch:
            // five files here were reaching Combine through SwiftUI.
            //
            // Warnings are hard errors, matching the Rust workspace. Per target because that is the
            // only scope SwiftPM offers; the app and MailcalVerify targets carry the Xcode setting
            // (SWIFT_TREAT_WARNINGS_AS_ERRORS in project.yml), which does not reach a package.
            swiftSettings: [
                .enableUpcomingFeature("MemberImportVisibility"),
                .treatAllWarnings(as: .error),
            ]
        ),
        // The client's own tests, on the JVM-equivalent of the Android suite: plain logic, no UI, no
        // simulator. What is tested here is what the CLIENT decides, the page↔date mapping, the
        // zoom clamps, the all-day overflow rule, the localised copy. The core's layout has its own
        // Rust tests; this is the multiplication and the arithmetic on top of it.
        //
        // `MailcalKitTests`, not `MailcalUITests`, which is what it was called and what it reads
        // as: an Xcode UI-testing bundle now exists (clients/apple/UITests), and two targets whose
        // names differ by which one means "tests of MailcalUI" and which means "tests through the
        // UI" is a trap with no upside.
        .testTarget(
            name: "MailcalKitTests",
            dependencies: ["MailcalUI"],
            swiftSettings: [
                .enableUpcomingFeature("MemberImportVisibility"),
                .treatAllWarnings(as: .error),
            ]
        ),
    ],
    // Stated rather than left to the tools version's default, so a later bump cannot move it
    // silently: this package is checked under Swift 6 strict concurrency, warnings included.
    swiftLanguageModes: [.v6]
)
