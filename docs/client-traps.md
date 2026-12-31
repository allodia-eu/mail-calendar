# Client traps

Platform behaviour that looks like a bug in our code and is not, or looks correct and is not. Each
entry gives the symptom, the cause, and the fix or how to prove it. Read the section for your
platform; [Bindings](#bindings-every-client) applies to all of them.

These are not conventions. The rules a client must follow are in
[`AGENTS.md`](../AGENTS.md) → "Client conventions", and the per-surface contracts are the table in
that same file.

## Bindings (every client)

- **A `*/` inside a Rust doc comment on a UniFFI-exported item breaks the generated Kotlin.**
  UniFFI copies doc text into Kotlin's `/** … */` blocks, so the first `*/` closes the comment and
  the rest becomes top-level Kotlin. Only `:app:test` fails, deep in the 20,000-line generated file,
  with `Parameter name expected`; `mailcal-bindings`, `cargo doc`, Swift and C# (which take `///`)
  are all fine. Describe the sequence rather than typing it (a wildcard media type, for example).
- **The C# bindings PascalCase every field, and nothing outside a Windows host compiles the code
  that reads them.** `mailcal-bindgen-cs` emits `PasswordAlsoWorks` where Swift and Kotlin keep
  `passwordAlsoWorks`, so a name copied from another client compiles there and fails here.
  `Mailcal.Tests` links no WinUI type, so `clients/windows/Mailcal/` is invisible to it and to
  `cargo xtask gate --clients` on another host: CI is the first reader. Read the name from the
  generated files in `clients/windows/Generated/`, not the sibling client, and grep a new
  file for a lowercase member access, which here is always a namespace or a mistake.
- **An enum variant may not share its name with a field of another variant, in C#.**
  `mailcal-bindgen-cs` makes each variant a nested record and each field a property, so a variant
  `Account` beside variants carrying an `account` field is two members called `Account` (CS8866).
  Swift and Kotlin accept it; on Linux only `Mailcal.Tests` shows it. Name the family for what it is
  (`AccountPage`). Likewise a new record or enum named like a type a client declares itself
  (`UseNote`, `UseSwitch`) breaks C# (through its `using`) and Swift (through the module import):
  grep `clients/` for a name before the core takes it.

## Android

- **In a top-level `fun MainActivity.Foo()`, `this@MainActivity` does not resolve to the receiver.**
  An extension function's receiver label is the *function's* name, `this@Foo`. Inside a class
  member `this@MainActivity` works, so moving code into `internal fun MainActivity.…` extensions
  (how `MainActivity` stays under 500 lines) breaks it. The compiler catches it; the JVM suite never
  gets that far. Second cost of the same move: a `private` test fixture made `internal` is visible
  to the whole package, and generic names (`NOW`, `block`, `page`) collide; prefix them for their
  file.
- **In the Android composer's WebView, viewport units compute to `0px`.** Compose lays an
  `AndroidView` out *after* the page loads, so Chromium fixes the layout viewport at zero height and
  `100vh` / `100%` silently do nothing. Size from `document.documentElement.clientHeight` and
  re-measure on `resize` (`fillViewport` in [`editor.html`](../clients/composer/dist/editor.html)).
  Robolectric has no renderer, so the JVM suite cannot see a WebView layout bug; prove it against a
  real WebView (`adb forward` to `webview_devtools_remote_<pid>`, then CDP `Runtime.evaluate`).
- **The Android reading WebView never scrolls; the page around it does.** It is laid out at the
  message's full height, measured by an unbounded Compose scroll
  ([`ReadingPage.kt`](../clients/android/app/src/main/java/eu/allodia/mailcal/ReadingPage.kt)). So
  its `scrollY` and scroll listeners read zero, a nested-scroll hand-off from it has nothing to hand
  off, and the reader's place is the page's `ScrollState`. A WebView in a scroll of its own stops
  every fling at the message's top.
- **Compose draws an `AndroidView` unclipped, and a WebView paints past its bounds.** Until
  it has a frame of its document, a WebView fills its whole canvas clip with its background colour.
  In the reading page that clip is the page's, so unclipped, the header blanks as a message opens.
  Draw every WebView through `hostedWebView()`
  ([`HostedWebView.kt`](../clients/android/app/src/main/java/eu/allodia/mailcal/HostedWebView.kt)).
- **`rememberSaveable(key)` restores by its place in the composition and ignores its key.** Under a
  `SaveableStateProvider` with one fixed key, the state saved when the Android reader leaves one
  message is handed to the next one opened: its scroll position, its remote-images choice. Key the
  provider by the message
  ([`ReadingTabState.kt`](../clients/android/app/src/main/java/eu/allodia/mailcal/ReadingTabState.kt)).
- **An Android screen with a text field pads for the keyboard itself.** The app is edge-to-edge, so
  the keyboard covers what is below the field and the page cannot scroll to the button under it.
  Put `imePadding()` on the screen's column, after any `systemBarsPadding()` and before its
  `verticalScroll`. It is the one adjustment only because `MainActivity` is `adjustResize`: a pan
  on top subtracts the keyboard twice. Inside the tab scaffold, whose padding already clears the
  navigation bar, consume it (`consumeWindowInsets`) or the bar is subtracted twice. A floating
  `Dialog` is adjusted by the system and a `ModalBottomSheet` pads itself; a dialog with
  `decorFitsSystemWindows = false`, like the composer, is a screen again. Robolectric opens no
  keyboard: prove it on a device by focusing the field and scrolling to the last control.
- **`adb reverse` survives airplane mode, so an Android emulator cannot go offline by itself.** The
  harness is reached through that tunnel, not the device's network, so a send in airplane mode
  succeeds and nothing queues while the core is told it is offline: it looks like "the Outbox does
  not work", and an offline test passes for the wrong reason. Stop the harness container **as
  well**.

- **`KeyStore.containsAlias` answers false when the Keystore failed, not only when the key is
  absent.** Code that generates a key when it says so (`MasterKeys.getOrCreate`, and Tink's own
  helper) then replaces the key and destroys everything sealed under it. Ask `getKey`: null means
  there is no such key, and every failure throws. `SharedPreferences` has the same shape: a file it
  could not read is an empty one, for the life of the process. A `commit` that returned false is
  still what it answers from then on, and removing a name it does not hold writes nothing.

### Interaction quality is not testable from a chair

- **A synthetic swipe cannot reproduce the bugs that matter.** `adb input swipe`, and any test that
  waits for the UI to settle, tests the case that already worked. Failures live where a *hand* goes:
  a finger arriving while the previous gesture's animation is still running. Reproduce it in a JVM
  test by taking the clock from Compose (`mainClock.autoAdvance = false`) and delivering the next
  gesture one frame later.
- **The two obvious performance instruments answer confidently wrong.** `gfxinfo`'s "Janky frames %"
  is a ratio over two different denominators, and `mpdecimate` over a `screenrecord` rates a fixed
  build worse than a broken one (the recorder caps at 60fps and perturbs the app). Measure the **gaps
  between frames during motion** from `dumpsys gfxinfo <pkg> framestats`, on a **release** build.
  Record video to see behaviour; measure timing with framestats.
- **On some touchscreens a resting finger never goes quiet, and a Compose pointer timeout never
  fires.** The panel reports the finger every frame with only its contact size changing, Android
  delivers each report as a move at the same position, and `withTimeoutOrNull` in a pointer scope
  fires only after 8ms without an event. A long press that waits on the timeout alone works on one
  phone and never happens on the next (the Galaxy S24 Ultra reports 121 times a second; the
  Note 20 Ultra goes quiet). Close the window on the pointer clock as well, as the calendar's
  `HoldWindow` does
  ([`CalendarSurfaceGesture.kt`](../clients/android/app/src/main/java/eu/allodia/mailcal/CalendarSurfaceGesture.kt)).
  Robolectric hands the timeout its silence whatever the event spacing, so a JVM gesture test passes
  either way. Prove it on the device: `adb shell getevent -lt /dev/input/eventN` (the touchscreen)
  during a hold shows the stream, and the `MailcalCal` trace shows what the grid decided the finger
  was.
- **The developer's phone holds their real mail and diary.** A horizontal `input swipe` on the mail
  list is a swipe *action* and archives real messages: assert the right screen is showing before
  every injection, and `svc power stayon usb`. A signature mismatch on install is a *safe* failure;
  "fixing" it with `adb uninstall` deletes their accounts and store: ask first. When tracing against
  real data, log counts and durations, **never** content.

## Apple

- **A vertical `ScrollView` does not hold its content to the screen's width.** One child that
  takes its ideal width (a `.fixedSize()` view, a menu picker showing a long account address)
  widens the whole page, which is then centred and cut off at both edges. It shows only with long
  data or a long language, so an English showcase never sees it. A page of settings is a `Form`
  with `.formStyle(.grouped)` (`SettingsForm` in
  [`SettingsList.swift`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/SettingsList.swift)),
  which holds every row to the width by construction; `SettingsFitTests` checks every category in
  Dutch and German. Two things follow from a `Form`:
  - **An iOS menu `Picker` ignores `.lineLimit` and `currentValueLabel`'s line limit**: UIKit
    draws its value, and a long one wraps to three lines and outgrows the row. `ControlPicker`
    draws a `Menu` holding the picker inline, with its own one-line label cut in the middle.
  - **A `Form` draws its rows lazily.** A row's `.task`, `.onAppear` and `.onDisappear` run as it
    scrolls in and out, and a `.sheet`, `.alert` or `confirmAlert` on a row that is off screen is
    not presented. Put a presentation on the `Form` or on the row whose control raises it, never on
    a `Section` (which may hand it to each of its rows).
- **A SwiftUI `Menu` is not a `Button` with a menu attached, and a row of buttons shows it.** Its
  height follows neither `.buttonStyle(.bordered)`, a `.frame` on it or its label, nor
  `.menuStyle(.button)`, so beside real buttons it is shorter. It has no finite ideal *width*, so
  inside a `ViewThatFits` it traps with `EXC_BREAKPOINT` in `_FlexFrameLayout.commonPlacement` on
  the pane's first layout, which reads as a crash on opening a message. Use an ordinary `Button`
  that presents a `.popover`
  ([`ReadingView.Overflow.swift`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/ReadingView.Overflow.swift)).
  To match heights, an icon-only button among labelled ones needs a title that lays out and does not
  draw: a labelled button is as tall as its title's **line box**, and `.labelStyle(.iconOnly)`
  removes the title from layout. Only a screenshot sees this.

  ⚠️ **A `.frame()` whose bounds are all `nil` is still an unbounded `_FlexFrameLayout`**, and in a
  `ViewThatFits` candidate it fails without a crash: macOS logs `app finished launching` and
  stops, with no window and no crash report, which reads as a broken launch or an off-screen window.
  Carry a per-platform size in something bounded (`iconBox` in
  [`ReadingView.swift`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/ReadingView.swift)),
  never in a frame that is a no-op on the other platform.
- **A SwiftUI `listRowBackground` on anything but the row is dropped in silence.** It is read off
  the `List`'s own child, so one applied inside an `HStack` that is that child draws nothing. Flat
  rows light correctly, so the modifier looks proven while every nested row (a chevron beside a
  button, as in the folder pane) shows no highlight. Apply it to the row
  ([`sidebarRowHighlight`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/Mailcal.Sidebar.swift))
  and check a nested row on screen; no suite sees this.
- **On the Mac, a SwiftUI `List` whose rows begin with a condition walks itself for every row.** Apple asks for a
  constant number of views per element ([`ForEach`](https://developer.apple.com/documentation/swiftui/foreach)):
  an `if` or `switch` outermost in a row makes it unknown, and the list then passes all the rows
  before one to reach it, for each row, on every change. A mail list of 1,200 rows held the main
  thread for two seconds per page, and again for each sync progress update. Put the condition inside a
  stack, and what the list reads off the row (`swipeActions`, `itemProvider`, `listRowBackground`,
  `tag`) outside it: a drag put on a view inside the stack is lost without a word. `LongListTests`
  counts the reads and drags the rows. The list on iPhone and iPad does not walk.
- **A SwiftUI `.clipped()` crops the drawing, not the hit testing.** A view slid out of its frame
  with `.offset` and clipped still takes every press, while the accessibility tree, `isHittable` and
  a screenshot all report the control underneath as working (the invitation card's day preview lay
  over Accept, Maybe and Decline). A clipped picture takes `.allowsHitTesting(false)`. For an
  interactive one, press what lies beside it with a real pointer, off the label
  ([`InvitationAnswerTests`](../clients/apple/UITests/InvitationAnswerTests.swift) does).
- **A SwiftUI `.frame(maxHeight: .infinity)` fills, but it does not cap.** With no `minHeight` it
  answers with its content's height when that is taller than the offer, the answer climbs through
  `HSplitView` to the window root, and SwiftUI centres an overflowing root: one tall pane (an
  invitation card, a composer with many files) slides the command bar under the title bar and drops
  the sidebar's pinned rows off the bottom. A standalone `NSHostingView` does not reproduce it.
  Every pane takes
  [`macPaneHeight()`](../clients/apple/Packages/MailcalKit/Sources/MailcalUI/Mailcal.PaneBounds.swift),
  a frame with both bounds, and a window root bounds itself the same way. Prove it in the app at the
  window's minimum size with a tall invitation open: New Mail and Settings must not move.
- **Each column of a `NavigationSplitView` reports its own `horizontalSizeClass`.** An iPad's list
  column answers `.compact` while the window is regular, so a "phone layout?" test written in a row
  decides the opposite of one in `ContentView`, and the bug shows on iPad only. Read it at the view
  that owns the window and pass it down: `ContentView.hasReadingPane`.
- **On iOS/iPadOS a `sheet` or `fullScreenCover` does not follow the app's light/dark setting.** A
  modal copies the presenter's `preferredColorScheme` once, at presentation, so the Appearance
  picker's own screen keeps the old scheme. Restate the scheme on the presented content as an
  **explicit** value, never `nil`: `nil` leaves it on what it last resolved, so "Use system setting"
  repaints once and then ignores the host. Hand over ContentView's `windowScheme`. macOS needs none
  of this. Neither `swift test` nor the UI suite sees colour; prove it on a simulator whose own
  appearance is the *opposite* of the one under test, driving the picker with `idb` and flipping the
  host with `xcrun simctl ui <udid> appearance light|dark`.
- **An iPhone's main thread has 1 MB of stack and a simulator's has 8, and a debug build of a
  SwiftUI view can use most of the first.** At `-Onone` a getter returning `some View` keeps its
  value on the stack, sized at run time, so a small-looking prologue hides a frame of hundreds of
  KB; a getter whose value is the whole app (`ContentView.body`, `mainView`) took about 900 KB. The
  phone crashes at launch with `EXC_BAD_ACCESS` in a "Stack Guard" region, in an innocent deep call;
  every simulator run passes. Measure by attaching `lldb` on a simulator, breaking in the crashing
  function and subtracting consecutive frames' `sp`; `pthread_get_stackaddr_np` minus `sp` is the
  depth a device must hold. An `AnyView` at the top of the tree (`ContentView.baseLayout`) moves the
  value to the heap.
- **`NSExtensionContext.open` asks the HOST to open the URL, and Finder does not.** Sharing from
  Finder runs the Share Extension to completion, stages the file, reports success and never
  launches the app, silently ([`os-integration.md`](os-integration.md)). The same URL through
  `open(1)` launches it, which rules out an unregistered scheme. macOS calls
  `NSWorkspace.shared.open` from the extension instead (allowed for a URL in a sandbox); iOS keeps
  the context call, where the host is UIKit's share sheet.
- **On the Mac, `ASWebAuthenticationSession.cancel()` can leave the browser's prompt up.** A browser
  that first asks whether the app may use the host "to Sign In" (Brave does) keeps that prompt on
  screen after a cancel, and the completion arrives only when the person answers. It is cosmetic
  (Continue then opens no sign-in), and holding the session until then changes nothing. An idle account page beside that prompt is not a sign-in still
  running: the log line `account sign-in: the sign-in no longer waits on the browser` says the
  session closed.
- **On iOS, WebKit raises the edit menu for a tap on the caret only.** In the composer a second tap
  anywhere else, even in the page's space above the first line where the first tap placed the
  caret, raises nothing, so a UI test never sees Paste and reads like a pasteboard that did not
  reach the app. It does reach it, on a headless simulator too: the keyboard's bar offers "Paste
  from" the runner. Tap the caret itself (`ComposerPasteTests` measures it off the line below).
- **iOS's "Save Password?" sheet covers the app after a form with a password goes away**, and
  takes every tap until it is answered, while the test agent, which acts in process, still reads
  and presses the screen beneath it. So a UI test passes its presses and then fails a swipe or a
  Back tap far from the cause. On an iPhone it comes within seconds and XCUITest finds it in the
  app's tree (`sheets["Save Password?"]`); on an iPad it waits for the app's next presentation and
  XCUITest cannot read it at all ("failure to get hierarchy for remote element"). The offer is kept
  on purpose ([`onboarding.md`](onboarding.md)); `SeparateServerFormTests` answers it.
- **WebKit keeps a removed `WKWebView` alive while it is first responder, until its page answers.**
  A composer whose body had the caret is released only once its WebContent process replies to
  what was asked of it last: within milliseconds on an idle machine, after seconds on a loaded one,
  and clearing the first responder first changes nothing. No bound in our code shortens it, so a
  test that awaits a composer's release puts the caret outside the body (`ComposerCloseReadTests`)
  or allows for that wait (`ComposerReleaseTests`); a reply puts the caret in its body as it opens.
- **Closing a menu that AppKit opened ends a `swift test` run, with exit status 0.** The tests after
  it are never reported, so the run reads as green. A MailcalKit test about a menu draws and
  announces one itself (`TestAgentMacTests`); a real menu is checked against the running app.
- **On the Mac's file keychain, a save never raises the Allow/Deny dialog; a read of the value does.**
  `SecItemUpdate` by a program that does not own the item succeeds without one (an item's `encrypt`
  is open to any application, and only `decrypt` names the owner), and `SecItemAdd` makes a new item
  with no access list to ask about. What can ask during a save is a locked keychain, whose dialog has
  Cancel.
- **`errSecAuthFailed` from a save can mean that the keychain is locked and nobody was asked.** Both
  calls return it on a locked keychain with interaction disabled, so it does not count as declined.

## Windows

- **A `DispatcherTimer` can tick after `Stop()`.** A tick already queued is delivered, so work that
  the stop was meant to call off still runs. The tick checks that what it was started for still
  holds ([`SearchField.Settled`](../clients/windows/Mailcal/Services/SearchField.cs)).
- **A keyboard accelerator names its key in a tooltip over its owner.** With
  `KeyboardAcceleratorPlacementMode` left at Auto, resting the pointer on the element that owns a
  `KeyboardAccelerator` raises the framework's word for the key ("Delete", "Ctrl+,") wherever no
  tooltip of the element's own takes its place. An accelerator scoped to a list or to the window's
  root therefore trails that word across every row, or the calendar grid. Set the owner's placement
  to `Hidden` and name the shortcut where a control offers it
  ([`MainWindow.SettingsShortcut.cs`](../clients/windows/Mailcal/MainWindow.SettingsShortcut.cs),
  [`CalendarHoverTests.cs`](../clients/windows/Mailcal.UiTests/Suites/CalendarHoverTests.cs)).
- **A WinUI button with no label stands at its glyph's height, not its row's**, because the default
  style *centres* content: 54px against 64px at 200%. Set `VerticalAlignment="Stretch"` on it, which
  follows the tallest button through text scaling (the same shape as the SwiftUI `Menu` under
  Apple). On a narrow pane the labels collapse and every button matches **by accident**, so a test
  must force the labelled width and say so when it cannot
  ([`ReadingActionRowTests.cs`](../clients/windows/Mailcal.UiTests/Suites/ReadingActionRowTests.cs)).
- **A WinUI `RadioButtons` group drops a choice made before it has loaded.** Its buttons are laid out
  and answer automation first; the group listens to them, and marks its own `SelectedIndex`, only
  once its inner `ItemsRepeater` raises `Loaded`, on the next frame. A button selected in between
  draws itself checked and `SelectionChanged` never fires, or the group puts its old choice back. No
  person can do it, since the frame is drawn after `Loaded`, but code and tests can. The test agent
  reports such a button as not `enabled`
  ([`TestAgent.Describe.cs`](../clients/windows/Mailcal/Services/TestAgent.Describe.cs)), and a suite
  that reads which button is chosen waits for it.
- **`Path.GetInvalidFileNameChars()` answers differently per host, and `Mailcal.Tests` is not a
  Windows assembly.** On Linux it returns `/` and NUL alone, so `:`, `*`, `?` and `\` pass, and the
  gate runs the plain `net10.0` suite on any host. Name the reserved set explicitly. Any `Path`,
  `Environment` or culture API answers for the host, which in that assembly is not the product's.
- **A `MailboxModel` partial that disagrees about accessibility is reported as a broken
  `MainWindow.xaml`.** C# rejects the class (`CS0262`), its types vanish, and the XAML compiler
  lists a dozen `WMC0001: Unknown type` lines for untouched views. Read the first error.
- **`Application.Current.Resources` answers with the desktop's theme, not the element's.** The
  appearance setting is applied to the content root (`MainWindow.Theme.cs`), because
  `Application.RequestedTheme` can be set only once, before content exists, which would make "Use
  system setting" need a restart. So a brush read from `Application.Current.Resources` in code
  follows the *desktop*: light-pinned over a dark desktop gives near-white text on a light card. It
  renders cleanly, so no screenshot or automation assertion notices, and capture runs, which pin an
  appearance, hit it hardest. XAML's `{ThemeResource}` resolves per element and is right.
  `ThemeDictionaries["Light"]` does not help: a `ResourceDictionary` answers for the live theme.
  Read `FrameworkElement.ActualTheme` and the colour from
  [`ThemePalette`](../clients/windows/Mailcal/Services/ThemePalette.cs), and redraw on
  `ActualThemeChanged`.
- **An unregistered notification platform does not fail a click, it kills the process.** A launch
  that is a click builds `AppNotificationActivatedEventArgs` inside
  `AppInstance.GetCurrent().GetActivatedEventArgs()`, which needs
  `AppNotificationManager.Register()` to have run. Without it the runtime **fails fast**
  (`0xc0000409`, faulting module `Microsoft.WindowsAppRuntime.dll`) before `Log.Init`: an empty log,
  a WER entry, a spinner that blinks once, and every other launch healthy. `Program.Main` registers
  **above** the line that reads the activation; what a click does is installed later, from the
  window ([`NewMailNotifier.cs`](../clients/windows/Mailcal/Services/NewMailNotifier.cs)). A host
  whose notification setting reads `Unsupported` fails the same way **with** the registration: the
  GitHub Windows runner logs `notifications: registered, system setting Unsupported`. Nothing is
  posted there, so no real click can happen, but a faked launch finds the failfast and blames the
  ordering.
- **Registering for notifications on the UI thread pumps it, and work already queued runs early.**
  `Register()` is a COM call, and on an STA thread it dispatches waiting messages. From `OnLaunched`
  that let the first account's connect continuation run before the content had a `XamlRoot`, and
  prompts died with "This element does not have a XamlRoot", nothing naming notifications.
  Registration now sits in `Program.Main`, before `Application.Start`, with nothing to pump. The
  caution holds for any COM or WinRT call between constructing a window and activating it: queue it
  at `DispatcherQueuePriority.Low`, which runs after layout.
- **An unpackaged app must hand its notifications a display name.** The parameterless `Register()`
  has no manifest to read from, so the shell heads the mail with the executable name ("Mailcal")
  and a blank icon. Use the overload with a display name and icon URI; packaged builds take the
  parameterless call.
- **A packaged Windows build raises no notification unless its manifest declares the activator.**
  Packaged, `Register()` looks for the COM server the package declares and throws `E_FAIL` ("No COM
  servers are registered for this app"); unpackaged, it registers one itself. Every UI suite runs
  unpackaged, so the only sign is `notifications: could not register (COMException 0x80004005)` in
  a packaged build's log. The declaration is in
  [`Package.appxmanifest`](../clients/windows/Mailcal/Package.appxmanifest), held by
  `test_msix_manifest`.
- **A WinUI window's content has no `XamlRoot` while the window is being constructed, and a dialog
  shown on one kills the process.** `ContentDialog.ShowAsync` throws
  `ArgumentException("This element does not have a XamlRoot")`; from an `async void` handler that
  is an unhandled exception and the process dies, from a discarded `Task` the prompt is silently
  lost. It is a race: a prompt raised by a **core signal** is subscribed in `MainWindow`'s
  constructor, and a fast connect (local server, cached snapshot) wins about one launch in five. It
  needs the question **unanswered**, so once answered it never recurs. Repro:
  `scripts/dev/harness.sh reset`, or delete `default_mail_app_offer` from the dev store's
  `preferences.toml`, and launch. Wait for `FrameworkElement.Loaded` and treat "no root" as
  **wait**, never "no", since a once-only prompt dropped is spent. `DialogHelper` refuses and logs an
  unrooted dialog, which stops the crash but not the lost question; the rule is
  `DefaultMailApp.WhenToAsk`
  ([`DefaultMailApp.cs`](../clients/windows/Mailcal/Services/DefaultMailApp.cs)), WinUI-free so
  `Mailcal.Tests` can state it.
- **The Windows App SDK's `ApplicationLanguages.PrimaryLanguageOverride` refuses the empty
  string**, in both build shapes, although `Windows.Globalization`'s override takes it as "none".
  Set from `App`'s constructor, it ends the process in `Application.Start` with 0xC000027B in
  `Microsoft.UI.Xaml.dll`, the log stopping at the session marker. Every UI suite and showcase pins
  English, so only "follow the system" on a fresh install meets it; `SystemLanguageTests` is the
  launch that does ([`LanguageStore.cs`](../clients/windows/Mailcal/Services/LanguageStore.cs) says
  what is set instead).
- **A WinUI window that handles its own `Closed` or `AppWindow.Closing` is never collected.** The
  native window holds the handler delegate by COM reference and the delegate refers back to the
  window, so the window, its content, view model and `WebView2` element outlive the close. Handlers on
  elements inside the window hold nothing; only the window-level ones leak. Nothing
  shows on screen, and the `msedgewebview2.exe` count stays flat because the renderer still exits.
  The tell is `gcroot` in `dotnet-dump` finding no managed root for an object that survives every
  collection. Unsubscribe inside `Closed` (`WindowChrome.Dress` does for every window it dresses) or
  take the window from the handler's `sender` rather than capturing it;
  `Mailcal.UiTests/Suites/ReleaseProbeTests.cs` counts what a close leaves held.
- **A window with a WinUI `TitleBar` that is destroyed while active can end the process.** The
  destroy deactivates it, and `TitleBar::OnInputActivationChanged` runs inside the destroy: it asks
  for the window's id, finds the content detached, and drops its `InputNonClientPointerSource`,
  whose release calls `DestroyWindow` from within `Microsoft.UI.Input`'s message handling, which
  fails fast (`0xC0000602`, `WindowsMessageDeliveryAdapter`): no line in the log at all. With `cdb`
  attached and `ExtendsContentIntoTitleBar` off on the Settings window, that ends the app within a
  few closes. On CI the Settings window's close ended the app a few runs in a hundred with
  `unhandled on the XAML thread: COMException (0x80004005)` and no frames as the log's last line,
  the same close with no frame of ours; the job keeps a dump of the next one. It needs the
  window active at the close, which a click on ✕, Alt+F4 and the UI suites' `WM_CLOSE` all leave it.
  `WindowChrome.Withdraw` hides every window first thing in `Closed`, so it is deactivated
  while intact.
- **A window extended into its title bar leaves about fifty GDI objects behind when it is
  destroyed**, and a process may hold 10,000: the 239th Settings window failed with
  `OutOfMemoryException` in `set_ExtendsContentIntoTitleBar`. It is the Windows App SDK's
  windowing, not XAML: a bare `AppWindow` with `TitleBar.ExtendsContentIntoTitleBar` leaks about
  forty, the same window not extended none
  ([microsoft/WindowsAppSDK#7018](https://github.com/microsoft/WindowsAppSDK/issues/7018)). Removing the `TitleBar` control,
  skipping `SetTitleBar`, hiding first, clearing the non-client regions or un-extending in
  `Closed` changes nothing. So the Settings, reading and composer windows are never destroyed
  before the app exits: a close hides the window and it is shown again for the next open
  ([`ReusableWindow.cs`](../clients/windows/Mailcal/Services/ReusableWindow.cs)). A kept window
  meets a trap a destroyed one never did: a WebView2 closed with anything unfinished (its
  creation, a `NavigateToString` not yet started or still loading, an `ExecuteScriptAsync` or
  `AddScriptToExecuteOnDocumentCreatedAsync` awaiting its answer) posts itself a message
  (`WM_USER+1`) that arrives after the close, and its window procedure reads freed memory, an
  access violation in `EmbeddedBrowserWebView` with no frame of ours and no line in the log.
  Destroying the window took that message with it. Every WebView2 in these windows is closed
  through [`WebViewRelease`](../clients/windows/Mailcal/Services/WebViewRelease.cs), which every
  navigation and call of the app's goes through: it closes once all of them have finished, never
  from inside one of the view's own event handlers. The usual case is a composer closed as soon
  as its fields appear: its editor is still being seeded, which is a chain of script calls after
  the load, and a closing editor refuses any further call. A reading view's print page has a
  release of its own, which its print closes once the job is done, never the view's teardown.
  `AppWindow.SetIcon(path)` also loads an icon per call and never frees it (three GDI objects and
  one USER object), so `WindowChrome.SetAppIcon` loads the brand icon once. The tell is
  `GetGuiResources` on the app's process climbing with every window opened and closed.
- **A closed WinUI tree is given back on a rendered frame, and an idle window draws none.** A wrapper
  finalised off the UI thread queues its release, and XAML drains that queue
  (`UIAffinityReleaseQueue`) only inside a frame. Event arguments are such wrappers, and focus
  arguments name elements: a composer discarded with focus in To is held by the `LosingFocus`
  arguments until something draws. So a collection in an idle window reports a leak about one run
  in four: no managed root, `RefCounted` handles on the composer's controls, freed by the next caret
  or hover (a programmatic focus on a button does not draw). The release probe requests frames
  (`CompositionTarget.Rendering`), which a GitHub runner does not draw, so `ReleaseProbeTests` also
  moves the pointer between two rows while it waits; a handler on a native object holds through
  both.
- **WinUI's `FocusManager` static *moves* act on whichever element holds focus now, which may be in
  a different window.** In `TryMoveFocus(direction, new FindNextElementOptions { SearchRoot = other })`
  the search root bounds only where the next element is sought; the move starts from the focused
  element, so it focuses, and **activates**, the window the reader was in. That put a new reading
  window behind its mailbox on every open. Name the element: `FindFirstFocusableElement(root)` then
  `TryFocusAsync(element, …)`.
- **A window opened from inside a pointer gesture is put behind again by the rest of that gesture.**
  `DoubleTapped` fires mid-press, so the list then focuses the row under the pointer, `SetFocus`
  activates the mailbox, and it climbs back over the new window 31 to 41 ms later. The context
  menu's route is clean because an invoke leaves no press behind. Show the window one dispatcher turn
  after it is asked for; its work (minting a reader, starting a fetch) can start at once. The log's
  tell is a `code` activation of the main window with every bound collection reading "never".
- **Creating a WebView2 takes the foreground off the window it is in.** About 100 ms into
  `EnsureCoreWebView2Async` the main window activates itself, so a second window that just took the
  front loses it: 2 to 4 times in 25 opens under CPU load, rarely when idle, no frames of ours on the
  stack. Four candidates are ruled out by measurement; do not re-investigate them without new
  evidence: the window's own focus call (suppressed, same rate), the bound collections (all read
  "never" at the activation), the `WEBVIEW2_TEMP_PARENT` top-level window (removed by initialising
  only into a loaded tree, same rate), and the pointer over the main window (parked in a corner at
  the press, same rate). It is the toolkit's; the shell puts the window back
  (`MainWindow.ReadingWindows.cs`).

  ⚠️ **`FocusState.Pointer` and `InputDevice` name the last input device, not the cause.** This
  activation's focus move reports `Pointer by Mouse` with the cursor parked and no press. Only a
  change that moves the RATE is evidence. The label is right when a press really caused the move
  (it found the gesture trap above): believe it once an experiment confirms it, never alone.
- **`Process.MainWindowHandle` is whichever top-level window Windows hands back**, not the app's
  main window. With a reading window open, a helper resolving through it searched the wrong UI
  Automation tree and reported the message list missing. Enumerate the process's top-level windows
  and pick the one you mean.
- **UI Automation drops `&` from a window's name, and `GetWindowTextW` keeps it.** `Allodia Mail &
  Calendar` has the UIA name `Allodia Mail  Calendar` (two spaces), so comparing a UIA `Name` with
  the real title never matches, silently. Normalise both sides, or match on the window handle.
- **A Save As ignores a name put in through UI Automation where Windows hides file extensions**,
  its default and a CI runner's. The box opens on `report`, takes the path through
  `ValuePattern.SetValue` and reads it back, yet Save writes `report.csv` into the folder the dialog
  opened on (Documents): the dialog takes only a name it saw typed. A machine that shows extensions
  passes. Type at least the last character
  ([`SaveDialogs.cs`](../clients/windows/Mailcal.UiTests/Driver/SaveDialogs.cs)).
- **A `NavigationViewItem` opens only what it already holds, and cannot be told twice.** It
  realises children when `IsExpanded` turns true, so a row on screen opened while empty moves its
  chevron and nothing else; children attached later stay hidden under an open chevron until the
  row is shut and reopened. Re-assigning `true`, or shut-then-open in one turn, does nothing. A
  folder found mid-sync and a return from the calendar both reach it. Two things hold the first two
  levels: **attach a row's children before opening it, and open it on the next layout pass** (a
  low-priority `DispatcherQueue` turn); and **never empty a row that is on screen** (leaving mail
  shuts each account row instead of clearing it). A third level still opens empty
  ([`folder-pane.md`](folder-pane.md) → Known gaps).

  ⚠️ **The oracle is tree containment, not the picture and not the row's own state.** The row
  reports `ExpandCollapseState = Expanded` and draws the chevron throughout, and bounding boxes
  carry no indent (WinUI indents inside the presenter). Walk the row's descendants for
  `ControlType.ListItem`, scrolling first: the pane virtualises, so an off-screen row has no
  children anyway.

## Linux

- **On Linux, hand a URI or a file to the desktop through the portal launchers, never through
  `AppInfo`.** `gtk::UriLauncher` for a URI, `gtk::FileLauncher` for a file
  (`cargo xtask check-desktop-handoff` catches the shapes a grep can decide).
  `g_app_info_launch_default_for_uri` resolves against the desktop's application database, which a
  Flatpak lacks, so GIO falls back through GVFS onto the session bus **synchronously, on the GTK
  main thread**: a sign-in button froze the whole app, its own Cancel included. For a file the
  portal needs a **file descriptor**, which `FileLauncher` sends. It works under
  `build-and-run.sh --host` and fails only in the packaged build; no test can see it. Both launchers
  report failure in a callback: route it through an `AppInput`, as the attachment path does, so a
  flow already waiting is put back. **And the file must be where the portal can pass it on**:
  `std::env::temp_dir()` inside a Flatpak is the sandbox's own tmpfs, and the launch fails with only
  *"The application launch failed"*. Write it under `glib::user_cache_dir()`.
- **On Linux, `ashpd`'s session-bus connection is process-global, so no portal caller may own its
  own Tokio runtime.** `ashpd` caches one `zbus::Connection` in a `OnceLock`, driven by the runtime
  that opened it. Drop that runtime and the connection stays cached without a reader: **every later
  portal call awaits a reply that never arrives**, with no error or timeout, parking the thread
  and whatever it serves. Two services reach the portal: new-mail notifications, and the secure
  store (in a sandbox `oo7` asks `org.freedesktop.portal.Secret` for the keyring key). A keyring
  that **fails** to open seeds the connection and drops its runtime, so the session's first
  notification hangs. Everything goes through
  [`host_runtime`](../clients/linux/src/host_runtime.rs), which owns the one runtime and never drops
  it; `cargo xtask check-portal-runtime` refuses any other.

  **The tell is that it works exactly once.** The process's first portal call succeeds, so a manual
  check or a screenshot passes; the second hangs. Bound a portal exchange nobody waits on, so a
  silent portal costs one pass, not the session (`notifications::post` does). Unlocking the keyring
  stays unbounded: it waits on the desktop's password prompt.
- **On Linux, a keyring search matches items that carry more than was asked for.** One for the real
  accounts finds a debug namespace's too, whose items differ by an attribute more. Compare what each
  item carries (`KeyringItems::matching`).
- **On Linux, one damaged item fails a search of the keyring file.** In a sandbox `oo7` decrypts
  every item a search finds, where the Secret Service returns attributes alone. A search that names
  one account still finds that account (`SecretStore::load`). `oo7` neither replaces nor deletes a
  damaged item: it has to be removed by its place in the file first (`KeyringItems::drop_damaged`).
- **On Linux, a passwordless keyring keeps only the first line of a secret.** gnome-keyring stores
  it as plain text, one unescaped `key=value` line per secret, so a multi-line value reads back as
  its first line and the rest appears as unlabelled stray items. Encrypted keyrings are unaffected,
  so developer machines rarely show it; autologin setups do.
  [`secret_encoding`](../clients/linux/src/secret_encoding.rs) stores every value as one base64
  line. An unencoded config with no newline in it is one this cut short; one the core cannot read
  is logged, raises the notice and is then removed by the client. The stray items (named after the later lines, a TOML table
  giving one called `google`) carry no attributes, so the client leaves them alone; gnome-keyring
  empties them on its next rewrite after a restart, and a person can delete them in Seahorse.
- **On Linux, a notification action that does not start with `app.` cannot start the app.** The
  portal delivers an `app.` action as `ActivateAction` on the app's bus name, which D-Bus answers by
  starting the app from its service file. Any other name is the `ActionInvoked` **signal**, heard
  only by a running subscriber, so a click after the app quits does nothing; and GNOME emits no
  signal for an `app.` action, so the paths never overlap. Both look the same while the app runs,
  the only state a hand check usually tries. The actions are in
  [`ui/notification_click.rs`](../clients/linux/src/ui/notification_click.rs).
- **GNOME collapses whitespace in a notification body, so a line break there is not a line
  break.** `subject\nsnippet` arrives as one sentence, in the banner and the message list; dunst and
  mako honour the break, so a check on one desktop says nothing about another. A two-part body
  carries its own separator ([`notifications.rs`](../clients/linux/src/ui/notifications.rs)), each
  half flattened as the list row flattens it.
- **On Linux, a WebKitGTK view whose page is laid out while the view has no height never paints.**
  On the DMA-BUF renderer the compositor starts a frame on an empty viewport and never finishes it;
  a later height or window resize does not recover it (WebKit bug 332660). The page is in the DOM
  and scriptable, so every page query passes while the screen shows what is behind the view. It
  depends on whether the page commits before the first height, so it looks intermittent. The shape
  is `vexpand(false)` with no height request: give it a height request before it loads. Prove it
  with `WEBKIT_DISABLE_DMABUF_RENDERER=1`, which makes it go away; `test-linux-ui.sh` sets that
  variable, so the UI suite cannot see it.
- **Linux libadwaita rows parse titles _and subtitles_ as Pango markup by default.** Set
  `use_markup(false)` unless the string is deliberately escaped markup. Otherwise a bare ampersand
  renders the row **blank** and a markup-shaped subject is *applied* (`<b>Wire transfer</b>`
  arrives bold): a security gate, not a cosmetic one.

  **Set it with a setter, before the text: the property builder cannot promise the order.**
  `g_object_new` applies properties in its own order, so `.title(…).subtitle(…).use_markup(false)`
  set the subtitle with markup on. The row still reads correctly once the flag flips, but every
  sender or subject with an ampersand has logged `Failed to set text … from markup` into the
  diagnostic log users attach to support requests. Build via `plain_text_row()`
  ([`mailbox.rs`](../clients/linux/src/ui/mailbox.rs)), then `set_title` / `set_subtitle`.

  **Assert on the rendered label, not the property.** `ActionRow::title()` returns what you set
  whatever the label shows. Walk to the `GtkLabel`; for the ordering, capture
  `glib::log_set_default_handler` and assert no `from markup` record. Put the ampersand in **both**
  subject and sender: the builder put `use-markup` after `title` but before `subtitle`, so a
  subject-only fixture stays silent. Keep the GTK widget regression test, and exercise both
  `--account demo` and the Stalwart fixture when changing row rendering.

  **An explicit accessible label *or description* on one of these rows is silently ignored.**
  `AdwActionRow` publishes its title through a `labelled-by` relation and its subtitle through
  `described-by`, and a relation beats the explicit property, so on a row with a subtitle
  `AccessibleProperty::Label(…)` and `AccessibleProperty::Description(…)` change nothing a screen
  reader hears. Supplementary text reaches the user only as the **subtitle**; `Description` works
  only on a row without one, or a plain widget such as `GtkButton`.

  **A row's description is a relation, so it is not in the `description` field.** The AT-SPI dump's
  `description=` column is empty for every row (the card row: `description=''` beside
  `ATSPI_RELATION_DESCRIBED_BY → [label "Keeps your list of mail accounts…"]`), so reading it
  makes a working row look broken. Assert `getRelationSet()` for a row; `--description` is for
  plain widgets (the invitation buttons). GTK has no getter for any of it, so only an AT-SPI run
  (`scripts/dev/test-linux-ui.sh`) can assert it.
- **A key controller on a `GtkEntry` must be in the `Capture` phase to see Return.** The entry takes
  Return for its own `activate`, so a bubble-phase handler (the default) never sees it while Down,
  Up and Escape arrive: arrows move a completion list's selection and Enter moves focus instead of
  accepting. Assert the **phase** (`observe_controllers()` → `propagation_phase()`), since delivering
  a real key needs an event loop.
- **A row belongs in a list box, and one that does not is skipped by the keyboard.**
  `AdwActionRow`, `AdwSwitchRow`, `AdwEntryRow`, `AdwComboRow` and `AdwExpanderRow` are
  `GtkListBoxRow`s. In a plain `GtkBox` a row renders, but `gtk_list_box_row_grab_focus` fails its
  precondition and neither row nor control is ever focused. An `AdwPreferencesGroup` supplies the
  list. `every_row_belongs_to_a_list`
  ([`mailbox_tests.rs`](../clients/linux/src/ui/mailbox_tests.rs)) checks a whole window: call it
  from any widget test that presents one.
- **The arrow keys stop on an insensitive `GtkListBoxRow`.** The cursor steps onto every visible
  row and cannot focus an insensitive one, so that press does nothing, the next carries on, and
  Enter in between activates the row focus stayed on. Tab skips it; only the keyboard finds it. A
  list that keeps dimmed rows walks `move-cursor` itself (`walk_destinations_only` in
  [`folder_dialogs.rs`](../clients/linux/src/ui/folder_dialogs.rs)).
- **A `GtkWindow` closes on no key.** `AdwDialog` closes on Escape; a plain window used as a dialog
  does not. [`modal::new`](../clients/linux/src/ui/modal.rs) binds Escape to `window.close`, so
  build a modal through it.
- **Two windows transient for one parent are siblings, and either can cover the other.** A window
  opened from Settings but parented to the main window drops behind Settings when the person
  returns to the app, and the button that opened it looks dead. Parent a window to the window it was
  opened from (`SettingsWindow::front_or` in [`settings.rs`](../clients/linux/src/ui/settings.rs)).
- **A `GtkButton` emits `clicked` a quarter of a second after it is activated, and a button
  removed in between never does.** `activate` (keyboard and accessibility click) emits at the end
  of a 250 ms timeout, which unrealising the button cancels. The app renders on every input, the
  time-zone poll included, so a view that clears and refills on each render drops presses at random
  and loses keyboard focus, while the tree shows the button enabled. Rebuild a view only when what
  it shows has changed (`AgendaDrawn` in [`views.rs`](../clients/linux/src/ui/calendar/views.rs)).
- **A menu model's items have no name on the accessibility bus.** A `GtkPopoverMenu` built from
  a `GMenu` (`MenuButton::set_menu_model` included) reaches AT-SPI as `menu item` objects with an
  empty name and nothing named under them, so a screen reader reads a menu of blanks; the menu looks
  and works right. Every Linux menu is a `gtk::Popover` of buttons: a choice through
  [`choice_menu`](../clients/linux/src/ui/choice_menu.rs), any other item through
  [`folder_menu::menu_item`](../clients/linux/src/ui/folder_menu.rs), which also gives it the
  regular weight GNOME's menus draw a word in. The search leg of `test-linux-ui.sh` asks AT-SPI for
  a scope's name.
- **A size request or a scroll offset set from a `GtkAdjustment` notification never reaches the
  screen.** `notify::page-size` and `notify::upper` fire inside the viewport's size allocation, after
  the child is placed for this frame. A height requested there is never measured, so a child sized
  from its viewport (the calendar grid, where an hour is as tall as the viewport says) never gives
  `upper` above the page size and has no scroll range. An offset set there is stored, so the
  adjustment reads correct while the grid is drawn where it was. Do both in
  `glib::idle_add_local_once`, after the frame. ⚠️ It looks intermittent: any render that changes
  the height for its own reasons fixes it (changing week, say), so reports describe only the first
  view. The oracle is where the grid is **drawn** (`compute_point` against the scrolled window),
  never the adjustment
  ([`grid_widget_tests.rs`](../clients/linux/src/ui/calendar/grid_widget_tests.rs)).

  A page built afresh can skip the deferral: the viewport places its child by the value it finds at
  its **first** allocation, provided the adjustment has range to hold it, or it clamps to `0`
  ([`redraw.rs`](../clients/linux/src/ui/settings/redraw.rs)).

  Deferring is why a scrolled offset here is kept in **minutes**, not pixels. For the pass before
  the height lands, the viewport measures the *old* day against the *new* size and clamps (grow a
  window past twice its height and the clamp is `0`). Anything recording the offset from the
  adjustment must ignore a move made while the page size differs from the one it last measured, or
  it stores the accident.
- **A GTK window that is in no `GtkApplication` reaches the desktop under the process name.** GTK
  takes a window's Wayland `app_id` from its `GtkApplication`, else from the program name. The
  reading, composer and settings windows are in none on purpose
  ([`reading-window.md`](reading-window.md)), so they arrived as `mailcal-linux`, matched no desktop
  entry, and were filed as a second application without the name or icon, out of reach of the
  same-app window switcher. `glib::set_program_name(APP_ID)` before the application runs fixes
  every such window, X11's `WM_CLASS` included. Only the compositor shows it: `swaymsg -t get_tree`
  on the headless session prints each window's `app_id`.
- **A GLib critical is diagnosed with a backtrace, never by reading widget code.** The check that
  raises it knows nothing about your code, so reasoning from its wording finds the wrong file.
  `scripts/dev/gtk-trace.sh` ([`diagnose-linux-gtk`](../.agents/skills/diagnose-linux-gtk)) gets
  the stack: `test` for the widget suite, `probe` for the running app, `dbus` for a twenty-five
  second stall, which is GIO's call timeout rather than a hang. ⚠️ **The host's toolkit is not the
  one that ships**, and they disagree about focus: a critical in the app need not reproduce under
  `cargo test`, and the suite can raise the same message elsewhere. Confirm the backtrace names your
  site before changing anything, and finish on the shipped toolkit.
- **On Linux, a file the snap or Flatpak is handed shows as 0 bytes and the send fails with
  "Couldn't prepare this message": suspect the desktop's document portal before the app.** A
  sandboxed app reads a picked, dropped or pasted file at the `/run/user/<uid>/doc/<id>/` path the
  document portal exports, and every `xdg-document-portal` that starts unmounts whatever is at
  `$XDG_RUNTIME_DIR/doc` and mounts its own. One started on a private session bus in the real
  runtime directory (a dev script's `dbus-run-session`) takes the desktop's store over, and keeps
  it after its bus is gone: files exported since then resolve to paths that do not exist in the
  sandbox. The tell: `gdbus call --session --dest org.freedesktop.portal.Documents --object-path
  /org/freedesktop/portal/documents --method org.freedesktop.portal.Documents.Info <id>` grants the
  app the file, yet `ls /run/user/<uid>/doc/by-app/<app id>/<id>` finds nothing, and
  `pgrep -a xdg-document-po` lists more than one. ⚠️ Such a session's accessibility bus listened on
  the desktop's `$XDG_RUNTIME_DIR/at-spi/bus` too, and a leaked one unmounts the store and deletes
  that socket as it exits. So stop the leaked sessions first, then `systemctl --user restart
  xdg-document-portal.service at-spi-dbus-bus.service`. Dev scripts start a session bus only
  through [`with-private-bus.sh`](../scripts/dev/with-private-bus.sh)
  (`cargo xtask check-private-bus`).
