# Changelog

All notable changes to Khipu. Dates are the day the work was finished, not the day it
was published.

## Unreleased

### Changed

- Every dialog has the shape of those of Windows 11 (`crates/kit/src/dialog.rs`): a 20/28 title, and its buttons,
  all as wide as each other, in a strip of their own along the foot. Settings stands on the colour of a page, so
  that its cards are told from it.
- The quick bar, the questions and their notice are of acrylic, with the thin edge of the system, and have their
  buttons in the same strip (`src/shell/launcher.rs`, `Theme::floating`). Ultra dark, contrast themes, the hidden
  theme and a Windows without Mica keep one flat colour.
- Tooltips have the margins of those of Windows.

## 0.0.15 — 2026-12-30

### Added

- What can be done to a folder is beside it, under the field over the list (`src/screens/library/bar.rs`): resting
  on it, or on the one the arrows are on, brings out four icons, to rename it, change its prefix, turn it off or
  on, and delete it. A right click brings them at once. By keyboard, Tab goes into them and Esc back; F2 and
  Delete work on the folder without them. An empty folder has the first and the last.
- The folders that are off are drawn paler there, and the one being viewed stays, marked.

### Changed

- What opens with Alt + Space has a name, the same everywhere it is mentioned: the quick bar («barra rápida»,
  «quick bar», «क्विक बार»).
- **A new «Novedades» card for 0.0.15**, which says what is in the quick bar and with which keys it opens here.
- F2 over the list renames the folder being viewed instead of opening its options.
- The prefix of a folder is changed in a dialog that is applied when asked, with how many triggers change.

### Removed

- The «Folder options» page (`src/screens/folder/`): its four actions are the icons, and exporting one folder
  was already in Settings › Export.
- What was left of 0.0.11: moving its library in from `.espanso/`, the `before-native-v1` copy, rewriting its
  questions at every start, its exports, and Khipu Dev waiting for it to close. A folder from 0.0.11 has to be
  opened once with any version from 0.0.12 to 0.0.14 before this one; nothing in it is deleted. Exports made up
  to 0.0.14 still come in, questions included.

## 0.0.14 — 2026-12-29

### Added

- Settings says, next to Export and only in the installed edition, that uninstalling Khipu
  deletes them.
- The launcher narrows its search to a folder, a kind or the favorites (`src/screens/launcher/search.rs`): typing
  its name offers it at the end of the field, and Tab or a click takes it. It stays in the field as a pill
  (`src/screens/tokens.rs`, the same as over the list), on top of the others; Backspace with nothing written
  lets go of the last and a click of any. What is created from there goes into the folder, with its prefix,
  and a trigger that already exists out of what is searched is not offered to be created.
- A search finds what has all its words, in any order, with accents or without, wherever they are of the
  trigger, the name and the text (`search::depth`): the same in the launcher and over the list. Each word is
  marked where it is.
- Several words that found nothing in the launcher are offered as an expansion too (`search::new_expansion`):
  the words are its name, and its trigger comes from them, never one that is taken, not even by an
  expansion that is off. Enter opens it with both written and the keyboard in its text.
- A search is emptied with a cross at the end of its field, there while there is something in it. It leaves the
  keyboard in the field. Enter on a button inside a field presses it; the field kept it for itself.

### Changed

- **A new «Novedades» card for 0.0.14**, with what can be tried in it.
- One field does it all over the list (`src/screens/library/filter.rs`): it searches, and offers under it the
  folders and what else narrows them (with date or time, with questions, text only, favorites), each with how
  many it would leave. What is taken stays inside as a pill, on top of the others; Backspace lets go of the
  last, a press of any, and the cross of all. A folder is also found by its name, with Enter. The folder
  picker and the star button are gone.
- Pausing and resuming moved from above the list to «More options»; the tray keeps its own. The word and
  the dot for on and paused are gone from the page: only a watch that stopped is said there, with what to do.
  While it is paused the title says so, in the window and in the taskbar: «Khipu · Paused».
- Khipu is built with one exact version of Rust everywhere (`rust-toolchain.toml`).
- A text dropped, pasted or sent by the system that is over 1 MiB is turned away whole, and Khipu says so: in a
  bubble under the field, or as a message on the list. A file to import can be up to 32 MiB, looked at before
  it is read. The limit is one, `LONGEST_TEXT` (`crates/kit/src/field/refusal.rs`), and what Khipu
  gives back to the clipboard has none.
- One word for each thing in the four languages: program, pause and resume, turn on and off, arrow, and
  Khipu by its name. The messages for a crash, a save that could not be prepared and damaged settings say
  what happened and what to do, without technical detail.
- In a contrast theme, what is chosen or has the pointer on it takes the pair Windows keeps for it,
  Highlight and HighlightText, ground and ink at once and down to the last icon, instead of an outline
  (`crates/kit/src/ground.rs`). The keyboard keeps its own. The separators of a date can be read in the
  themes whose buttons are the other way round from their windows.
- Khipu follows the text size of Windows (Accessibility › Text size), and changes with it while open.
  Letters, icons, controls, rows and the title bar grow together, and what no longer fits scrolls or goes
  to another line. No text is under 12 px, not even on a short screen.
- One theme turns into the next in 260 ms, as Mica does (`crates/kit/src/turn.rs`). Every colour goes its
  own way, and words change at once at the moment the new ones read better. It is immediate in a contrast
  theme and without Windows' animations, goes on from the colours seen if it changes its mind, and leaves
  nothing asking for frames.
- Mica shows whole behind the pages and the title bar: nothing is painted over it, and the cards that
  lie on it let some through. What scrolls under an edge is cut at a line there, as Mica has no colour
  to melt into. The faintest grey on light goes a step darker, to stay above 4.5:1 over any wallpaper.
- The theme is chosen from a menu, like the language, instead of going round with each press.
- Page titles, and the name on the welcome screen, are 28/36, the size Windows gives a title.
- Words and icons in the accent take the shade Windows means for text (Dark2 on light, Light3 on dark),
  and go further from the page if that one is still under 4.5:1; fills keep theirs. An accent that is
  almost grey gives way to Windows' own blue.
- The edge of an empty box, of a switch that is off and the foot of a field have a colour of their own
  (`Palette::stroke`), at least 3:1 against every surface. Boxes and circles are 20 px, up from 18.

### Removed

- What only 0.0.11 needed at start: ending the engine it left running, and renaming its startup entry
  («Espanso Manager»). Its library and its questions are still brought over.

### Security

- Khipu loads libraries only from the folder of Windows (`SetDefaultDllDirectories`, and
  `/DEPENDENTLOADFLAG` for those the exe names), so one left beside a portable copy is not picked up.

### Fixed

- A shortcut that is a mouse button comes back if Windows drops its hook, as the keyboard already did,
  and both do at once when the computer wakes up or the session is unlocked (`hook.rs`). No timers.
- A library that is cut short, empty or unreadable at startup goes back whole to the newest healthy backup,
  and a note says from when it is (`yaml/recover.rs`). The damaged files stay beside it, under another name
  that no rotation knows. Without a healthy backup nothing is touched or saved over, and the message says
  what to do. An empty file used to open as a library with nothing in it.
- A file that a scanner, an indexer or a sync client holds for a moment is waited for, up to a third of a
  second (`disk::rename`), instead of failing the save, the backup or the settings.
- A library, its settings or an exported file saved by another editor with a byte order mark opens.
- Changing the prefix keeps every folder, star and tick when one trigger becomes another that was there
  (`;a` to `;;a` while `;;a` goes to `;;;a`). Cancelling goes back to the prefix in use, not to an older one.
- A star or an undo that could not be written to disk is not shown as done.
- With two expansions of one trigger, in a file edited by hand, deleting or renaming one leaves the other its
  folder, star and off mark, and the launcher writes the one that was chosen.
- Folders and stars wait for their library when it opens with nothing in it, instead of being dropped.
- A new folder named as one there is, but for capitals, is that one.
- Keep both the accessible name and the overflow tooltip on a GPUI label. Reveal
  truncated menu and folder names on hover without adding another visible control.
- Publish a backup directory only after all copies have been flushed. Keep the current
  backup even after clock changes. Restrict rotation to known library snapshots and
  legacy backup files, skipping reparse points and mixed folders without recursive deletion.
- Reserve a separate file with exclusive creation for each atomic save. A neighbouring
  `.tmp` file survives both a successful save and a failed rename.
- Highlight matching date text in the launcher and library, folding the text the same way for
  filtering and for highlighting.

### Performance

- Saving reads back what it writes and what it replaces side by side, and reading a library takes its parts
  instead of copying them: with 1,000 expansions, 34.7 to 19.9 ms and 10.3 to 6.3 ms
  (`docs/decisions/2026-12-29-rendimiento.md`).
- `Khipu.exe` goes from 10.09 to 8.45 MB without the parts of GPUI and `image` that it never uses.
- The pointer going over the tray icon no longer wakes the app; only a press does.
- Index selected folder names once for multi-folder transfers, retaining file order
  and the separate unfiled selection.
- Index disabled triggers once when deciding which library file to save first.
- Limit launcher results during ranking, skip lower-priority fields once their slots are
  filled and look up only the rows requested by GPUI. With 5,000 expansions of 300 accented
  characters a search goes from 5.7–6.6 to 3.6–3.8 ms.
- Reuse library row positions on selection changes, stamp the cache according to the
  newly filtered date rows and stop scanning previews at the character limit.

## 0.0.13 — 2026-12-25

### Added

- **Khipu comes back from a crash** (`crash.rs`). A panic on any thread, or a fault in a driver,
  starts `Khipu.exe --tray --after-crash=<n>`, which waits for the old one's mutex and expands again
  without a window. At most three in a row, each within ten minutes; after that the panic dialog, as
  before. Nothing is written to disk. The tray icon the dead copy left is taken away first. A pause goes
  with it (`--paused-until`), and it is disarmed by Quit and by Windows shutting down.

### Changed

- **A new «Novedades» card for 0.0.13.** The one of 0.0.12 with the polish of this release on top, and without
  what it said about the size of the download, which is no longer so.
- **The interface is GPUI, and egui is gone** (`shell.rs`, `screens/`, `crates/kit`). Out with it: `eframe`,
  `epaint`, `winit`, their patched copies in `vendor/`, the `preview` feature and the prototype in
  `prototypes/gpui/`, whose measurements stay in `docs/decisions/2026-12-24-interfaz-en-gpui.md`.
- **Khipu starts with no window and no graphics device.** The engine comes up first, and one loop
  (`shell.rs`) collects what its threads leave: theme, tray, shortcut, questions, dropped text and
  another copy asking this one to show itself. X closes the window for good and the model stays. The
  device is let go ten minutes after the last window closes and taken again for the next.
- **The launcher opens without losing a letter** (`shell/launcher.rs`): binding to the field and taking
  the device go side by side, and what is typed meanwhile is held by the keyboard hook until the
  window is active with its field focused.
- **Every screen is written again on one kit** (`crates/kit`, `screens/`): the list and its grid, the island,
  the form, Ajustes, Consejos, Novedades, the welcome, the page of a folder, the launcher and the reviews of
  an import. All of it is reached with Tab, named for Narrator, drawn in contrast themes, and still with
  animations off. Nothing asks for a frame at rest.
- **One rule for shortcuts** (`screens/main_window.rs`, `screens/keys.rs`): a page hears them from anywhere in
  the window, and none while Ajustes or a dialog is over it.
- What goes on beyond the edge of a page or a dialog melts into it (`Scrolling::melting`).
- **A message that can be undone waits for the list while a form is open**: undoing goes back to where it
  happened, which closed the form with what was written in it. `undo` and `redo` do nothing there.
- The launcher searches once for each query (`Session::look`), not on every read.
- The text of a form with its answers is cut in one place (`FormSpec::shown`), for the preview of the editor,
  the launcher and the questions.
- **A dead graphics device ends in a new start** (`shell/graphics.rs`). GPUI panics when it cannot make
  another, but only logs a frame that fails: those are counted, retried, and after three failures, or
  a window that draws nothing for ten seconds, Khipu ends and comes back in the tray.
- The place of the window is in `.khipu/window.json`; the one kept in `ui_state.ron` is not read.
- Opening Khipu while it is open shows the open one instead of a message, while it is still starting
  too; a second copy started in the tray goes without a word.
- A trigger left with Enter in the launcher closes Ajustes, and never a dialog that asks something.
- The rules that lived in the screens moved out with their tests: `app/draft.rs`, `guess.rs`,
  `markers.rs`, `search.rs`, `trial.rs`, `secret.rs`, `words.rs`, `launcher.rs`, `welcome.rs`, `news.rs` and
  `yaml/date_blocks.rs`. Deleting no longer asks: it is done at once and Ctrl+Z takes it back.
- `app/state.rs` is split by subject into `app/state/`, and every setting is saved in one place
  (`AppState::save_settings`), with one message when it cannot be.
- Words nobody has to know are gone from the screens in the four languages: `ISO 8601`, `strftime` and `YAML`.
- Dependencies brought up to date, 13 stale entries out of `Cargo.lock`; none has an open advisory for Windows.
- CI builds with the static C runtime the package ships with (its `RUSTFLAGS` replaced the ones of
  `.cargo/config.toml`), and fails if the exe names a networking library of Windows.
- The Linux check has the resource compiler GPUI asks for (`clang`, `llvm-rc`), in CI and in the start hook of
  a cloud session.
- The pictures of the README are drawn by a test (`the_pictures_of_the_readme`, with `SHOTS=docs`).

### Fixed

- **A question nobody could show left Khipu deaf.** If the interface had gone, the typing watch
  returned with the keyboard muted, and if it never answered, the watch waited for ever. The mute now
  ends with the wait, and the wait ends after 5 s without the questions coming up, or on a pause.
- A window that is open hears that the typing watch stopped or stepped aside for Khipu Dev.
- Leaving the editor asks whether to discard what was written, also when the window was closed and
  opened meanwhile, and not for a folder that only Khipu chose.
- The word proposed for a pasted text is no other expansion's, even with a search in the list.
- A half-written name in the list's dialogs or on a folder's page, and the question owed about a new prefix,
  outlive the window.
- A change to «No expandir en» no longer empties what can be undone.
- An export that cannot be written always says why.
- A date with no pieces in it, which would write nothing, is not saved, and «Guardar» says what is missing.

## 0.0.12 — 2026-12-23

### Changed

- **A new «Novedades» card for 0.0.12.** Only Khipu, Ctrl+Z in one go, never in passwords, and
  updates that reopen Khipu where it was.
- **Khipu has its own engine; espanso is gone from every edition.** The Store MSIX, the
  portable ZIP and Khipu Dev carry one program, `Khipu.exe`, plus its licence and the
  third-party notices; the build refuses a package with any other program in it. Removed:
  `espansod.exe` and its DLLs, the IPC client (`espanso_ctl.rs`), its log (`espanso_log.rs`),
  the restart after every save (`reload.rs`), the patches to espanso's `default.yml`
  (`config_patch.rs`), the exclusions file written into its config, the `--form` helper window
  that espanso ran, the runtime download in `build-msix.ps1`, the `native-dev` feature and the
  espanso strings in all four languages. The normal build is the definitive engine and the one
  every test exercises. Store package: 11.2 MB → 3.9 MB.
- How it works (`typing_watch.rs`, `crates/typing`, `native_insert.rs`, `paste.rs`), as first built
  (recognizing and replacing changed later: see «The engine finished» below): a
  low-level keyboard hook only signals that a key went down; a worker reads the text added
  before the caret through UI Automation or the standard EDIT messages and feeds the matcher.
  Before replacing anything it checks that the window, the focused element (and, for embedded
  editors, both the host and the editor), the empty caret and the exact trigger are still
  there, selects the trigger and waits for the app to report the selection. Native edit
  controls get one undoable `EM_REPLACESEL`; other apps get one paste through delayed rendering
  that hands the clipboard back format by format and keeps the text out of Win+V history.
  Injected keys, the tray pause, «Don't expand in», password fields and Khipu's own windows are
  left alone. Matching compares canonically equivalent Unicode, keeps case and accents
  distinct, and a trigger that starts a longer one waits for a space. Nothing typed is logged.
- Questions (forms) open in the launcher's window from a typed trigger or Alt+Space; the trigger
  stays in the document until they are answered, and cancelling leaves it as it was. New and
  edited questions are saved as data (`khipu.questions`); questions from earlier versions are
  read in place and never run, and become data when edited or renamed. v1 exports still write
  the shape older versions read.
- Alt+Space inserts where it was opened, bound to the original field even on pages with several
  fields; picks are dropped across pause, library and exclusion changes.
- Every save needs its backup: one that cannot make its copy does not happen, and the library
  stays as it was. Both library files are re-read before being replaced.
- A malformed `settings.json` is kept aside and Khipu starts with defaults, saying so; one that
  cannot be read at all still stops startup without touching it.
- A trigger that starts a longer one now gets a quiet note that it expands after a space, in
  place of the old warning that one of the two could never work — with this engine both do.
- `Khipu.exe` links the C runtime statically: it no longer needs the Visual C++ Redistributable,
  which the package does not carry.
- Third-party notices regenerated without espanso and the VC++ runtime. The licence stays
  GPL-3.0-or-later; only the description in its notice line changed.
- Exported expansions are named in the app's language; choosing one folder puts its name in.
- View sits at the top of the library menu, and cycles comfortable, compact and grid from one
  toolbar button. Shared hover springs shed momentum on reversal and settle exactly.
- **Carrying several expansions shows all of them** flying to the hand and back (`list_view::Ride`).

### Upgrading from 0.0.11

- Before the first run, an untouched copy of both library files and `settings.json` is
  published atomically in `.khipu/before-native-v1/` — now for the portable edition too — and
  startup stops, saying why, if it cannot be made. It is never rotated away.
- **Everything Khipu keeps is now under `.khipu/`.** The library moves once from
  `.espanso/match/` (`base.yml`, `_disabled.yml`) to `.khipu/library/` (`expansions.yml`,
  `expansions-off.yml`): copied into a sibling folder, checked byte for byte and published by one
  rename. `.espanso/` is never read again, changed or deleted, so 0.0.11 still opens it as it was
  the moment the library moved. A library gone missing stops the start instead of being replaced
  by an empty one.
- Questions written the 0.0.11 way (a `script` calling `khipu-form.cmd`) are rewritten once as
  `khipu.questions` data, with a backup; lookalike scripts are left as they are. Nothing is run.
- The portable copy's Windows start entry, still named «Espanso Manager», is renamed «Khipu».
- An `espansod.exe` left running from this copy's own folder or package is stopped at start
  (`legacy.rs`), so no trigger expands twice; other copies are left alone. Nothing of the old
  engine's (`.espanso/config/`, `.espanso-runtime/`, the Run entry's old name) is deleted, so
  0.0.11 still finds its files after a rollback.
- Entries the engine cannot type (shell or script commands, unsupported date codes, regex,
  several triggers…) are kept untouched and listed once on upgrade and in Settings, with
  ambiguous triggers.
- Other `.yml` files in the library folder, which the old engine also loaded, are named once at
  start; Import now reads a plain library file, so they can be brought in.
- Tested on a frozen 0.0.11 library: plain and multi-line texts, emoji and accents, every date
  preset in four languages, custom formats, names, questions, a switched-off expansion, 3 000
  more entries, folders, stars, prefix, shortcut, language, theme and exclusions.

### Fixed

- **The launcher and its questions are sharp** (`search_view::whole_client`): for the shadow of a
  window without decorations, winit moves the client area one pixel down in `WM_NCCALCSIZE`, and
  Windows fitted the frame into one row less, so every letter and border sat between two pixels.
  The launcher now answers `WM_NCCALCSIZE` itself (a window subclass), keeping its client area the
  whole window, with a one-pixel DWM frame margin for the shadow and the rounded corners. Measured
  on the preview build: borders one pixel wide again, letters identical to the main window's.
  The preview build's launcher no longer closes as soon as it opens.
- **Khipu and Khipu Dev can be open at once** (`coexist.rs`): while Dev is open the everyday copy
  stops expanding and leaves the launcher shortcut free, and takes both back when Dev closes,
  however it closes. Dev owns its own instance mutex; the everyday copy waits on it from one
  thread. Beside 0.0.11, which cannot step aside, Dev still refuses to open.
- **Keys other programs send now count** (touch and on-screen keyboards, remote support,
  AutoHotkey): only Khipu's own input, tagged in `dwExtraInfo`, is skipped. The document is still
  what gets read.
- **Text is drawn in the cut of Segoe UI Variable made for its size**, as Windows does: Small
  (`opsz` 8) up to 12.5 pt, Display (36) for titles from 20 pt, Text (10.5) between, at real
  weights (400 and 600). Requested through `FontTweak::coords` with a vendored epaint change
  (`vendor/README.md`).
- **Shortcuts typed while Teams is still opening, or in a field it rebuilds, still expand.** Teams and Outlook announce focus and replace the field's element while someone types (support files showed 301 of 310 focus notices dropping the run). A focus notice now keeps the run while it stays in the window being typed in, and when there is no element to compare against, the keys are read back from the text just before the caret — exactly as many characters as keys were pressed, continuing the run only if the text in front of them is what it remembers (`Run::resume`). Keys that arrive while the field cannot be read at all are kept and read back the same way. The selection wait before inserting is 600 ms instead of 300. The support file also counts unreadable looks and recoveries.
- **Shortcuts typed in Teams, Outlook and Save As no longer get lost halfway.** These editors announce focus while someone types without moving it, and every notice made the watch forget what was typed. A focus notice now starts over only when the window, the control or the UI Automation element really changed. Keys whose text a slow editor had not shown yet carry over to the next look instead of making it look like a paste. Text added beyond the keys pressed (a click past existing text) is refused in UI Automation editors too, as it already was in classic edit boxes. The support file counts reads, slow reads, focus notices kept and reset, matches, insertions and give-ups — numbers only.
- **An update from the Store no longer leaves Khipu closed:** it registers with
  `RegisterApplicationRestart("--tray")` (not after a crash, a hang or a reboot).
- **The tray icon stays pinned across updates:** the installed copies register it with a fixed
  GUID (`NIF_GUID`), one for the Store and one for Dev, and fall back to none if the shell
  refuses it. tray-icon 0.24 → 0.29. The update that brings this starts unpinned once.
- Mica extends into the client area, with a tint when the compositor returns black; the chosen
  appearance comes back after contrast mode.
- Text from opaque variables keeps its line endings; malformed values are left out of YAML
  shape errors. Doubled carriage returns and trailing line breaks are normalised before
  insertion, keeping blank lines between paragraphs.
- System text is grid-fitted at whole-pixel origins, keeping antialiasing and weights.
- Tips headings have continuous hit areas; one scrolling highlight runs across folder filters.
- `update-dev.ps1` no longer opens a second Khipu Dev when Windows already reopened it.

### The engine finished, and a general review

- **The engine now runs on the keyboard, and expands where it could not read the text.**
  `typing_watch/keyboard.rs` works out each key itself (layout, dead keys, Caps Lock, AltGr,
  Unicode keys) and recognizes the trigger on its last key, inside the hook; Backspace corrects
  a typo instead of starting over. From that key on, later keys wait (1.5 s at most) and are
  handed back in order once the text is in, so typing straight on loses nothing.
- `typing_watch/field.rs` then looks at the document. If it says the trigger, it is replaced as
  before. If there is no text to read (terminals, Java and Qt programs, editors that draw their
  own text), or the text is still catching up with the keys (browsers, up to half a second), the
  trigger is replaced with the keyboard. If it says something else, nothing is touched.
  Password and read-only fields, buttons and lists are refused.
- Outside native controls the trigger is selected with Shift + Left, seen to be selected and pasted
  over; it is erased with Backspace in terminals, wherever the text cannot be read, and in editors
  that select something else (Teams kept one character out of three). Right-to-left layouts always
  use Backspace.
- Paste with Shift + Insert in mintty, PuTTY, KiTTY and VirtualBox consoles, and type the text
  into classic consoles. A program that does not read the clipboard within a second gets a
  one-line text typed; one of several lines puts the trigger back, since Enter could send it.
- Where the document can be read, a paste is over when the text shows in it, not after a fixed
  300 ms: a browser that had just opened could still lose it. A program that lets two pastes go
  by gets one-line texts typed at once. Where it cannot be read, 40 ms are enough if another
  trigger is already waiting, except in browsers.
- In a page that is behind the keys (an app still loading), the clipboard is kept until the text
  shows: with two triggers in a row, the first could be lost.
- A page that builds its field again with every letter is looked at once more instead of losing the
  expansion, as long as the trigger can be read there.
- In a native field of one line, line breaks go in as spaces. The name in Save As kept them as
  invisible characters, which Windows refuses in a file name, and the subject of a message in
  Outlook lost everything after the first.
- The body of a message in the new Outlook gets its text as HTML, one block per line, and alone:
  given plain text, even next to HTML, it takes it for Markdown, makes lists of the lines with a
  hyphen and drops the empty ones. The HTML says to come from Word: from any other source Outlook
  can keep only the words, with every line in one. The empty paragraph it adds after several lines
  is taken away once the caret is seen under the text, so writing goes on right after it.
- Outside browsers an emoji is always pasted: typed into Word it came out as «12». Nor is anything typed
  in place of a paste in a program that shows its text and was only slow to, for it may correct it.
- The launcher and the questions always hand the keyboard back to the window they were opened over, also
  after Escape. Left to Windows, a browser could get it in another of its windows and lose the text.
- A letter put right just before the end of a trigger no longer stops it on a page that is slow to
  show it, and a pick reaches a page that built its field again behind the launcher: the old one must be
  gone, and the new one be the same kind, with the same name, in the same place.
- Only another field that is known to have the keyboard ends an expansion, a pick or the questions; a
  moment with nobody having it no longer does. The launcher waits 700 ms, not 250, for a program that is
  still opening to say which field it is in.
- A program that freezes on its way to pasting is waited for up to 8 s. Given up after one, the text was
  typed and, once awake, it also pasted whatever had been copied before.
- A program that shows its text and stops answering about it (Excel, once in some four hundred) is
  treated as one that shows none, instead of leaving the trigger there.
- The launcher and the questions open also when the program moves the keyboard at that very moment, as
  Teams does while it starts; before, nothing opened. Closing the launcher with its own shortcut gives
  the keyboard back to where it was, as Escape does.
- After the launcher or the questions, a program made of a window and a page inside, such as Teams,
  has the keyboard in its frame for some 8 ms before the page gets it. That was taken for another
  field and the text was dropped; now the page is waited for, up to 2 s, also when another control or
  window shows up for less than 300 ms, and still nothing else will do.
- A browser that answers with an object mark in place of the text of the field has said nothing: the
  second of two triggers in a row was taken for another text, one time in a hundred.
- A page caught between one field and the next, with the keyboard on the page itself, is asked again
  for up to 120 ms instead of being taken for a place where nothing is written.
- A page that builds its field again just before the first key is sent no longer costs the
  expansion: nothing was touched, so the new field is looked for and used.
- After the questions, a page too busy to say where the keyboard is or to select the trigger is
  asked again for up to three seconds. If it built its field again meanwhile, the new one is taken only
  when the old one is gone, the window is the same and the trigger is right before the caret. A
  browser that goes on reporting an old selection there is found out and no longer stops it. The
  keys typed meanwhile wait as they do in any other expansion.
- In browsers and programs made of pages, and where the text cannot be read, a short and plain one (words, a date, a
  time; up to 40 characters) is typed instead of pasted: nothing to wait for, and the clipboard is
  not touched. Not in code editors inside a page nor the address bar, which complete what is typed.
- Modifiers held at that moment are released for the paste and given back after it.
- Excel drawings on the clipboard are kept and handed back; before, they stopped the expansion.
- The support file counts what was recognized, replaced in the text, replaced with keys, refused
  and not written, and the slowest check.
- Add a compatibility bench (`typing_watch/bench.rs`, ignored by default): real key events into
  one program of each kind (native, read-only and password fields, programs that draw their own
  text, do not paste or are slow, WPF, WinForms, five kinds of web editor, a page still loading, three terminals,
  Word, Excel, PowerPoint, Outlook and two windows to save a file). `.github/workflows/bench.yml` runs it on GitHub for Khipu and, with the
  same cases and as a yardstick only, for espanso downloaded from its own releases.
- Recover the first edit after a paragraph break when a Windows text provider
  reports forward movement but returns an empty interval. For long documents
  verify the former endpoint by walking back from the new caret within the
  number of pending keys. Cover decomposed accents, emoji and a repeated
  trigger during questions in a separate Rich Edit process.
- Expand triggers typed directly into Excel cells. Verify the selection in
  the same window's formula bar, including the focus transfer made by Excel
  when selecting the trigger. Refuse ambiguous providers and other windows.
- Detect typed triggers in editors that move previously reported UI Automation
  ranges with the caret. Measure short offsets and retain a nearby range for
  longer documents, without fetching the document text. Keep the existing
  field, trigger and selection checks before replacement.
- Expand in list paragraphs whose bullet UI Automation reports as text: a leading `•` is
  dropped only when moving one character skips both it and the first letter, so a typed
  bullet still counts. Read the first edit of an empty paragraph from the caret offsets
  when the provider replaces the paragraph. A focus notice that finds an empty field
  resets the shortcut only when no keys are still waiting to be read, so a field that
  shows its text late (Teams while loading) keeps them.
- Folders and stars that could not be written are now said and put back; the failure used to pass in
  silence, and they came undone at the next start. The library and the settings are written through one
  place (`src/disk.rs`), whole or not at all.
- Escape in the bubble of a question or of the date, or in the preview's box, closes only that. It also
  left the form: the editor looked for the open bubble under another type and never found it. For the
  same reason a bubble could still be open in the next expansion edited.
- If the window cannot be created, Khipu says so instead of ending without a word.
- Inside: `app.rs`, `ui/list_view.rs` and `ui/edit_form.rs` split by what each part decides; the three
  islands share how their pill is drawn; clippy runs clean, with `unwrap` and `expect` denied outside
  tests.
- **Started with Windows, Khipu kept drawing in the tray for good.** The round «+» was told on every hidden
  frame to rise again, and rising asks for another frame: some 750 ms of processor a minute, and up to
  174 MB. It is now held until the window opens: no frames, 47 ms a minute (all the graphics driver's) and
  59 MB.
- With the window open and idle no frames are drawn either; there was one every two seconds. What it was
  for, giving the keyboard back when Windows drops it, is now a timer that draws nothing.
- The main window opened at its smallest after the launcher had been used: eframe saves the window's size
  after any frame, and after one of the launcher's it saved the launcher's. The size is also saved two
  seconds after it changes, rather than on some later frame.
- **In Hindi the island's messages could not be read.** Its words arrive a letter at a time, and each was laid
  out on its own, which takes Devanagari apart; they are now cut from the line as it was shaped.
- With «Novedades» open the keyboard was still the list's: Enter did not close the card, and Supr deleted
  the row marked behind it.
- Tab stopped at things that showed no focus (the list's empty space, the island's body, the preview's text);
  they are no longer stops, and the date blocks now show their ring. The ring of a button at the edge of
  its panel is whole.
- With a card's menu open only that card is marked, not also the one opened last.
- A question's or an answer's bubble near the right edge lines up with its word instead of the window. The
  launcher's notice is sized to its text and closes with the app's own button.
- With Windows' animation effects off, the folders on the drop pill and the actions on the selection pill
  still came in one by one; they are now there at once. «Novedades» rises from the foot of the window
  without standing still at its edge first.
- The words, read through in the four languages: Tips still said Backspace undoes an expansion (it is
  Ctrl+Z), that passwords are a reason to pause, and that deleting asks first; one name for each thing
  (trigger, search, on and off, delete), one style of quotation marks in each language.
- Privacy policy: short texts are typed without the clipboard, the settings kept include the excluded
  programs, and the support file counts what could not be written and how long it took.
- egui 0.36.2, rfd 0.18, tray-icon 0.29 and every compatible update. The changes to `vendor/` were made
  again over 0.36.2. `windows` stays at 0.62, the version accesskit uses too. No dependency that reaches
  the program has a known vulnerability.

## 0.0.11 — 2026-12-02

### Changed

- **A new «Novedades» card for 0.0.11.** Paste to create, folders as you drag, the guessed
  folder, and the launcher that creates what it cannot find.
- The repository is a Cargo workspace, with the app as its first member at the root. Nothing
  moved: `target/release/Khipu.exe`, the scripts and CI keep their paths, and the binary is
  unchanged (Cargo did not rebuild it). `vendor/` is excluded.
- Two crates split out of the app into `crates/`: `khipu-i18n` (every string, in four languages)
  and `khipu-datefmt` (the date preview). Both are plain Rust, with the Windows calls (the UI
  language, the clock, the taskbar's formats) behind `#[cfg(windows)]`, so their 17 tests also
  run on Linux: CI's cloud job now runs them, and a cloud session can. `Lang::picker_label`, the
  one piece that needs egui and the loaded fonts, stayed in the app as `fonts::lang_label`. The
  app reaches them under their old names (`use khipu_i18n as i18n`), so no call site changed;
  the workspace's `default-members` include them, so `cargo test` runs all 152 tests as before.

- **«Mover a una carpeta», renewed: type or pick.** The dialog opens with the keyboard in a
  «Busca o crea una carpeta» field. Typing narrows the folders; a name no folder has becomes
  «Crear «…»» at the foot, which makes the folder and moves into it in one go. Folders come
  recent-first, as in the drop island, each with how many expansions it holds; the one they are
  already in is greyed with «Aquí está»; «Sin carpeta» shows only when it would change something.
  The arrows move one highlight shared with the pointer, Enter takes it, one click takes any
  line. No Cancel button: Esc or a click outside closes. The list keeps its opening height while
  typing, so the dialog never jumps. The separate «Nueva carpeta» step from this dialog is gone.
- **The launcher makes what it cannot find.** A search with no results and no space in it shows
  one row, already chosen: the trigger it would be (the settings' prefix ahead of the word when
  none was typed) and «Nueva expansión». Enter or a click opens the main window on a new
  expansion with that trigger, the caret in the text, the folder guessed as from «+»
  (`search_view::new_trigger`, `Chosen::Create`, `KhipuApp::create_from_search`). An expansion
  already open in the editor, or the first-run screens, are left alone: the window just comes up.
- **A new folder from the drop island.** «+ Nueva» is the last chip. Dropping on it keeps what
  was carried: the folders fade, the pill draws in to a «Nombre de la carpeta» box with the
  keyboard in it, and Enter files the expansions under that name (a name an existing folder has,
  in other capitals, is that folder), handing over to the island's «movida a …» with Deshacer.
  Esc or a click elsewhere creates nothing and the pill closes into the «+»; a new drag lets the
  half-typed name go. One undo step, as with any drop.
- **A folder from two expansions.** Holding a dragged expansion over another row lights that row
  (signature tint and a thin accent ring) while the ghost thins to let it show; releasing turns
  the row into a «Nombre de la carpeta» field with «2 expansiones» beside it. Enter files both
  under the name (an existing folder, in any capitals, is reused) with the island's Deshacer; Esc
  or a click elsewhere leaves both where they were. The drop is caught from the payload, since
  egui forgets the dragged id on the release frame.
- **Mica in the main window.** The root viewport is transparent and asks DWM for
  `DWMSBT_MAINWINDOW` itself (`stand_on_mica`, which reports whether Windows took it); while it
  stands on Mica the page is clear (`page_fill`, `clear_color`) and the row tints become washes
  over it (`wash`, `on_page`: the same colour over the old grey). The hidden theme, «Ultra oscuro»
  and contrast themes keep a solid page. Khipu's own CPU at rest measured the same before and after.
- **The drop island remembers the last move.** The folder the last move went to comes first and
  arrives washed in the tint a saved row wears (`Target::last`, `Chip::lit`), under the accent
  fill the pointer brings; not when it is the folder the carried rows are already in, nor in a
  contrast theme.
- **A new expansion guesses its folder.** Opened from «Todas las carpetas», the editor files the
  new trigger with the folder whose expansions share the most of its word (three letters at
  least, prefix and capitals aside, none on a tie: `folders::guess`), and follows the word as it
  is typed until a folder is picked by hand. Opened from a folder, it stays that folder's, as
  before. The foot's folder button now opens its words out of the icon and folds them back
  (0.2 s, cubic out) instead of shoving «Nombre» along.
- **Paste to create.** Ctrl+V on the list, with no box holding the keyboard, opens a new
  expansion whose text is what was copied. Its word is guessed (`edit_form::suggest_word`): the
  first word of four letters or more that is not a greeting or a filler word, accents off, at most
  ten letters, with a number after it if a trigger already uses it; it arrives selected, so typing
  replaces it. Nothing to guess leaves the word empty. egui-winit sends Ctrl+V as a `Paste` event
  with no key, so `list_view::keyboard` now wakes for that event too.
- **Drop text to create.** Text dragged from another program (a selection in Brave, a line in
  Word) and let go on the list becomes a new expansion, exactly as Ctrl+V does. While it is held
  over the window the «+» grows 12 % and takes its hover shade, and the pointer shows a copy;
  over any other screen (editor, settings, a dialog) the window refuses it. `textdrop.rs` revokes
  winit's drop target, which takes files only and Khipu never used, and registers its own
  `IDropTarget` for `CF_UNICODETEXT`; the drop is held for the list's next frame, never touching
  `AppState` from the OLE call. New `windows` feature `Win32_System_Com_StructuredStorage` and a
  direct `windows-core` dependency (already in the tree) for `#[implement]`. Studio: `o:` holds
  text over the window, `o:text` drops it, `o-` carries it away.
- Rust edition 2024 and resolver 3. `cargo fix --edition` wrapped the bodies of seven `unsafe fn`
  in `unsafe { }` (`paste.rs`, `sysevents.rs`); nothing else changed and the exe is the same size.
- Studio: `r:x,y` in `preview-clicks.txt` right-clicks; `p:text` pastes (`\n` is a line break).
- **Ajustes › Ayuda › Registros › Guardar** writes one text file for whoever is helping: the
  Khipu, espanso and Windows versions, the last rendering error, the tail of `espanso.log`,
  espanso's `config/*.yml`, the form helper, and the expansions that hold a variable. Plain-text
  expansions stay out: they cannot fail to render, and they are the personal part (`support.rs`).
- **What was last copied is gone for good.** The 0.0.9 removal left its pieces behind:
  `FormSpec::copied`, `Piece::Copied`, the editor's pill and the form window's reading of the
  clipboard. All gone. An old expansion that still holds espanso's `clipboard` variable is kept
  as it is, like any match the editor cannot show. `copied_markers` is `var_markers`,
  `paste::copied_text` is `paste::clipboard_text` (the editor's **Pegar**).

### Fixed

- When Khipu starts or restarts Espanso, keep the latest rendering error in
  `last-render-error.log` alongside `espanso.log`. Espanso normally clears its log when its
  daemon starts, so a later restart could erase the only clue to an intermittent failure.
  The snapshot is local, bounded to 4 KiB and is not replaced by a healthy session.

- Dropping an expansion onto another no longer shows the row's words through the folder-name box
  on Mica, where the tint is see-through: the row's content fades out in the first half of the
  0.2 s handover and the box's words come in during the second.
- The drop island no longer trembles as it opens: its width spring overshot by about 16 px and
  wobbled back (damping 30 → 37, ζ ≈ 0.9). A folder icon that could show outside the growing pill
  for a frame is clipped to it.
- The drop island's folder names no longer twitch a pixel as it settles: they sat on the middle
  of a pill whose height was still easing in and crossed a pixel boundary and back. They now sit
  on the line the pill rests on, rounded to a whole pixel (filmed at 25 ms, light and dark).
- A drag the window loses the focus in (Alt+Tab, a notification) is cancelled. Windows gives the
  button's release to whatever took the focus, so egui never heard it and the row came back still
  on the pointer, for the next click to drop wherever it landed. Studio: `blur` loses the focus.
- Enter that names a new folder (in the drop island or on a dropped-on row) is consumed, so it no
  longer also opens the chosen row in the editor.

## 0.0.10 — 2026-11-22

### Changed

- **A roomier window on first open.** Khipu now opens at 1240 × 840 (or 94% of a smaller
  screen), wide enough for the editor to keep its preview on the right. Any size you give it is
  kept.
- **A new «Novedades» card for 0.0.10.** One click to edit, dropping on a folder, dates you can
  see, and undo and redo.
- **One click opens the editor.** The detail panel on the right is gone: clicking an expansion
  edits it, and coming back leaves the list where it was, with that row lit for a moment.
- **A shorter right-click menu.** Favorita and Mover side by side on one line, then Cambiar
  activador, Apagar or Encender, and Eliminar. Editar left it (a click does that now), and so did
  «Copiar texto»: copying an expansion's text is gone from Khipu.
- **Drop an expansion on a folder.** Picking one up grows a pill out of the «+» with your
  folders as chips; the folder it is already in is dimmed, «Sin carpeta» comes last (only when
  it would change something), and a narrow window folds the rest into «Más…». Dropping on a chip
  moves it, and the pill turns into the message with «Deshacer»; letting go anywhere else folds it
  back into the «+».
- **Every tip in Consejos reviewed** for the new click, menu and drop, with a new tip on
  expansions that ask a question when used, «No expandir en» in the Ajustes tip, and Ctrl+Z and
  Ctrl+Y in the shortcut table.
- **The «+» is always at hand.** When a message pill grows out of it (an expansion deleted,
  switched off, moved…), a «+» buds from the pill's end and waits beside it, the two centred as
  one row, and slides back in when the message ends.
- **Choosing several has its own pill at the foot of the list**, grown out of the «+» like the
  messages, with the «+» beside it: a checkbox with the count (no word, as in Gmail or Outlook;
  the full phrase is in its tooltip and for screen readers), then select all, move, switch
  on or off, delete and close. The bar above the list is gone. «Quitar de carpeta» went with
  it: moving to «Sin carpeta» does the same. Messages said while choosing rise above the pill.
- **Dates and times show today's value.** An expansion that writes the date or the time shows,
  in the list and in the launcher, what it would type right now, in a small pill with a clock,
  kept up to the minute; the old example date is gone.
- **Deleting no longer asks.** An expansion, several, or a folder go at once, and the pill at
  the foot says so with «Deshacer». Only renaming a prefix still asks first.
- **Ctrl+Z undoes and Ctrl+Y redoes**, up to fifty steps: deleting, moving to a folder,
  renaming or creating a folder, starring, switching on or off and changing a prefix. «Deshacer»
  and «Rehacer» are also at the top of the «⋯» menu, with their shortcuts.
- **A folder's options, redesigned like Ajustes.** Rows in cards, each with one quiet line and
  its control at the right: Nombre, Encendida, Prefijo, Exportar, and Eliminar carpeta in a card
  of its own that says what goes with it. The name is kept as soon as you click elsewhere (Esc
  takes it back), with no Guardar button; on and off is a switch that says how many are off; the
  prefix shows every trigger it would change before «Aplicar». An empty folder shows only its
  name and Eliminar.
- **Making an expansion asks two questions, not three.** «¿Algo más?» is gone: the star, the
  folder and the name wait at the left of the editor's foot, opposite Cancelar and Guardar. The
  star and the folder are one icon each until they hold something (the folder then shows its
  name), and each says on hover what it is for. The name is typed right there: the word
  «Nombre» becomes a box when pointed at. The folder opens a short list with «Nueva carpeta» at
  the end. Pointed at, the name's box is as tall as Cancelar and Guardar beside it.
- **The hover highlight glides the same at any speed**, in every list and menu. It slides
  without stretching; moved slowly it follows row by row, and on a fast sweep it rides one row
  behind the pointer instead of falling far behind, then settles as quickly as after a single
  row. Crossing the gap between two controls no longer makes it blink out and back.
- **A smaller Ajustes.** The theme is one icon beside the ✕ (sun, moon…) that moves to the next
  theme with each click, its icon turning over; the language is another icon that opens the four.
  «Iniciar con Windows» is gone: Khipu starts with Windows from the first run, and is switched off
  where Windows lists its startup apps. «Favoritos primero» is gone: favorites always come
  first. The two prefix settings are one: picking a new prefix offers to change your existing
  expansions too («Cambiarlas» or «Solo las nuevas»). «Cancelar», Esc or a click outside that
  question keep the prefix you had.
- **Starting with Windows is explained in Consejos**: why Khipu opens at sign-in, and where
  Windows lets you turn it off.
- **No more trailing «…»** on buttons and hints (Exportar, Importar, «Nueva carpeta», «Tu texto
  aparecerá aquí» and others): only words that are a sentence end like one.

### Fixed

- **No crash with a screen reader or other accessibility tool listening.** Giving a box the focus
  before it was drawn — «+» for a new folder's name, among others — handed AccessKit a tree whose
  focus was missing, and it closed the app. Whatever has the focus is now always in the tree.
- **Blank lines between paragraphs survive the expansion.** Espanso pasted long texts with bare
  LF line endings, which plain Windows text boxes show as nothing, so the paragraphs came out
  glued together. Texts and form results now reach espanso with CRLF; the editor still shows
  them the same.
- **The caret stays right after the last word.** A line break at the very end of a text or a
  form's result is dropped, so an expansion no longer leaves the caret on a new line. Trailing
  spaces are kept.
- **No more busy cursor flicker when Khipu starts or saves.** Every espanso command Khipu ran
  (five or six at start, more after each save) made Windows show its "app starting" cursor for a
  moment. They now launch with launch feedback turned off.
- **Your window size survives updates and shutdowns.** Khipu saved it only every half minute,
  and putting the window away in the tray did not count, so an update or a shutdown could
  forget the last size you gave it. It is now saved the moment the window goes to the tray.
- **Your window size is no longer lost.** Opening Khipu from the tray while it was minimized
  measured it as zero, "repaired" it to the smallest size and saved that as yours.
- **Text sits in the middle of its buttons, pills and rows.** Segoe UI letters were drawn 1 to
  1.5 pixels under the centre, so labels looked low and the icons beside them looked high. Every
  text face is now drawn a pixel higher. Also lined up: «;hola» in Consejos' example and the
  editor's step numbers.
- **Smaller alignment fixes.** The compact view shows the form mark like the other views; the
  editor's folder list starts where every field starts, with «+» after it; a form opened without
  a name titles itself with its trigger in monospace; Consejos is centred under its title, an
  opened tip starts under its words, and «Usar fechas» describes the «Fecha» button; Ajustes'
  prefixes are written in monospace without quotes.

### Store

- **Four new screenshots in each language, with new captions**: you type a little and Khipu
  writes the rest; expansions that ask; finding a shortcut with Alt+Space; folders and the
  programs where shortcuts stay off.
- Experimental builds open at an exact size with `EM_PREVIEW_SIZE` (`1925x1295`), for captures
  drawn with `EM_PREVIEW_ZOOM`.

## 0.0.9 — 2026-11-14

### Changed

- **The editor's text box has a right-click menu**: **Cortar**, **Copiar** and **Pegar**, with
  their keys, and **Preguntar esto** when text is selected. A right click inside the selection
  keeps it, as in any Windows text box. The **Pegar** button is gone.
- **Under the text, a button for each thing it can hold**: **+ Pregunta** and **Fecha**,
  instead of an **Añadir** menu that hid them. While the box is empty, **Ver un
  ejemplo** writes a short text with two questions to show what they are for.
- **Gone: «Lo copiado» and «Convertir en texto».** Few people used them, and they made the editor
  harder to read for everyone else. Texts that already have what was last copied keep working and
  still show it as a pill.
- **Answers are tried in the preview itself.** Clicking an option in the preview moves it to the
  next one; clicking a typed answer opens a box under it to type another. The fields that used to
  sit under the preview are gone.
- **A question made from selected text is named after what it plainly asks**: «lunes» becomes
  «¿Qué día?», «10:30» «¿A qué hora?», an address «¿Qué correo?», a price «¿Cuánto?». When the
  text does not plainly say, it keeps naming itself, as before.
- **A new pill pops into place** in the text box, with a short spring, when a question or the date
  is put in, pasted, or brought back by undo.
- **Fields are questions now.** **+ Pregunta** (or **Preguntar esto** over selected
  text) puts a question in the text, and its bubble asks just that: what to ask, whether the
  answer is **typed** or picked from **options**, and the answer it starts with. Options are one
  box each, with a ✕ to take one out and **Añadir opción** (or Enter) to add the next, instead of
  one per line in a single box. Short and long text are one kind: in the form, the box grows with
  what is written, Enter moves on and Shift+Enter starts another line.
- **A question can be dragged to another place in the text.** Press it and drag: a line shows
  where it will land.
- **A new question never takes the name of one deleted a moment ago,** which made it show the old
  one's answer in the preview.
- **Multi-line boxes line up with single-line ones.** Their text sat 2 pixels further left.
- **Questions, the date and what was copied are pills everywhere,** not only in the editor: the
  list's cards and rows, the side panel and the launcher no longer show `[[día]]` or `{{fecha}}`.
  The launcher shows a form's text too, instead of «2 preguntas por responder».
- **The editor's preview is a card of its own,** so it does not look like part of what is being
  made: **Vista previa**, a sentence with the trigger («Así quedará al escribir ;cliente»), the
  text, and for a form **Prueba otras respuestas · no se guardan**. The character count is gone.
- **A question that wraps onto two lines keeps its whole pill.** The second half started one
  letter late.
- **Every message is now a pill at the foot, like Undo's.** What Khipu says after an action — a
  prefix changed, an export done, a file that could not be saved — no longer sits at the top of
  the window or, in **Settings**, below the cards where it had to be scrolled to. In the main
  window the **+** turns into it; in **Settings** it rises from the bottom of the dialog, over
  everything. A message that only informs writes itself in with a ✓ and leaves on its own after a
  few seconds (the pointer on it holds it). An error says so with a red **!**, wraps onto more
  lines if it needs them, and stays until its **✕** is clicked.
- **About 11 MB less memory.** The letters on screen are kept in one picture, which egui made as
  wide as the graphics card allows: 16 384 pixels on an NVIDIA card, nearly all of it empty. Now it
  is 2048 wide, egui's own default. Measured on the same screen: 76 MB private before, 65 after.
- **Error messages say what happened and what to do.** «Acceso denegado. (os error 5)» told nobody
  anything. Now a file that cannot be saved says why in plain words — another program has it
  open, the disk is full, the network drive is gone — and what to try, with no error numbers.
  Messages about the expansions themselves no longer name internal programs (espansod.exe) or
  files, and each ends with the step that usually fixes it.

### Fixed

- **Picking an expansion with the shortcut works in Brave, Chrome and Edge again.** Khipu gave the
  clipboard back the instant the browser read the text, and the browser, finding it changed,
  pasted nothing: 10 tries out of 10 in Brave. Khipu now waits a moment (300 ms, espanso's own
  figure) before handing the clipboard back; with a 20 ms wait, a test paste worked 8 times of 8.
- **New folder…** in **Move to a folder** now moves the expansions into the folder it makes. It
  used to make the folder and leave them where they were.
- **A deletion or a prefix change that cannot be saved no longer shows as done.** If the
  expansions file could not be written, the list hid the deleted expansions (and forgot their
  folders) while espanso went on expanding them. Now everything stays as it was, and the red pill
  says why.

## 0.0.8 — 2026-10-29

### Added

- **Right-click an expansion.** A menu with **Edit**, **Change trigger…**, **Move to folder…** and
  **Delete**, without opening the expansion first. **Change trigger…** opens a small window with
  the trigger already written and its word selected, so typing replaces it and the `;` stays. It
  says so if another expansion already uses the new one, Enter confirms, and **Undo** puts the old
  trigger back.
- **Pick several with a box.** Press on empty space in the list and drag: every expansion the box
  touches is picked, as in File Explorer, and outlined while the box is drawn. Let go and they are
  ticked, with the bar to move, switch off or delete them. Ctrl adds to what was already picked.
- **What you last copied, inside an expansion.** «+ Add» under the text has a new item, **What
  you last copied**. It puts `{{copied}}` (`{{copiado}}` in Spanish) where the cursor is, in your
  accent color, and the sentence at the top of the screen says what it will be. When you use the
  expansion, that spot gets the text you copied last. It works in a form too: the form window
  shows it in the preview and inserts it with the rest. Expansions written by hand with espanso's
  own `clipboard` variable now open in the editor instead of being shown as advanced.
- **Don't expand in…** Settings › While you type has a new row to switch your expansions off in
  chosen programs. **Add** lists the programs open right now; each one chosen shows under it with
  an × to take it back off. It works by program, so a browser counts whole, every page in it. Khipu
  keeps this in one file of its own in espanso's config folder and never touches your own files
  there; the global pause works as before.
- **Screen readers.** Narrator and other screen readers now read Khipu: every expansion by its
  trigger, name and text; every field, switch, choice and list by its name and state; and the
  form window's fields by the name of the blank. Nothing changes on screen. The app grows by
  about 160 KB.
- **Undo.** After you save, delete, import or move expansions, the «+» button stretches into a
  pill: its plus folds into a green check, and the message arrives a letter at a time, with
  **Undo** at its right end. A thin line along its foot shows the time left; it stays while the
  pointer is on it, then turns back into «+». Undo puts everything back as it was, folders and
  favorites included, and the pill says «Undone» for a moment. The delete confirmation no longer
  warns that it can't be undone.

### Changed

- **The preview stays beside the form.** In a window wide enough, the preview of a new or edited
  expansion now sits in its own column on the right and stays put while the form scrolls, so it
  reads as something to look at rather than one more thing to fill in. In a narrow window it stays
  under the text, as before. The sentence above the form that said the same thing again is gone.
- **Fields live in the text.** A field to fill in is now a rounded pill inside the text, moved and
  deleted in one piece: the cursor steps over it, and nothing typed lands inside it. Select some
  words and **Make it a field** floats above them; click a pill to set its name, its kind and what
  it starts with, or to turn it back into text. Several lines become a long text, and
  `a / b / c` becomes a list with those options. The «Fields to fill in» section and **Try it**
  are gone: the preview column is now the form itself, so you fill it in there and see the result
  above it. A **Paste** button sits beside **+ Add**. A new field asks for its name, ready to type
  over.
- **The date goes anywhere in the text.** «+ Add › The date or time right then» puts a date pill
  where the cursor is, beside your words and fields, instead of the whole expansion being only a
  date. Click the pill to pick its format. It works in a form too: the form window shows today's
  date in the preview and inserts it with the rest. «+ Add» now lists Field, Date, What you last
  copied. Your date expansions open as a text holding one date pill, and an expansion with no fields
  is still saved with espanso's own date variable.
- **The expansion a right click is about stays marked** while its menu is open, and while the
  window or question it led to (change trigger, move, delete) is on screen.

### Fixed

- **A field no longer takes the name of another one.** Clicking the name of a field could show
  the name typed into a field of the last expansion edited, and the next key renamed the field to
  it. The same could happen in one expansion after a field was copied higher up in the text.
- **Forms with `{{…}}` in their text.** A form is now saved with `inject_vars: false`, so espanso
  no longer reads braces in its text as a variable of its own and refuses to expand it.
- **Nothing in a variable is lost on save.** An expansion whose variable has a key Khipu does not
  show, such as `depends_on`, is now kept as it is instead of losing that key.
- **A new field starts empty.** After deleting a field from the text, the next one added took its
  name and came back as the deleted one's list, options or starting value. Cutting a field and
  pasting it elsewhere still keeps what was set on it.
- **Dropping an expansion on a folder.** While you drag, the expansion now waits just below the
  folders instead of covering them, so you see which one will take it. The first expansions in
  the list, the ones under the folders, can now be dropped on them too.
- **A form opens on the screen you are typing on.** With more than one monitor, the form window
  now opens centred on the monitor of the app you were typing in, not always on the main one.
- **«No folder» only when it has something.** The folder menu no longer lists «No folder» with a
  0 when every expansion is in a folder.
- **Triggers sit on the line.** A trigger inside a sentence, like «;khipu» in the welcome, no
  longer sits higher than the words around it, and the trigger at the top of the preview is
  centred above its line.

## 0.0.7 — 2026-10-13

### Added

- **Ultra dark theme.** Settings › Appearance has a new theme, **Ultra dark**: the dark theme
  on pure black, for OLED screens. Cards, boxes and buttons keep a step of gray each, so they
  still stand apart, and the title bar goes black too. An older version reading these settings
  opens in the plain dark theme.
- **«What's new» after an update.** The first time Khipu opens after an update, a short card
  rises with the few new things worth trying and where to start each one. It stays until you
  close it with ✕ or «Great!», and does not come back on its own until the next update with news;
  «What's new» in the ⋯ menu shows it again whenever you want. When the update arrives with Khipu
  starting with Windows, hidden in the tray, the icon wears a small dot in your accent color and
  its tooltip says there is news; both go as soon as you open the window. The Ultra dark theme
  has its own **Try it** button there: it puts the theme on at once, behind the card, and then
  offers **Back to** the theme you had, in case it is not for you.
- **A new expansion starts at its word.** Opening a new expansion, from + or from Tips, puts the
  cursor in the «word» box, so the first step is plain.
- **The welcome screen helps when the trial does not work.** If what is in the trial box is
  not on its way to the trigger and a moment passes, a quiet line under it says to clear the box
  and type the trigger in one go: correcting a typo half way through can make Khipu lose track of
  it. The tip at the bottom of that step now points to the launcher, the way out for any trigger
  that is forgotten or does not fire.
- **Khipu has a button on the taskbar.** While its window is open, Khipu shows on the taskbar
  like any other app, so you can switch to it, minimize it and find it again. Closing the window
  still leaves it working in the system tray, without a button. Starting with Windows, it stays in
  the tray, and no button flashes on the taskbar at login.
- **Expansions can have a name.** The edit screen has a new **Name (optional)** field. In the
  list and in the launcher, the name leads the row, in stronger type, before the text. The
  triggers stay lined up in their own column. The detail shows it under the trigger. Search in
  the list and in the launcher finds the name too. It is saved in `base.yml` as espanso's own
  `label`, and travels with export and import. An expansion without a name looks as it did. If
  you had already written a `label` into `base.yml` by hand, editing that expansion no longer
  erases it.
- **Favorites.** The star at the top of an expansion's detail, or the **Favorite** switch under
  **Anything else?** in its edit screen, marks it as a favorite. Favorites wear a star at the
  end of their row. The star beside the folder picker shows only the favorites, inside whatever folder is showing. Favorites always
  come first in your list, and in every folder. In the launcher they come first too, unless you
  turn off **Favorites first** in Settings › Search. A renamed
  expansion keeps its star, and stars travel with export and import.
- **Forms: expansions with blanks to fill in.** In the edit screen, **+ Add** › **A field to fill
  in** puts a blank where the cursor is. It shows in the text as `[[name]]`, in the accent
  color. Under the text, each blank gets its name and its kind: short text, long text, or a list to pick from. Short and
  long text can start with a value, and the first option of a list starts picked. **Try** shows
  the form and the text it will write, without writing anything. When you type the trigger, a
  small Khipu window asks for the blanks, in Khipu's own look and theme, and writes the finished
  text where you were typing; Esc or **Cancel** leaves the trigger as you typed it. The window
  opens with the cursor in the first blank, and Tab or Enter moves to the next, so a whole form
  fills in from the keyboard, however fast you type. The edit screen
  and the launcher say how many fields an expansion asks for. Note: an existing expansion whose
  text already contains `[[…]]` becomes a form the next time you save it in the edit screen.
- **Grid view.** **…** › **View** has a third choice, **Grid**: one card per expansion, with its
  name, star and trigger on top and up to three lines of its text below. The wider the window,
  the more cards per line. Everything the list does works the same: open, select several, drag
  into a folder. With the keyboard, ← and → move to the card beside, ↑ and ↓ a whole line.
  Leaving the grid goes back to the view you had, Comfortable or Compact. The grid is the view
  Khipu now opens in, after this update too; if you had chosen Compact, you stay in Compact.

### Changed

- **Settings, in one page.** No more tabs: everything is in one scroll, in four groups —
  **General** (starting with Windows, language, appearance), **While you type** (the prefix),
  **Search** (the shortcut, favorites first) and **Your expansions** (export and import). Each
  line says in a few words what it is for. The language is a drop-down. The prefix is one row of
  choices, with **Other** for any prefix of your own: it opens a box beside them, ready to type
  in. At the bottom, Khipu's version and who made it, with espanso's version under them, smaller.
  The credit now reads simply «Created by Alex Palacios».
- **A folder arrives instead of replacing the last one.** Choosing a folder, or favorites only,
  fades the list in over a moment.
- **A star that answers.** Marking a favorite makes the star swell for a moment and settle.
- **Rows find their new place.** Starring or unstarring an expansion moves it to its band of the
  list, and now it glides there, with the rows it passes making room, instead of every row jumping
  at once.
- **A deleted expansion leaves gently.** Its card shrinks a little and fades where it stood, while
  the ones after it slide up to close the gap.
- **A scroll bar that keeps out of the way.** In Settings and in What's new, the bar shows only
  while the pointer is over the page, as a thin line that widens when you reach for it, in the same
  place as before, so nothing moves.
- **Cards rise under the pointer.** In the grid, the card the pointer is on lifts a little off the
  page with a faint shadow. High contrast themes keep their cards flat.
- **The choice arrives.** The chosen row's accent bar grows out from its middle, and a chosen
  card's ring fades in; both leave the same way when you choose another.
- **The round button answers.** Held down, the «+» sinks a little into the page, and it comes
  back up with a small bounce when you let go.
- **Forms show they are forms.** A card or row that asks for its blanks before writing wears a
  quiet mark beside its trigger, the same one the editor uses for a blank; under the pointer it
  says «Form».
- **The list arrives.** The first time it is shown after Khipu opens, its cards and rows come in
  one after another, each fading in as it rises into place; never again until the next start.
- **Changing the prefix asks in Khipu's own style.** «Apply» in Settings now asks over Settings
  in a Khipu dialog, in the app's theme, with every rename listed as old → new instead of a grey
  Windows box that cut the list off at eight.
- **The switch moves like Windows' own.** Its knob now gathers speed and settles instead of
  sliding at one pace, grows a little under the pointer and stretches towards the other side
  while it is held down.
- **Every drop-down, like the folder menu.** The language in Settings, the folder of a new
  expansion and a form's longer lists now end in the same thin chevron as the folder picker, and
  their lists open exactly as wide as the box, with a check on the chosen line and the same
  highlight gliding under the pointer.
- **"Expansion saved" comes and goes by itself.** Notices now slide in from the top, and the
  ones that only inform leave on their own after a few seconds, unless the pointer is resting on
  them. Errors, and notices with **Undo**, stay until you close them.
- **A new expansion, in three questions.** The edit screen, now titled simply **New expansion**
  (or **Edit expansion**), asks, in order, **What will you type?**, **What should appear?** and
  **Anything else?**. Each step stays faint until the one before it is filled in, or until you
  click or Tab into it: it lights up as soon as you start there. A sentence at the top says, as
  you type, what the expansion will do. The date and the fields to fill in are under **+ Add**,
  beside the text. The name, the folder and the favorite switch are folded under **Anything
  else?**, and open by themselves when you edit an expansion that has any of them. Enter in the
  word box moves on to the text.
- **New installs start with Windows.** An expander that is not running does nothing, so the first
  run turns on **Start Khipu with Windows** by itself. The last step of the welcome screen no
  longer asks: it explains that closing Khipu leaves it in the system tray, among the hidden
  icons, shows how to drag it onto the taskbar, and says how to quit for good: right-click the
  icon and choose **Quit**. Its tip says where to turn starting with Windows off. **Nothing
  changes for anyone who already uses Khipu**: your choice stays as it is.
- **New installs use `;` as the prefix, not `:`.** Outlook, Teams, WhatsApp, Discord and Slack
  read a colon followed by a word as the start of an emoji, and open their emoji picker over
  `:hi` before it can expand. A semicolon followed by a letter means nothing to any of them. The
  three starter expansions are now `;hi`, `;date` and `;today`. **Nothing changes for anyone
  who already uses Khipu**: your expansions and your prefix stay as they are. To move all of them
  to `;`, pick it in Settings under **Prefix for new expansions**, then press **Apply** beside
  **Use it on the ones you have**. «What's new» tells anyone who updates why, that their
  expansions were left alone, and where in Settings to change the prefix.
- **Tips names the two halves of an expansion.** The example at the top of Tips now labels
  what you type (the trigger) and what appears (the text), says that together they make an
  expansion, and uses your own prefix. It is outside the sections, so nobody has to open
  anything to read it.
- **The welcome screen names the two halves too.** In the typing demonstration, a small
  **Trigger** label sits above what is being typed and turns into **Text** when it becomes the
  full text. With Windows' animation effects off, the still list of examples has the same two
  words as column heads.
- **A round button for new expansions.** The **+** moved from the top right to a round button in
  your Windows accent colour, at the bottom of the main window, in the middle. It rises into
  place with a small bounce each time the window opens, and the list scrolls a little further so
  the last expansion never hides under it. With Windows' animation effects off, it is simply
  there.
- **The tray picture looks like your taskbar.** The welcome screen's animation and the picture in
  Tips now draw Windows 11's own taskbar: Start, the network and volume icons, and the clock with
  the time it is, in your format. The hidden icons open right above the arrow, the way they do on
  screen, and the pointer clicks the arrow before it carries the Khipu icon down.
- **Khipu speaks for itself.** Tips, the welcome screen, the tray tooltip, the status dot and the
  error messages used to say "Espanso" where they meant Khipu or your expansions. They now say
  Khipu, so nobody wonders which app they are using. The welcome screen's trial expansion is
  now `;khipu`, and it greets you in Khipu's language: «¡Hola!» in Spanish, not "Hi there!".
  Espanso is still named where it is due: the credits, the version line in Settings, the
  licences, and the two rare messages about Espanso's own icon showing up.
  The welcome screen's tip under the example of an expansion now begins with Khipu's name
  («Khipu is extremely light»), so it no longer reads as if it described the expansion above it.
- **Two views of your list: Comfortable and Compact.** The **…** menu now has a **View** line with
  the choices side by side, each as a small picture whose name shows when you point at it, and
  the list changes behind the menu as you pick. **Comfortable**
  shows each expansion as a small card: its name in bold, its trigger on the
  right in your accent colour, and what it writes on a second line. An expansion without a name
  shows its trigger in the name's place. **Compact** is the one-line list you already know, with
  its triggers now in the accent colour too, the same in all three views.
- **A new folder is one click away.** When you create or edit an expansion, a **+** now sits
  right before the folder list. With many folders, **New folder…** was at the bottom of that
  list and you had to scroll to find it. Press **+** and the list itself becomes the box for the
  new folder's name: type it, then **✓** (or Enter) to keep it, or **✗** (or Esc) to go back.
  The list now holds only your folders, so the same choice is not offered twice.
- **Search shows where it found your words.** As you type in the search box of the main window
  or of the launcher, the letters you typed light up in your accent colour wherever they appear in
  the results: in the trigger, the name and the text. A trigger, already in the accent in the
  Comfortable view, dims around the match so the match is what stands out.

### Fixed

- **Edit is always reachable in an expansion's detail.** On a short window, the detail beside
  the list could run past the bottom edge and hide **Edit** and the **⋯** menu. Now its text box
  gives up lines first, down to three whole ones, and if that is still not enough, the detail
  scrolls.
- **The list holds still.** With Windows' display scaling at 150 %, an expansion with a name came
  out a hair taller than one without, and the list kept switching between the two heights: the
  rows shook, the text looked doubled, and Khipu kept working while you did nothing. Every row
  is now exactly the same height.
- **A form's window shows which field you are in.** When a form opened over another app, that
  app could take the window's turn back a moment later: the form stayed on top but greyed, and
  the field you were typing in showed no accent edge however much you clicked, as if the window
  were stuck. The form now takes the keyboard back in that first moment, and keeps checking with
  Windows, so the field you are in always looks it. Pressing Enter to move to the next field
  also lands there visibly now, instead of leaving no field marked.
- **Hindi shows in any language.** A date with its month in Hindi, or an expansion written in
  Hindi, came out as empty boxes unless Khipu itself was in Hindi. The Devanagari font now loads
  whenever there is Hindi to draw: in an expansion, a folder's name, or anything typed in Hindi
  into any box, the searches of the list and the launcher included.
- **The search box holds still when you change folder.** Its room was worked out from the name
  of the folder showing, so picking another one moved it sideways, and on a narrow window made it
  wider or narrower. It is now sized for the longest folder name, and only the folder picker's
  words change.
- **Ctrl+S waits for the delete question.** With «Delete expansion» open over the editor, Ctrl+S
  saved the form underneath and left the question asking about a trigger that, if you had just
  renamed it, no longer existed. It now does nothing until the question is answered, as Esc
  already did.
- **Applying a new prefix leaves symbol-only triggers alone.** The question before «Apply» rightly
  left out a trigger with no word in it, like `:--`, but the change itself still rewrote it, to
  the bare new prefix. It now changes exactly the triggers the question listed.
- **«Apply» works with any prefix, letters included.** A prefix with letters in it, like espanso's
  own `x` in `xhello`, was put in front again on every press (`xhello`, `xxhello`, …), and moving
  away from one left it inside the new trigger (`;xhello`). A trigger that already starts with the
  new prefix is now left alone, and the prefix you just changed from is taken off exactly as it
  was, so `:-hi` becomes `;-hi`, not `;hi`.
- **A form written in Hindi reads in Hindi.** The window that asks for a form's blanks loaded the
  Devanagari letters only for a Hindi interface, so a form in Hindi, or an answer typed in it,
  showed boxes. It now loads them whenever the form or an answer needs them. The same went for a
  Hindi form's card in the list, and for Hindi choices in the form editor.
- **A trigger cut short in the list shows whole on hover.** In the compact list and in the grid,
  a trigger too long for its room ends in «…», and resting the pointer on it was meant to show
  it whole, but nothing appeared. It now does, after the usual short pause.
- **A dragged expansion travels on a card of its own.** Dragging one expansion to a folder carried
  only its words, with nothing behind them, so they ran into the rows and cards they passed over,
  and a list row was held by its middle, leaving its start off the window's left edge. It now
  floats on a raised card, stays where you took hold of it, and keeps within the list's sides.
- **The list search ignores a stray space.** `firma ` with a space at the end found nothing; the
  list now searches as the launcher does, without the spaces at either end.

## 0.0.6 — 2026-10-06

### Added

- **Khipu is in the Microsoft Store.** Get it from
  [apps.microsoft.com/detail/9NXXV15RJ94T](https://apps.microsoft.com/detail/9NXXV15RJ94T):
  signed by Microsoft, so it installs without an administrator password or the "Windows protected
  your PC" warning, and it updates itself. The portable ZIP stays, unchanged. The two keep their
  expansions and settings apart; Export in one and Import in the other to move them.
- **A hidden theme.** Somewhere in Tips, a few arrow keys pressed in the right order unlock
  «I got chiiills», a fourth appearance in Khipu's own violet, title bar included. Once found,
  Settings opens by itself with the new option outlined and pointed out for a few seconds; it
  stays in Appearance from then on, and wearing it is up to you. Going back to another theme
  gives the title bar back to Windows. If the option is ever lost, the same keys find it again.
  A copy of Khipu from before this version reads the setting as the light theme.

## 0.0.5 — 2026-10-05

### Added

- **Expansions can be switched off without deleting them.** Each expansion's detail has a
  Status switch: off, it no longer expands and leaves the launcher, but it stays in the list,
  dimmer and at the end of its folder, to copy its text from or turn back on — handy for texts
  you reuse now and then that need no trigger. Several can be switched at once from the
  selection bar, and a whole folder from its options. Turned back on, they expand and show in
  the launcher again. Switched-off expansions are kept in `_disabled.yml`, beside `base.yml`,
  a file Espanso does not load; exports carry the switch, so they arrive off on the next machine
  too.
- **One backup per save, even with expansions switched off.** Each save leaves one folder in
  `backups`, holding the whole library as it was — `base.yml` and, when there is one,
  `_disabled.yml` — instead of a loose copy of each file. To go back, copy both into the match
  folder. The last 20 saves are kept, so switching things on and off no longer halves how far
  back you can go; loose copies from earlier versions age out under the same limit.
- **An installed edition, for the Microsoft Store.** Besides the portable ZIP, the app now
  builds as an MSIX package that Windows installs, updates and removes like any other app. It
  keeps your expansions and settings in Windows' own folder for the app instead of beside the
  program, so updates never touch them; uninstalling removes them, so export first. Start with
  Windows works through Windows' startup list: if it was switched off in Settings › Apps ›
  Startup, the app says so and points there. The portable edition is unchanged.
- **Licence notices for everything inside.** Both editions now carry `THIRD-PARTY-NOTICES.txt`
  beside `LICENSE.txt`: the notice of each library built into Khipu, the Microsoft runtime files
  that come with Espanso, and where to get the source code of Espanso and of Khipu.

### Changed

- **The app adopts the name Khipu.** The name is Quechua, for the knotted cords the Incas kept
  their records in. It is the new name everywhere: the window, Start, the tray, the program
  file, `Khipu.exe`, and the ZIP and the folder inside it. A new copy does not take over an old
  one's folder, so to bring your expansions along: export them from the old copy (Settings ›
  Export and import), close it and delete its folder, download the new ZIP and unzip it, and
  import them there. Files exported before the rename import as they always did. Start with
  Windows has to be switched on again in the new copy.
- **The welcome screen no longer promises "no installation"**, now that there is an edition
  that installs. It says no account instead.
- **A new icon.** The keycap gives way to a small bird on a knotted cord, the same everywhere:
  the program file, Start and its search, the taskbar, the window, the tray and the welcome
  screen. In the tray it follows the taskbar, dark or light, and paused it keeps the same
  shape, only dimmer. It is drawn at the exact size each screen asks for, so it stays sharp at
  any display scale, and small sizes get bolder strokes so the bird still reads at 16 pixels.

## 0.0.4 — 2026-10-04

### Added

- **A launcher of its own for expansions, on Alt+Space, from any application.** It searches the
  library and fires the expansion you pick, without opening the main window. It opens over
  whatever is in front, even with the app tucked away in the tray, as a small bar with the
  library's list under it: type to narrow the list, arrows and Enter to pick, Esc or a click
  elsewhere to close. The expansion lands where the cursor was, whole and at once, and words in
  front of it are no longer eaten. Espanso's own search bar is switched off, since only one of the
  two can have the shortcut.
- **The launcher's shortcut is chosen in Settings.** Click the box and press it, the way a game
  takes a key: a key with Ctrl, Alt or Win, an F key or another key that stands alone, or the
  middle or side buttons of the mouse. Esc or a click elsewhere leaves the old one in place, a
  shortcut another program already holds is turned down with a line saying so, and a button
  beside it goes back to Alt+Space.

### Changed

- **The first run is a new welcome, four short steps instead of one long page.** The app's mark,
  name and version; then what an expansion is, shown rather than told — `:hola` turning into a
  greeting, `:fecha` into today's date, `:firma` into a signature at the foot of an email, typed
  out and replaced one after the other; then trying `:espanso` for real in a box; then whether to
  start with Windows, with the pointer acting out how to bring the icon out from behind the
  tray's little arrow. Under each step, one small note: that it is free, private and needs neither
  an installation nor the internet, that it is light enough for the computer not to notice it,
  that expansions can be paused from the tray, and that starting with Windows can be changed later
  in Settings. Next and Back stay in the same place on every step, with dots for where you are,
  and each step slides in. With Windows' animation effects off, nothing moves: the examples and
  the tray are shown still.
- **The first run speaks Windows' language** — Spanish, Filipino or Hindi when Windows is in one
  of them, English otherwise. It used to be English for everyone until the language was changed
  in Settings.
- **The app name is written consistently** everywhere it is shown: the window
  title, the welcome, the messages, the start-up switch and the program's description in the Task
  Manager, and also the file itself, the executable, the ZIP and the folder inside it. It
  is the same app; only the two words were separated. A computer that already started the app
  with Windows goes on doing so: the first time the new file opens in the same folder, it moves
  that entry to the new name and the new file. The recommended way to update, though, is a fresh
  copy: export everything from the old one, unzip the new one and import it there.
- **The tip on searching from any application names the shortcut in the app's language**:
  «Alt+Espacio» in Spanish, the way Windows writes it, instead of «Alt+Space» in every language.
- **The quick guide is in a new order, and says more.** Searching from any application comes
  second, right after finding and editing, and says how to pick (arrows and Enter, or a click),
  that Esc closes it and where the shortcut is changed; the table of keys moves to the end. A new
  topic shows how to build a lookup list: give a set of triggers the same first letters, such as
  `:dddparacetamol`, and typing `ddd` in either search lists them all. The Settings topic covers
  the launcher's shortcut too. Inside a topic, the name of each part is now in Semibold with room
  above it, so it reads as a heading rather than as one more sentence.
- **What you type to fire an expansion is called a trigger everywhere** («activador» in Spanish).
  The guide, the welcome, the editor and the folder options called it a shortcut, the same word
  as for keyboard shortcuts.
- **Espanso is 2.4.1**, the latest, up from 2.4.0. Its one fix is in how a match file is read:
  a value written without quotes inside `[ ]` or `{ }` no longer trips it up.

### Fixed

- **The guide says Backspace undoes an expansion that fired by mistake.** It said Esc, which does
  nothing of the kind; it is Backspace, pressed right after.
- **A text box clicked in the app always shows that it is selected.** Now and then the boxes
  took the typing but showed neither their highlight nor the blinking line, and clicking again did
  not bring them back; hiding the window to the tray and opening it again did. The app took its
  own word for whether the window had the keyboard, and one notice from Windows lost along the way
  left it sure that it had not. It now asks Windows on every frame.
- **The search box is as wide as it was meant to be.** It came out 44 points narrower than the
  room set aside for it, which left it and the folder picker beside it off-centre under the
  title.

## 0.0.3 — 2026-09-30

### Changed

- **Moving the pointer over the list, and scrolling it, costs about a third of the processor it
  did.** Each frame used to wait for the monitor inside the graphics driver, which on NVIDIA
  keeps a core busy the whole time it waits. It now waits for Windows' compositor instead, which
  costs nothing while waiting. Measured on a 200 Hz monitor: 70–100 % of a core down to 32–43 %
  while hovering, 111–114 % down to 33–42 % while scrolling, with the same 200 frames a second.
- **With the app in a different theme from Windows', hovering costs half of what it did again.**
  Light over a dark Windows, or dark over a light one, made the app repaint its title bar's
  colour on every frame, because the window never reports the colour it was given. It now reads
  the colour the bar is actually wearing, which costs next to nothing, and repaints it only when
  Windows has put its own back, as it does when one of its settings changes. Measured over 2,000
  expansions: 38–46 % of a core down to 17–25 % while hovering, with the bar then still repainted
  about twenty times in every thousand frames; reading its colour first took that to none.
  Nothing changes for the app set to follow Windows.
- **Every frame does a third less work, and the app takes 8 MB less memory.** Before drawing,
  the interface toolkit handed the graphics context back to the driver and took it again, twice a
  frame, on Windows only. It now skips that when the context is already in place. Measured over
  2,000 expansions following Windows' theme: 19–24 % of a core down to 13–18 % while hovering,
  22–26 % down to 13–14 % while scrolling, and 85–89 MB of the app's own memory down to 79–80.
- **Hovering over a long list, and scrolling it, takes an eighth less of each frame.** Rows far
  off screen were each handed in turn to the code that draws a row, only to be told to leave a
  gap; whole runs of them are now passed over in one step, landing exactly where the row-by-row
  steps did. Frames with no key pressed no longer go through the list's keyboard, and the folder
  menu prepares its lines only while it is open. Measured over 2,000 expansions, in the time each
  frame spends building the window: 220 µs down to 191 while hovering, 245 µs down to 213 while
  scrolling. The list comes out the same, pixel for pixel.
- **The window opens sooner, and a third sooner when espanso was not running.** Finding espanso
  running, or starting it, used to come before the window was made; the two now happen at once,
  and the status beside the title is still what espanso answered. Measured to the window being on
  screen: 317–348 ms down to 271–301 with espanso running, 694–711 ms down to 504–518 with it
  stopped.
- **Text seen for the first time is drawn in a quarter of the time**, which halves the first
  frame. The interface toolkit prepares each letter's shape the first time it appears, and a
  mismatch in how it recorded the font's weight made it redo a slow step for nearly every letter
  of the Regular weight and of the triggers' face. The letters come out exactly as before, pixel
  for pixel. Measured at start-up: 31 ms of drawing letters down to 7.5, and the window on screen
  in 252–254 ms instead of 271–301 (473–486 instead of 504–518 with espanso stopped).
- **Saving no longer freezes the window.** Espanso is restarted after every save so it picks up
  the change, and the window used to stop until it was back: half a second at best, up to six
  when it is slow, right as the list scrolls to the saved row. The window now says what was
  saved at once and carries on; only a restart that fails comes back to say so, under what was
  saved. Pause and Quit wait for a restart under way, so neither can reach an espanso that is
  being replaced. Measured against the real espanso: each save froze the window for 764–797 ms
  in 0.0.2, and for 5–64 ms now.
- Applying a folder's prefix to its expansions reports a failed restart under the count of
  what was changed, as every other save does, instead of in its place.
- **Every question to espanso is answered in half the time**: start-up, pause and resume, and
  the check after a restart. The app looked for espanso's answer every 30 ms and, because
  Windows rounds that up, usually saw it on the second look. It is now woken by the answer
  itself: a status check went from 67 ms to 37–39 ms, measured against the real espanso.
- **Opening a long list no longer takes 75 MB for a moment.** The list only lays out the rows
  near the screen, but on the first frame of every start it laid out all of them, because it
  waited a frame to use the height it had just measured. With 2,000 expansions, the peak at
  start-up went from 140 MB to about 90.
- **The fonts no longer take memory of the app's own.** Each face used to be copied whole into
  the app; it is now read straight from the Windows file, whose pages are shared with every
  other program drawing in Segoe UI. 5 MB less of the app's own memory, 10 MB in Hindi.

### Fixed

- **The detail beside the list shows the text with its line breaks**, and its copy button copies
  them. Both used the list's one-line preview, so a three-line signature read, and was copied, as
  one line.
- **Starting with Windows starts hidden in the tray**, as it was always meant to. The start-up
  entry asked for it, but the window was being shown anyway right after it first drew itself,
  so it opened at every login. Now only the tray icon appears, and a click on it opens the
  window.

## 0.0.2 — 2026-09-25

What changed since 0.0.1. Designs that were tried along the way and replaced before publishing
are not listed.

### Added

- **Pick the folders when exporting and importing.** Export asks which folders to include;
  import reads the file first and offers the folders that file actually turned out to hold. The
  expansions that belong to no folder are a choice of their own, not a leftover. The question is
  skipped when there is only one folder, because a question with one answer is not a question.
- **Deleting a folder now asks first**, in the same style as the expansion warning, and the
  folder's page says beside the button that its expansions go with it.
- **An inspector beside the list.** Choosing a row shows its whole trigger, its text (wrapped,
  scrollable, with a copy button), its folder, **Edit** and a `…` menu to move or delete it. On
  a narrow window it takes the place of the list, with **Back**.
- **Choosing several expansions** is an explicit mode, entered from the `…` menu, or with Ctrl-
  or Shift-click on a row. Changing folder or search clears the selection and says so.
- **Keyboard shortcuts.** Ctrl+N new, Ctrl+L or Ctrl+F search, arrows and Enter in the list, F2
  folder options, Del delete (always asked), Ctrl+S save, Esc backs out one layer at a time.
  None of them act while text is being typed. They are shown in tooltips, menus and the guide.
- **The editor asks before throwing away unsaved changes**, and only when there is something to
  lose.
- **EspansoManager has its own icon**, in Explorer, on the window and in the notification area.
  The executable used to have none, and the tray borrowed Espanso's. The tray icon follows the light or dark colour of the taskbar,
  and paused is a different shape, not only a different colour.
- **Contrast themes are followed.** With a Windows contrast theme on, the app is drawn in the
  colours chosen for it in Windows' settings.
- **Emoji are drawn with the font Windows itself uses** for them, instead of the small one
  bundled with the interface toolkit. `👍` and `💡` used to be an illegible tangle and a bare
  ring; now they read as what they are. They remain single-colour: the toolkit this app draws
  with paints every glyph in one flat colour, so colour emoji are not possible, and the Windows
  colour emoji font would have added 12 MB to the download without changing a single pixel.
  The app's own small icons are deliberately not drawn from it, so no button changed shape.

### Changed

- **A new, quieter interface.** One library with nothing permanently docked beside it:
  - A centred title, with the real state of Espanso on its left — a dot and **Active**,
    **Paused** or **Not responding**, which is what Espanso answered, not what the app assumes —
    and three borderless commands on its right: pause/resume, new, and a `…` menu.
  - Under it, a short centred search and an **All folders** menu that picks which folder is
    shown.
  - Rows are the trigger in a monospaced face and a one-line preview, split by faint lines.
  - The editor, the folder page, the guide and the welcome screen have no cards, numbers or
    subtitles: headings and space do the grouping. The editor's **Save / Cancel** is always on
    screen, and a text draft survives switching to a date and back.
  - Saving and coming back keeps the folder, the search and the scroll position. The saved row
    scrolls into view and is briefly tinted.
- **Settings is a dialog.** It opens in the middle of the window over the dimmed list and cannot
  be moved; Esc, the cross or a click outside it closes it. It names its five settings and
  nothing else: the explanations moved to the guide, under a new **Settings** topic, and so did
  the credit to Espanso's author. What export and import report is shown inside the dialog.
  Turning start-with-Windows on or off no longer posts a banner (the switch already says so); a
  failure still does. On a short window the dialog scrolls under a fixed title.
- **The colours are Windows 11's own**, in light and in dark, and the accent is the one chosen in
  Windows' settings, in the shade Windows itself uses for that theme.
- **The title bar uses Mica**, the Windows 11 material that takes a faint tint from the desktop
  wallpaper. Windows only draws it while the window is active, and a solid-colour desktop gives it
  nothing to tint with. Versions of Windows older than 11 ignore it.
- **Fluid hover.** One soft highlight glides from row to row under the pointer instead of each
  row lighting up and going dark on its own. The same glide runs through the command bar, every
  menu, the switches in Settings and the topics of the guide. Outlined buttons keep their own
  hover, because their fill is part of their shape.
- **Windows' animation effects switch applies to the whole app, live.** With it off, nothing
  travels, slides or fades, and the change takes effect without restarting. The mouse wheel
  keeps its short smoothing: Windows keeps that under a separate setting of its own.
- **Every dialog is the same dialog.** Move, new folder, delete confirmations and the export and
  import folder pickers share one frame, one margin and one button order: action first, then
  Cancel, as Windows does it. Their width shrinks with the window. The pickers are a list of
  folders with a check; a new folder is made with **Create**, not **Save**.
- **The warning shown before deleting expansions is drawn inside the app.** It used to be a
  system dialog, which meant it always looked light even in dark theme and matched nothing else
  on screen. It now follows the theme, lists the expansions **in the same order as the list
  behind it**, folds a long selection into a "Show N more" line instead of running off the edge
  of the window, and hands keyboard focus back where it came from when it closes. There is no
  warning triangle beside the heading, on purpose: Windows 11 does not use one in its own
  dialogs, and the red sentence and the red button already say what kind of question this is.
  Its **Delete** button is legible in light theme, and text being typed into a form survives
  cancelling it.
- **Keyboard focus is visible.** Tab draws a ring around the focused control in both themes.
  Before, only text boxes showed where the keyboard was.
- **Counts agree with their nouns** in all four languages ("1 expansion", not "1 expansions").
- The smallest window is now 620×540 (it was 620×480).
- The start-up switch reads **Start EspansoManager with Windows**, without "(and Espanso)".

### Fixed

- **Emptying a folder no longer deletes it.** A folder that existed only because of what was in
  it vanished when the last expansion was moved out. Folders like this came from an import or
  from typing a new name in the editor. It now stays, empty, like one made with **New folder**.
- **Import no longer counts duplicates as additions.** The folder picker offered "2 will be
  added" when one of them already existed. It now counts only what will really be added. It
  hides folders that would add nothing, and reports what was skipped.
- **A failed restart no longer hides the import result.** The Espanso error used to replace
  "Added: N". Now the result comes first and the error below it.
- **Saving to a read-only `base.yml` keeps what you typed.** The change used to stay in memory
  though not on disk, and the draft was lost. Now the editor stays open with the draft intact,
  and the import is undone in the same way.
- **Hindi buttons were empty boxes.** The Devanagari face was missing from the font family that
  button labels use. Pause, New expansion, Settings and the rest were illegible.
- **Text ran off the right edge** of the welcome screen and the quick guide in narrow windows.
- **"Back" and the other link-style buttons that start a line** have their first letter on the
  page's left edge, like every other line. Their invisible padding put them 14 px further in.
- **A trigger made only of symbols can be created.** `:--`, `:_` and `:—` were refused with
  "the trigger cannot be empty", which was not what had happened: the word box was being read
  as a second prefix, which left no word at all. A word box holding nothing but symbols is now
  a word. The same rule reached two other places — "apply the current prefix to my existing
  expansions" would have rewritten `:--` to just `:`, and one such trigger in a folder used to
  refuse that whole folder's prefix change; both now leave it exactly as it is.
- **"Start with Windows" tells the truth about whether it will.** The switch only checked that
  a start-up entry with our name existed. An entry naming a copy of the app in a folder that
  has since been moved or renamed starts nothing, and an entry Windows itself has been switched
  off — in Task Manager's *Startup apps*, in Settings, or by any of the tidy-up utilities people
  run — starts nothing either, because Windows records that decision in a second place and does
  not delete the entry. Both read as on. The switch now checks that the registered command is
  *this* executable and that Windows has not vetoed it, and turning it on repairs both: it
  rewrites the path and withdraws the veto.
- **Text boxes losing focus on their own.** Clicking the search box, or a box in the
  new-expansion form, sometimes left it unable to accept a single character. Windows had left
  the thread with no focus window at all while the window itself stayed active, and the app now
  notices and puts focus back.

## 0.0.1 — 2026-09-06

First public release.
