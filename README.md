# tayne

The UI layer [Tango](https://github.com/tangobattle/tango) and Nettai share, for [Slint](https://slint.dev): one focus for keys, pads and pointers, and the widgets that go with it.

- `src/`: the focus (`Nav`). Which control it is on, where the arrows take it, what Enter does there, what a page scrolls to show it, and a held key's repeat.
- `ui/`: the markup, a file for each kind of thing:
  - `nav`: `Focusable`, which tells the focus where a control is; `cursor`: the cursor on it.
  - `text`: labels, headings, notes, messages, facts.
  - `controls`: buttons (with a word, or a drawn sign), the stepper, slider, select, a check's box, the key cap; `bindings`: the controls page, of what presses each button; `field`: the text field.
  - `scroll`: scrolled pages and lists; `rows`: their rows, and a menu's items; `dragged`: a row on its way to another place; `tabs`: a row of tabs.
  - `panels`: panels, group titles, progress bars, a player's ready mark.
  - `dialogs`: what opens over a screen: dialogs, menus, lists to pick from, a phone's sheet; `hints`: the footer of what the keys and a pad's buttons do.
  - `link`: a match's connection, in its corner and its panel; `seek`: a replay's bar, and its input display.
  - `shapes`, `motion`: what the rest is drawn and animated with; `audit`: the check that no text is cut.
- `src/controls.rs`: with the feature `input`, what the controls page (`ui/bindings.slint`) shows of the player's bindings, and asking for one to add.
- `src/input.rs`: with the feature `input`, which keys and gamepad inputs press an app's buttons, what is held, and a pad's directions as moves in the menus.
- `src/files.rs`, `src/clipboard.rs`: with the feature `files`, the player's files (chosen, dropped, saved, or written as they are made) and the clipboard, by a desktop's dialogs, a phone's pickers or a browser's.
- `src/device.rs`: with the feature `device`, what an app asks of the device it runs on: to stay awake, a tap felt under the finger, and on Android how far the bars and the keyboard reach into the window, and what the keyboard types.
- `android/`: the Kotlin those need in an Android app, its activity among it.
- `battlenetwork/`: `tayne-battlenetwork`, the pages of a Battle Network build's editor that both apps have.
- `build/`: `tayne-build`, which tells an app's build script where the markup is, and lists what the app is made of, with its licenses.

## Using it

The markup imports two files the app supplies, as `@app`:

- `control.slint`: the enum `Control`, of every control the focus can be on. Its first is `none`, and it derives `Eq`, `Hash`, `PartialOrd` and `Ord`.
- `skin.slint`: the global `Skin`, with the colors, faces, sizes and durations the widgets are drawn with, how words are put in capitals (`upper`), whether anything moves while nothing happens (`idle-motion`: it costs a redraw every frame), and how the platform differs (touch, the web). It has no switches for the look: both apps' widgets are drawn alike.

Every crate that compiles markup using tayne's says where both are, in its `build.rs`:

```rust
let config = slint_build::CompilerConfiguration::new()
    .with_library_paths(tayne_build::library_paths("ui/tayne"));
```

The markup holds no words: an app hands each widget its text, already translated. What only one app draws goes in a widget's `before` and `after`.

What is put inside a dialog, a menu, a popup or a sheet is laid out in its panel, but its `parent` is still the whole window: it is measured by the frame's `inner-width`, `box-width`, `box-height` or `tall`.

The markup is imported as `@tayne/nav.slint` and so on, and `tayne::app!` ties the focus to the app's window and controls:

```rust
tayne::app! {
    pub struct MyApp {
        ui: my_ui,
        window: AppWindow,
        view: Screen,
        part: Part = Control::part,
        page: Control::page,
    }
}
```

## The pages of a Battle Network build

`tayne-battlenetwork` has the pages a build is edited on. The app fills each page's global, answers its controls, and applies the edits: what a build holds and what its game's rules say are the app's. A page is imported as `@tayne-battlenetwork/<file>`:

- `editor.slint`, all of them by name (`EditorTab`): `BuildTab` draws the page it is given, and on a phone `BuildSheet` the sheet that is open, which the app says in `SheetView`. An app that uses these gets a page added here without naming it.
- `folder.slint`, the folder and the library beside it: `FolderTab`, and on a phone `FolderOverlay`. Its global is `FolderView`. A build of another kind that is chips in slots says its own title, places and sorts (`names`), and an app's own page for one is made of the same `ChipStrip` and `LibraryPane`.
- `patch-cards.slint`, the patch cards, a list or in slots, the library beside them and what they add up to: `PatchCardsTab` and `PatchCardsOverlay`. Its global is `PatchCardsView`.
- `auto-battle.slint`, the auto battle data and the library beside it: `AutoBattleTab` and `AutoBattleOverlay`. Its global is `AutoBattleView`. A game that deals the places by how often each chip was used sets `counted`, and those uses are what is edited.
- `party.slint`, the navi's partners with the programs each carries, and the library beside them, of navis or of programs: `PartyTab` and `PartyOverlay`. Its global is `PartyView`.
- `navi.slint`, the game's navis as cards and the build's navi beside them, with its choices and its forms if it has any: `NaviTab` and `NaviOverlay`. Its global is `NaviView`. An app with controls of its own around the page on a phone says how much room they take (`foot`, `bar`).
- `navicust.slint`, the NaviCust and its programs: `NavicustTab` and `NavicustOverlay`. Its global is `NavicustView`. In Rust, `navicust` has the programs' shapes, where they end on the board, and what the pointer does there.
- `parts.slint`, what the pages are made of: a chip's row, a count against its limit, a library's head and rows.
- `lines.slint`: a part of a build that is a list (a folder, the auto battle data), only looked at, drawn with the folder editor's rows: `LinesPage` and `LinesSheet`.
- `patch-cards_view.slint`: the patch cards, only looked at: `PatchCardsPage` and `PatchCardsSheet`.
- `navicust_view.slint`: a NaviCust that is only looked at, drawn with its editor's board. `NavicustPage` fills a page and scrolls, `NavicustSheet` is as tall as it needs; each is given its own `NavicustBuild`, so more than one can be on the screen.

An app with the pages supplies one more file, `battlenetwork.slint`:

- `Colors`: the pages' colors that `Skin` doesn't have.
- `Layout`: the sizes that `Skin` doesn't have.
- `Words`: every word the pages show, in the app's language. One left out fails the build.

Its `Control` has their controls. The folder's are `slot` and `clear`, the patch cards' `card`, `clear`, `lib-up` and `lib-down`, the auto battle data's `places-page`, `places-place` and `clear`, and a library's are `lib-close`, `lib-direction`, `lib-regular`, `lib-remove`, `lib-rows`, `lib-search`, `lib-sort` and `lib-tag`. A row dragged is `Drag`'s to tell the app of. The NaviCust's are `cell`, `clear`, `color`, `compress`, `drag`, `open-programs`, `programs`, `programs-close`, `programs-search`, `remove`, `turn` and `turn-back`. An app that can't say what a NaviCust does sets `has-effects` to false, and the page leaves those panels out.

## A setting that is taken

The arrows move the focus past everything. On a control that holds a value, Enter takes it; Left and Right then change it, and Enter or Back lets it go.

## Keys and gamepads

The feature `input` adds `tayne::input`. An app names its buttons and their usual inputs (`Bound`); `Bindings` is what presses each now, and goes in the settings as it is. The app hands every key and every one of [anypad](https://github.com/bigfarts/anypad)'s events to `Down`:

```rust
for event in gamepads.poll() {
    down.pad(&event);
    if let Some(direction) = moves.event(&event, now) {
        // A move in the menus. (`Moves::due` has the repeats of one held.)
    }
}
for button in bindings.held(&down) {
    ...
}
```

A button can have any number of keys, pad buttons, sticks' directions and triggers, and one of those can press several buttons. To bind one, take the next key, or the first of the pads' events that `Input::meant` says is one.

## Files and the clipboard

The feature `files` adds `tayne::files` and `tayne::clipboard`. A dialog is a future for the window's thread:

```rust
slint::spawn_local(async move {
    for file in tayne::files::open(Filter { kind: "Saves", extensions: &["sav"] }).await? {
        keep(file.name().to_owned(), file.read().await?);
    }
    ...
});
```

- In a browser, ask for one from a click or a key, and build with `--cfg=web_sys_unstable_apis`.
- On Android, build `android/` into the APK, tell R8 to `-keep class tayne.Files { *; }`, and have ndk-context know the activity. To copy a picture (the feature `pictures`), the app needs a `FileProvider` named `<package>.files` whose paths include the cache folder's `tayne/clipboard/`.

## The device

The feature `device` adds `tayne::device`:

- Hold an `Awake` while a game runs: a phone keeps its screen on, and a Mac gives a covered window its time.
- `tap()` is felt under the finger that presses a button drawn on a phone's screen.
- On Android, the app's activity is `tayne.Activity`, or one made of it. Build `android/` into the APK, with anypad's Kotlin and GameActivity, and tell R8 to `-keep class tayne.** { *; }`. Name every change of configuration in the manifest's `configChanges`: the process ends if Android destroys the activity. In `android_main`, call `attach` first and `set_platform` before the first window; name the window with `set_window`; and look at `insets()` and `in_front()` as time goes by.

## License

[MPL-2.0](LICENSE)
