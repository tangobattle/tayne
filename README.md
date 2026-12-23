# tayne

The UI layer [Tango](https://github.com/tangobattle/tango) and Nettai share, for [Slint](https://slint.dev): one focus for keys, pads and pointers, and the widgets that go with it.

- `src/`: the focus (`Nav`). Which control it is on, where the arrows take it, what Enter does there, what a page scrolls to show it, and a held key's repeat.
- `ui/`: the markup. `Focusable`, which tells the focus where a control is; the cursor; scrolled pages and lists; the button, stepper, slider, select, text field and key cap; and what animations are made of.
- `build/`: `tayne-build`, which tells an app's build script where the markup is.

## Using it

The markup imports two files the app supplies, as `@app`:

- `control.slint`: the enum `Control`, of every control the focus can be on. Its first is `none`, and it derives `Eq`, `Hash`, `PartialOrd` and `Ord`.
- `skin.slint`: the global `Skin`, with the colors, faces and durations the widgets are drawn with, whether anything moves while nothing happens (`idle-motion`: it costs a redraw every frame), and how the platform differs (touch, the web). It has no switches for the look: both apps' widgets are drawn alike.

Every crate that compiles markup using tayne's says where both are, in its `build.rs`:

```rust
let config = slint_build::CompilerConfiguration::new()
    .with_library_paths(tayne_build::library_paths("ui/tayne"));
```

The markup is then imported as `@tayne/nav.slint` and so on, and `tayne::app!` ties the focus to the app's window and controls:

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

## A setting that is taken

The arrows move the focus past everything. On a control that holds a value, Enter takes it; Left and Right then change it, and Enter or Back lets it go.

## License

[MPL-2.0](LICENSE)
