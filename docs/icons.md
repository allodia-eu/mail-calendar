# Icons: cross-platform contract

**Scope.** Every glyph a client draws in its own chrome: which one each platform uses for a meaning,
and which icon set it comes from. The app icon and brand art are [`branding.md`](branding.md);
a person's avatar is [`avatars.md`](avatars.md).

**Principle.** A meaning is decided once; the artwork is each platform's own. A Lucide glyph beside
Segoe Fluent in a WinUI pane, or beside SF Symbols in a macOS sidebar, reads as a bug, so the
contract fixes semantic parity, never pixel parity
([`folder-pane.md`](folder-pane.md), rule 10).

## Rules

1. **Where a glyph comes from, in order:** the platform's own set; then the set that platform
   itself sanctions for what its own set lacks; then a drawing of our own on that platform's grid.
   Lucide is the brand's set for the web and design assets and is **never** drawn in platform
   chrome.

   | Platform | Its own set | The set it sanctions | Where the names live |
   |---|---|---|---|
   | Apple | SF Symbols, from the OS | none needed so far | string literals in `MailcalUI` |
   | Android | Material Symbols, copied into vector drawables (Apache-2.0) | none needed so far | `app/src/main/res/drawable/ic_*.xml` |
   | Windows | Segoe Fluent Icons through `SymbolThemeFontFamily`, and WinUI's `Symbol` | [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT); none shipped yet | code points in XAML and C# |
   | Linux | Adwaita, from the GNOME runtime | GNOME's [icon-development-kit](https://gitlab.gnome.org/Teams/Design/icon-development-kit) (CC0-1.0) | [`icons.rs`](../clients/linux/src/ui/icons.rs), and nowhere else |

2. **A vendored glyph is copied verbatim and keeps its own licence.** It is named in
   [`REUSE.toml`](../REUSE.toml) under that licence, so the GPL blanket cannot relabel it, and it
   says where it came from: an Android drawable in its header comment, an icon-development-kit
   file by the commit [`vendor-idk-icons.sh`](../scripts/dev/vendor-idk-icons.sh) pins.

3. **One glyph per meaning within a platform, and one meaning per navigation glyph.** Two Settings
   categories never share a glyph: a sidebar's icons are for finding a row without reading it.

4. **Linux draws every name from one registry, asked of Adwaita.** A name GTK cannot find is not an
   error anywhere in GTK: the widget draws the broken-image glyph and carries on. So every name is
   a constant in `icons.rs`, whose test asks **Adwaita** for each one. It never asks the display's
   theme, because that is whatever the desktop running the test chose, and Ubuntu's Yaru ships
   names Adwaita does not. A glyph Adwaita lacks is bundled and served as `mailcal-…-symbolic`, a
   name no theme ships, so it draws the same on every distribution.

5. **The platform's rendering decides the format, not the set's own.**
   - GTK recolours a symbolic icon by class, not by `fill` or `stroke`: a shape without
     `class="foreground-stroke"` is filled, so a raw stroke-drawn SVG (Lucide, Tabler) renders as a
     solid blob. The icon-development-kit's files carry the classes and draw as they are on the
     GTK 4.22 floor.
   - Adwaita's `legacy/` names are not used: the theme keeps them for older applications, outside
     its current set. Nor is a status glyph drawn at reduced opacity (Adwaita's `mail-read`, which
     means *already read*) used where it would read as a disabled row.
   - WinUI's `ImageIcon` ignores `Foreground`, so an SVG there never follows the theme. A Fluent UI
     System Icons glyph goes in as its font through `FontIcon`, or as path data through `PathIcon`.

## The mapping

A cell names what that platform draws, a lone dash that it draws nothing there, and a glyph the
platform's framework draws (a `NavigationView` chevron, a search box's own icon) is described in
words. On Linux, a `mailcal-` name is bundled: the icon-development-kit file it is served from is
noted beside it, and the two without one are this app's own drawings.

### Folder pane

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Inbox, and All Inboxes | `tray` | `ic_inbox` | `E715` Mail | `mailcal-inbox-symbolic` (own) |
| Drafts | `square.and.pencil` | `ic_edit` | `E70F` Edit | `document-edit-symbolic` |
| Sent | `paperplane` | `ic_send` | `E724` Send | `mail-send-symbolic` |
| Archive | `archivebox` | `ic_archive` | `E7B8` Package | `mailcal-archive-symbolic` (own) |
| Junk | `xmark.bin` | `ic_warning` | `E733` Blocked | `mail-mark-junk-symbolic` |
| Trash | `trash` | `ic_delete` | `E74D` Delete | `user-trash-symbolic` |
| Important, and any other folder | `folder` | `ic_folder` | `E8B7` Folder | `folder-symbolic` |
| All Mail | `tray.full` | — | — | — |
| An account | `person.crop.circle` | `ic_account_circle` (Top level in Move to…) | `E77B` Contact | `avatar-default-symbolic` |
| An account with a notice ([`notices.md`](notices.md) rule 6) | its first notice's severity glyph, below | its first notice's severity glyph, below | `E783` Error, `E7BA` Warning or `E946` Info, by the severity of its first notice | its first notice's severity glyph, below |
| Outbox | `tray.and.arrow.up` | `ic_outbox` | `E898` Upload | `document-send-symbolic` |
| Add an account | — | — | — | — |
| Open / closed tree | `chevron.down` / `chevron.right` | `ic_keyboard_arrow_down` / `ic_keyboard_arrow_right` | the `NavigationView`'s own | `pan-down-symbolic` / `pan-end-symbolic` |

### Navigation

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Mail | `tray.full` | `ic_mail` | `E8C3` Read | `mail-unread-symbolic` |
| Calendar | `calendar` | `ic_calendar_month` | `E787` Calendar | `x-office-calendar-symbolic` |
| Contacts | `person.2` | `ic_contacts` | `E716` People | `x-office-address-book-symbolic` |
| Settings | `gearshape` | `ic_settings` | the `NavigationView`'s own | `preferences-system-symbolic` |
| New message | `square.and.pencil` | `ic_edit` | `E70F` Edit | `mail-message-new-symbolic` |
| Search | `magnifyingglass` | `ic_search` | the search box's own | — |
| Clear the search | `xmark.circle.fill` | `ic_close` | the search box's own | — |
| The search form ([`search.md`](search.md), rule 13) | `slider.horizontal.3` | `ic_filter_list` | `E71C` Filter | `mailcal-filter-symbolic` (`filter`) |
| A recent search, under the field (rule 11) | `clock.arrow.circlepath` | `ic_history` | `E81C` History | `document-open-recent-symbolic` |
| Remove a recent search (rule 12) | `xmark` | `ic_close` | `E711` Cancel | `window-close-symbolic` |
| Show the folders (phone) | `line.3.horizontal` | `ic_menu` | — | — |
| Back | the system's own | `ic_arrow_back` | — | — |
| Jump to newly arrived mail | — | `ic_keyboard_arrow_up` | — | — |

### Reading

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Reply | `arrowshape.turn.up.left` | `ic_reply` | `E8CA` MailReply | `mail-reply-sender-symbolic` |
| Reply all | `arrowshape.turn.up.left.2` | `ic_reply_all` | `E8C2` MailReplyAll | `mail-reply-all-symbolic` |
| Forward | `arrowshape.turn.up.right` | `ic_forward` | `E72A` Forward | `mail-forward-symbolic` |
| Archive | `archivebox` | `ic_archive` | `E7B8` Package | `mailcal-archive-symbolic` |
| Move to Trash | `trash` | `ic_delete` | `E74D` Delete | `user-trash-symbolic` |
| Messages on a light background (the sun, on a dark message) | `sun.max` | `ic_light_mode` | `E706` Brightness | `mailcal-sun-symbolic` (`sun`) |
| Messages on a dark background (the moon, on a light message) | `moon` | `ic_dark_mode` | `E708` QuietHours | `mailcal-moon-symbolic` (`moon`) |
| More actions | `ellipsis` | `ic_more_vert` | `E712` More | `view-more-symbolic` |
| The other answers, beside the default one, on a phone and a tablet | `chevron.down` | `ic_keyboard_arrow_down` | — | — |
| Show / hide the message's details, on a phone and a tablet | `chevron.down`, turned | `ic_keyboard_arrow_down`, turned | — | — |
| Save as a file | `square.and.arrow.down.on.square` | — | — | — |
| Print | `printer` | — | — | — |
| Open an attachment | `arrow.up.forward.app` | — | — | — |
| Save an attachment | `square.and.arrow.down` | — | — | — |
| The body failed to load | `exclamationmark.triangle` | — | `E7BA` Warning | — |
| The app could not open, with a Retry | `exclamationmark.triangle` | — | `E7BA` Warning | — |
| Remote images are blocked | `photo` | — | — | — |
| Nothing selected | `envelope.open` | — | `E715` Mail | — |
| Several messages selected | `envelope.badge.fill` | — | `E8A9` ViewAll | `mail-unread-symbolic` |

### The mail list and its selection

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Flagged | `flag.fill` | `ic_star` | `E7C1` Flag | `starred-symbolic` |
| Has an attachment | `paperclip` | `ic_attachment` | `E723` Attach | `mail-attachment-symbolic` |
| High importance, on a row, the banner and the composer's menu ([`importance.md`](importance.md)) | `exclamationmark` | `ic_priority_high` | `E8C9` Important | `mail-mark-important-symbolic` |
| Low importance | `arrow.down` | `ic_arrow_downward` | `E74B` Down | `go-down-symbolic` |
| Normal importance, on the composer's menu only, where the bar draws icons alone | `arrow.up.arrow.down` | — | — | — |
| Conversation open / closed | `chevron.down` / `chevron.right` | — | `E70D` ChevronDown / `E76C` ChevronRight | the expander row's own |
| A row's actions | a context menu | `ic_more_vert` | a context menu | `view-more-symbolic` |
| Open | `envelope.open` | — | `E8C3` Read | `go-next-symbolic` |
| Open in a window | `macwindow.on.rectangle` | — | `E8A7` OpenInNewWindow | — |
| Mark read | `envelope.open` | — | `E715` Mail | `mail-read-symbolic` |
| Mark unread | `envelope.badge`, `envelope` in the row menu | — | `E715` Mail | `mail-unread-symbolic` |
| Flag | `flag` | — | `E7C1` Flag | `starred-symbolic` |
| Remove the flag | `flag.slash` | — | `E7C1` Flag | `non-starred-symbolic` |
| Report as junk | `xmark.bin` | — | `E733` Blocked | — |
| Report as not junk | `tray.and.arrow.down` | — | `E715` Mail | — |
| Move to folder… | `folder` | — | `E8DE` MoveToFolder | `folder-symbolic` |
| Labels, and Labels… where it opens the picker ([`labels.md`](labels.md), rule 27); on Linux the command bar's only (its row menu and reading overflow draw text) | `tag` | — | `E8EC` Tag | `mailcal-tag-symbolic` (icon-development-kit `tag`) |
| A label in the Labels submenu ([`row-actions.md`](row-actions.md), rule 11): its colour as a dot, the core's swatch, not a glyph; checked, unchecked or mixed as the menu draws a state | dot | — | dot; mixed: `E73C` (a dash in place of the check) | — |
| New label… and Manage labels…, the Labels submenu's last section | `plus` / `gearshape` | — | `E710` Add / `E713` Setting | — |
| Delete permanently | `trash.slash` | — | `E74D` Delete, in the critical colour | `edit-delete-symbolic` |
| Select all | `checklist` | — | — | — |
| Clear the selection | `xmark` | `ic_close` | `E711` Cancel | `window-close-symbolic` |
| Sync | `arrow.clockwise` | — | `E72C` Refresh | `view-refresh-symbolic` |
| Swipe: archive | `archivebox` | `ic_archive` | `Symbol.MoveToFolder` | — |
| Swipe: star | `star` | `ic_star` | `Symbol.Favorite` | — |
| Swipe: delete | `trash` | `ic_delete` | `Symbol.Delete` | — |
| The filter and sort menu ([`list-view.md`](list-view.md)) | `line.3.horizontal.decrease.circle`, `.fill` while a filter is in force | `ic_filter_list`, tinted while a filter is in force | `E71C` Filter | `mailcal-filter-symbolic` (`filter`) |
| The filter in force, on its chip and its empty list: Unread / Flagged / To me / Has files | `envelope.badge` / `flag` / `person` / `paperclip` | `ic_mail` / `ic_star` / `ic_account_circle` / `ic_attachment` | `E715` Mail / `E7C1` Flag / `E77B` Contact / `E723` Attach | `mail-unread-symbolic` / `starred-symbolic` / `avatar-default-symbolic` / `mail-attachment-symbolic` |
| Clear the filter, on its chip | `xmark` | `ic_close` | `E711` Cancel | `window-close-symbolic` |

### Why a list is empty

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| The folder holds no mail | `tray` | — | — | `mailcal-inbox-symbolic` |
| Its mail is outside the sync depth | `clock.arrow.circlepath` | — | — | `document-open-recent-symbolic` |
| The Outbox is empty | `tray.and.arrow.up` | — | — | — |

### Outbox

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Waiting | `clock` | — | `E823` Recent | `document-open-recent-symbolic` |
| Sending | `arrow.up.circle` | — | `E724` Send | `mail-send-symbolic` |
| Unconfirmed | `exclamationmark.triangle` | `ic_warning` | `E7BA` Warning | `dialog-warning-symbolic` |
| Not sent | `xmark.circle` | `ic_error` | `E783` Error | `dialog-error-symbolic` |
| A queued message's actions | — | `ic_more_vert` | — | `view-more-symbolic` |

### Composer

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Send | `paperplane` | `ic_send` | text | text |
| Discard | `trash` | `ic_delete` | text | text |
| Close, keeping the draft | `xmark` | `ic_close` | — | — |
| Save as draft | `tray.and.arrow.down` | `ic_save_draft` | text | text |
| Attach | `paperclip` | `ic_attachment` | text | text |
| Choose a signature | `signature` | `ic_signature` | text | text |
| Draft a reply, and what its card says the message asks | — | `ic_stylus_note` | — | — |
| A drafted reply's gap to fill in | — | `ic_text_fields` | — | — |
| A gap still in the reply / filled in, a state that cannot be pressed | — | `ic_radio_button_unchecked` / `ic_check_circle` | `EA3A` CircleRing / `E930` Completed | `radio-symbolic` / `object-select-symbolic` |
| A drafted reply's file to attach | — | `ic_attachment` | — | — |
| A drafted reply's task, and the card's checklist | — | `ic_task_alt` | — | — |
| The draft's actions (Save as draft, Discard), on iPhone and iPad | `ellipsis` | — | — | — |
| The chosen signature | — | `ic_check` | — | — |
| Show / hide Cc and Bcc | `chevron.down`, turned | `ic_keyboard_arrow_down`, turned | `E70D` ChevronDown / `E70E` ChevronUp | `pan-down-symbolic` / `pan-up-symbolic` |
| Remove an attachment | `xmark.circle` | — | `E711` Cancel | `user-trash-symbolic` |
| An attached file with no picture to show | `doc` | `ic_attachment` | `E723` Attach | `mail-attachment-symbolic` |
| Remove a recipient | `xmark.circle.fill` | `ic_close` | `E711` Cancel | `window-close-symbolic` |
| Pop the composer out into a window | `arrow.up.forward.app` | — | `E8A7` OpenInNewWindow | `mailcal-external-link-symbolic` (`external-link`) |

### Calendar

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Previous / next week, and the calendar pane's previous / next month | `chevron.left` / `chevron.right` | — | `E76B` ChevronLeft / `E76C` ChevronRight | `go-previous-symbolic` / `go-next-symbolic` |
| Back to today | the numbered calendar symbol for today's date (15.calendar on the 15th); before iOS and macOS 26, the date drawn in a box | — | — | — |
| New event | `plus` | `ic_add` | `E787` Calendar | — |
| The view menu | `ellipsis` | `ic_more_vert` | — | — |
| The chosen mode or calendar, and the tick in a shown calendar's check in the calendar pane | `checkmark` | `ic_check` | `E73E` CheckMark | — |
| A calendar that cannot be written: the lock on its row in the calendar pane ([`calendar-pane.md`](calendar-pane.md), rule 8) | `lock` | — | `E72E` Lock | `changes-prevent-symbolic` |
| An event in the agenda | `calendar` | `ic_calendar_month` | `E787` Calendar | — |
| Open an event | — | — | — | `go-next-symbolic` |
| Edit an event | `pencil` | `ic_edit` | — | — |
| Delete an event | `trash` | `ic_delete` | `E74D` Delete | `user-trash-symbolic` |
| A video meeting: its heading in the detail, and the mark on an event that has one ([`conferencing.md`](conferencing.md)) | `video` | `ic_videocam` | `E714` Video | `camera-video-symbolic` |
| A room on a meeting: its glyph in the scheduling assistant, in place of an avatar | `building.2` | `ic_meeting_room` | `E707` MapPin | `mailcal-building-symbolic` (icon-development-kit `building`) |
| An occurrence of a repeating event: the mark in its block's corner on the grid ([`calendar.md`](calendar.md) §4) | `repeat` | `ic_repeat` | `E8EE` RepeatAll | `media-playlist-repeat-symbolic` |
| The event form's rows ([`event-editor.md`](event-editor.md)): the time, the place and the notes | — | — | — | `document-open-recent-symbolic` / `mark-location-symbolic` / `format-justify-left-symbolic` |
| The event form's rows ([`event-editor.md`](event-editor.md)), in a column beside them: the title, the people, the time, the repeat, the place, the video meeting and the notes | `textformat` / `person.2` / `clock` / `repeat` / `mappin.and.ellipse` / `video` / `note.text` | — | `E8D2` Font / `E716` People / `E917` Clock / `E8EE` RepeatAll / `E707` MapPin / `E714` Video / `E70B` QuickNote | — |
| The flyout's *More options* and the peek's *Open details* ([`event-editor.md`](event-editor.md)) | `arrow.up.left.and.arrow.down.right` | — | `E740` FullScreen | `view-fullscreen-symbolic` |
| The editor window's action bar ([`event-editor.md`](event-editor.md)): Save, Discard, Delete, Scheduling assistant | `square.and.arrow.down` / `xmark` / `trash` / `calendar.badge.clock` | — | `E74E` Save / `E711` Cancel / `E74D` Delete / `EC92` DateTime | `document-save-symbolic` / `window-close-symbolic` / `user-trash-symbolic` / `x-office-calendar-symbolic` |
| Copy a meeting's link | `doc.on.doc` | `ic_content_copy` | `E8C8` Copy | `edit-copy-symbolic` |
| Dial in to a meeting | `phone` | `ic_call` | `E717` Phone | `call-start-symbolic` |
| Remove an invitee | `xmark.circle.fill` | `ic_close` | `E711` Cancel | `window-close-symbolic` |
| A write was saved | `checkmark.circle.fill` | `ic_check` | `E73E` CheckMark | — |
| A write is unconfirmed | `exclamationmark.triangle.fill` | `ic_warning` | `E7BA` Warning | — |
| Repeat count down / up | — | `ic_keyboard_arrow_down` / `ic_keyboard_arrow_up` | — | — |
| Choose a time zone | — | `ic_arrow_drop_down` | — | — |

### Event editor

Leading row icons are the phone editors' idiom (Android and iOS): one 24dp icon in a column of its
own, the content indented past it, the icon decorative because its row carries the label. Windows
and Linux editors draw none, and neither does the Mac's, which shares the iOS form. The iOS editor
has no time-zone or rooms row (rooms are chosen in the scheduling assistant), so those cells are
empty for Apple.

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Title | — | — | — | — |
| Date and time, all day | `clock` | `ic_schedule` | — | — |
| Time zone | — | — | — | — |
| Repeat | `repeat` | `ic_repeat` | — | — |
| Reminder | `bell` | `ic_notifications` | — | — |
| Calendar | `calendar` | `ic_calendar_month` | — | — |
| Location | `mappin.and.ellipse` | `ic_location_on` | — | — |
| Video meeting | `video` | `ic_videocam` | — | — |
| Invitees | `person.2` | `ic_group` | — | — |
| Rooms | — | `ic_meeting_room` | — | — |
| Notes | `text.alignleft` | `ic_notes` | — | — |
| Find a time, the scheduling assistant's row ([`scheduling-assistant.md`](scheduling-assistant.md) rule 15) | `calendar.badge.clock` | `ic_calendar_clock` | — | — |

### Invitations

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Asks for a reply | `calendar.badge.clock` | `ic_calendar_month` | `E787` Calendar | — |
| Cancelled | `calendar.badge.minus` | `ic_calendar_month` | `E711` Cancel | — |
| For information | `calendar` | `ic_calendar_month` | `E946` Info | — |
| Superseded | `calendar.badge.exclamationmark` | `ic_calendar_month` | `E7BA` Warning | — |
| Repeats | `repeat` | — | — | — |
| The answer already given, on its button | `checkmark` | a ✓ in its text | `E73E` CheckMark | `object-select-symbolic` |
| Answered: accepted | `checkmark.circle` | — | — | — |
| Answered: declined | `xmark.circle` | — | — | — |
| Answered: tentative | `questionmark.circle` | — | — | — |
| Answered: delegated | `arrowshape.turn.up.right.circle` | — | — | — |
| Not answered yet | `clock` | — | — | — |
| The reply is being sent | `arrow.triangle.2.circlepath` | — | — | — |
| The reply failed | `exclamationmark.triangle` | — | — | — |

### Contacts

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Search | `magnifyingglass` | `ic_search` | — | — |
| Clear the search | `xmark.circle.fill` | `ic_close` | `E711` Cancel | — |
| New contact | `plus` | `ic_add` | `E710` Add | `list-add-symbolic` |
| Refresh the address books | — | — | — | `view-refresh-symbolic` |
| Remove a value | `minus.circle.fill` | `ic_close` | `E74D` Delete | `user-trash-symbolic` |
| Nobody picked, and a person with no photo, name or address | `person.crop.circle` | `ic_account_circle` | `E77B` Contact | `avatar-default-symbolic` |
| No contacts | — | — | — | `x-office-address-book-symbolic` |
| All contacts, in the contacts pane ([`contacts-pane.md`](contacts-pane.md)) | `person.2` | — | `E716` People | `system-users-symbolic` |
| An address book, in the contacts pane | `book.closed` | — | `E82D` Dictionary | `x-office-address-book-symbolic` |
| An address book that cannot be written: the lock on its row in the contacts pane ([`contacts-pane.md`](contacts-pane.md), rule 4), or in the title's menu (rule 11) | `lock` | `ic_lock` | `E72E` Lock | `changes-prevent-symbolic` |
| The address books behind the list's title, on a phone ([`contacts-pane.md`](contacts-pane.md), rule 11) | `chevron.down` | `ic_arrow_drop_down` | — | — |
| The chosen address book, in the title's menu | the menu's own tick | `ic_check` | — | — |

### Settings categories

The order and names are [`settings.md`](settings.md). Windows draws Segoe Fluent Icons through `SymbolThemeFontFamily`.

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Allodia account | `person.crop.circle` | `ic_account_circle` | `E77B` Contact | `avatar-default-symbolic` |
| General | `gearshape` | `ic_settings` | `E713` Setting | `mailcal-cogged-wheel-symbolic` (`cogged-wheel`) |
| Calendar | `calendar` | `ic_calendar_month` | `E787` Calendar | `x-office-calendar-symbolic` |
| Videoconferencing | `video` | `ic_videocam` | `E714` Video | `camera-video-symbolic` |
| Reading | `envelope.open` | `ic_mail` | `E8C3` Read | `mailcal-mail-read-symbolic` (`mail-read`) |
| Composing | `square.and.pencil` | `ic_edit` | `E70F` Edit | `document-edit-symbolic` |
| Signatures | `signature` | `ic_signature` | `EE56` InkingTool | `mailcal-signature-symbolic` (`signature`) |
| Writing style | `text.quote` | `ic_text_format` | `E8D2` Font | `format-text-rich-symbolic` |
| Labels | `tag` | `ic_label` | `E8EC` Tag | `mailcal-tag-symbolic` (`tag`) |
| Rules | `line.3.horizontal.decrease.circle` | `ic_filter_list` | `E71C` Filter | `mailcal-filter-symbolic` (`filter`) |
| Automatic replies | `arrowshape.turn.up.left` | `ic_reply` | `E8CA` MailReply | `mail-reply-sender-symbolic` |
| Notifications | `bell` | `ic_notifications` | `EA8F` Ringer | `mailcal-bell-symbolic` (`bell`) |
| Privacy | `hand.raised` | `ic_lock` | `E72E` Lock | `channel-secure-symbolic` |
| Accounts | `tray.2` | `ic_inbox` | `E910` Accounts | `mailcal-inbox-symbolic` |
| Advanced | `wrench.and.screwdriver` | `ic_build` | `E90F` Repair | `mailcal-wrench-symbolic` (`wrench`) |
| Diagnostics | `stethoscope` | `ic_troubleshoot` | `E9D9` Diagnostic | `mailcal-stethoscope-symbolic` (`stethoscope`) |
| About | `info.circle` | `ic_info` | `E946` Info | `help-about-symbolic` |

### Cards in Settings

A Settings page is drawn on Windows as cards, each with an icon at the left. The other platforms draw their own rows and carry no icon for these.

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Language | — | — | `F2B7` LocaleLanguage | — |
| Appearance | — | — | `E790` Color | — |
| Time zone | — | — | `E774` Globe | — |
| 12 or 24-hour clock | — | — | `E823` Clock | — |
| Default mail app | — | — | `E715` Mail | — |
| First day of the week | — | — | `E787` Calendar | — |
| Default visible hours | — | — | `E71E` Zoom | — |
| Default calendar | — | — | `E8BF` CalendarDay | — |
| New-mail notifications | — | — | `EA8F` Ringer | — |
| Conversation grouping, and what an account is used for | — | — | `E8FD` BulletedList | — |
| Swipe actions | — | — | `E7C9` TouchPointer | — |
| Quote style, and an account's reply setting | — | — | `E8BD` Message | — |
| An account linked to another, and AI assistant access | — | — | `E71B` Link | — |
| A server: own AI endpoint, an account's servers | — | — | `E968` NetworkTower | — |
| Usage statistics | — | — | `E9D2` Analytics | — |
| Reset the database | — | — | `E777` UpdateRestore | — |
| Check for updates | — | — | `E895` Sync | — |
| Support | — | — | `E897` Help | — |
| Open-source licences | — | — | `E8F1` Library | — |
| Debug logging, and the assistant's config snippet | — | — | `E943` Code | — |

### Inside Settings and setup

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| Open a category (phone) | — | `ic_keyboard_arrow_right` | — | — |
| Open an account's page in Settings, and back to the list | `chevron.right` / `chevron.left` (macOS; iOS pushes it, and the bar draws its own back) | — | `E76C` ChevronRight into the page; the window's Back (the pane's back button) and the breadcrumb out of it | `go-next-symbolic` / `go-previous-symbolic` |
| Open a list of choices | — | `ic_arrow_drop_down` | — | — |
| Add a signature | `plus` | `ic_add` | — | — |
| A signature in the library | `signature` | — | — | — |
| Delete a signature, or remove an account | `trash` | `ic_delete` | — | — |
| Insert an image into a signature | `photo` | `ic_image` | — | — |
| Save / cancel the signature editor | — | `ic_check` / `ic_close` | — | — |
| Edit a mail rule | `pencil` | `ic_edit` | `E70F` Edit | — |
| Move a mail rule up / down | `arrow.up` / `arrow.down` | `ic_arrow_upward` / `ic_arrow_downward` | `E74A` Up / `E74B` Down | `go-up-symbolic` / `go-down-symbolic` |
| Delete a mail rule | `trash` | `ic_delete` | `E74D` Delete | `user-trash-symbolic` |
| Rename, recolour or delete a label, in Settings → Labels | — | — | `E8AC` Rename / `E790` Color / `E74D` Delete | `document-edit-symbolic` / `color-select-symbolic` / `user-trash-symbolic` |
| A mail rule's menu (Edit, the moves, Delete) | `ellipsis.circle` | — | — | — |
| Remove a condition, exception, value, address, label or action in the rule editor | `minus.circle` | `ic_close` | `E711` Cancel | `list-remove-symbolic` |
| The rule editor's sections: When, Except when, Then | `envelope` / `nosign` / `arrow.forward` | `ic_mail` / `ic_block` / `ic_arrow_forward` | `E715` Mail / `E733` Blocked / `E72A` Forward | `edit-find-symbolic` / `action-unavailable-symbolic` / `go-jump-symbolic` |
| A rule action that deletes mail for good | `exclamationmark.triangle` | `ic_warning` | `E7BA` Warning | — |
| Open / close the rule editor's More options | — | `ic_keyboard_arrow_down` / `ic_keyboard_arrow_up` | `E70D` ChevronDown / `E70E` ChevronUp | — |
| A mail rule the server marks in error | `exclamationmark.triangle` | `ic_warning` | `E7BA` Warning | `dialog-warning-symbolic` |
| Add a condition, exception, value or action in the rule editor | `plus` | `ic_add` | — | — |
| Save / cancel the rule editor | — | `ic_check` / `ic_close` | — | — |
| The reveal's card on tone | — | `ic_tune` | — | — |
| The reveal's card on how a reply is built | — | `ic_reply` | — | — |
| The reveal's card on declining, chasing and apologising | — | `ic_forum` | — | — |
| The reveal's card on punctuation | — | `ic_text_fields` | — | — |
| Explain an account's sync technology | `info.circle` | `ic_info` | `E946` Info | `help-about-symbolic` |
| Jump to the end of the log | `arrow.down.to.line` | — | — | — |
| The analytics preview, open / closed | `chevron.down` / `chevron.right` | — | — | — |
| Setup: the mail account | `envelope` | — | — | — |
| Setup: the calendar | `calendar` | — | — | — |
| Setup: the contacts | `person.2` | — | — | — |
| Setup: signing in, the password and the server's certificate | `key` | — | — | — |
| Setup: advanced server settings | `slider.horizontal.3` | — | — | — |

### Banners and notifications

| Meaning | Apple | Android | Windows | Linux |
|---|---|---|---|---|
| A Blocked notice: sign in again, or grant what is missing | `exclamationmark.triangle.fill` | `ic_error` | the `InfoBar`'s own | `dialog-error-symbolic` |
| A Degraded notice | `exclamationmark.circle.fill` | `ic_warning` | the `InfoBar`'s own | `dialog-warning-symbolic` |
| An Informational notice, such as offline | `info.circle.fill` | `ic_info` | the `InfoBar`'s own | `dialog-information-symbolic` |
| Not connected | — | — | `E7BA` Warning | — |
| Sent | `checkmark.circle.fill` | — | — | — |
| Queued in the Outbox | `clock.fill` | — | — | — |
| Sending failed | `exclamationmark.triangle.fill` | — | — | — |
| A Sent copy could not be filed | `exclamationmark.circle.fill` | — | — | — |
| New mail, in the status bar | the app icon | `ic_stat_mail` | the app icon | the app icon |

## Vendored sets

| Set | Where | Licence | How it moves |
|---|---|---|---|
| Material Symbols (and the older Material Icons for `ic_stat_mail`) | `clients/android/app/src/main/res/drawable/ic_*.xml` | Apache-2.0 | by hand, one drawable at a time; its header names the upstream icon and style |
| GNOME icon-development-kit | `clients/linux/icons/idk/` | CC0-1.0 | [`vendor-idk-icons.sh`](../scripts/dev/vendor-idk-icons.sh) at its pinned commit; the gresource aliases each file to its served name |
| This app's own | `clients/linux/icons/scalable/actions/` | GPL-3.0-only | drawn on Adwaita's 16 px grid |

## Enforcement

[`cargo xtask check-icons`](../xtask/src/icons.rs) holds the tables above to the tree: the Linux
column equals the registry, no icon name is written outside it, and the bundle serves exactly its
`mailcal-` names; the Android column equals the drawables on disk; the Windows column equals the
code points and `Symbol` values in the app. Apple's column is checked one way, that every symbol
it names is drawn somewhere, because an SF Symbol in Swift is a string like any other. The Linux
widget suite asks Adwaita for every name in the registry.

Adding or changing a glyph:

1. Take it from the set rule 1 names for that platform, matching the meaning the other platforms
   already draw here.
2. On Linux, add the constant to `icons.rs`. If Adwaita lacks it, look in the icon-development-kit
   (its Icon Library app, `org.gnome.design.IconLibrary`, browses it), fetch it with
   `vendor-idk-icons.sh <name>`, and serve it from the gresource as `mailcal-<name>-symbolic`.
3. Update the row here, in the same change.

## Known gaps

- **A few meanings differ in kind, not only in artwork.** Android marks a flagged message with a
  star where the others draw a flag, draws no glyph for a waiting or sending Outbox row, and none
  for an invitation's answer, which Apple does.
- **Linux screenshots photograph the capturing desktop's icon theme.** `showcase.sh linux` runs the
  host build on the host's settings, so a capture taken on an Ubuntu desktop shows Yaru rather than
  the Adwaita the Flatpak draws.
- **Windows' `E7B8` is Segoe's "Package"**, drawn for archive because the set has no archive glyph
  of its own.
