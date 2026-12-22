# Sabitori

**Languages**: English · [日本語](README.ja.md)

> A Rust GPU UI framework — wgpu + Taffy + cosmic-text. Declarative API targeting both desktop and WASM.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024-orange.svg)](Cargo.toml)

**Status**: pre-release (`0.67.0`). The core feature set is in place and the WASM target builds via `templates/wasm/`. Consumers are expected to depend on a **git tag** — the crates depend on each other by path and `include_str!` their shaders from outside the crate. See [CHANGELOG.md](CHANGELOG.md) for what landed in each version, and [ROADMAP.md](ROADMAP.md) for what is planned.

## Features

- **Declarative builder API** — compose trees with `div() / text() / button() / image()`
- **CSS-shaped layout** — flexbox *and* grid via Taffy, plus `align-self`, `align-content`, `aspect-ratio`, `z-index`, `text-align`
- **GPU rendering** — wgpu + SDF shaders for rounded corners, borders, shadows, and gradients in a single pass
- **WASM-first** — WebGPU preferred with WebGL2 fallback; canvas auto-binding via winit's web extension
- **Spring physics animation** — snappy / gentle / bouncy presets + 11 easing functions + keyframes
- **Unified input** — mouse / touch / pen abstracted as `Pointer`; Japanese IME with inline preedit and a correctly positioned caret
- **Headless testing** — drive a whole app with no window and no GPU via `sabitori::testing::Harness`
- **Accessibility scaffolding** — `.role()` / `.label()` / `.heading(n)` describe the tree for assistive tech
- **Markdown renderer** — CommonMark + GFM (tables / strikethrough / footnotes) + TOC
- **TUI components** — Block / StatusBar / Spinner / Typewriter for terminal-style UIs
- **MIT purity** — `cargo deny` automatically rejects AGPL/GPL dependencies

## Quick Start

```rust
use sabitori::*;

struct App { clicks: u32 }

impl DeclarativeApp for App {
    fn title(&self) -> &str { "Hello Sabitori" }
    fn size(&self) -> (f32, f32) { (800.0, 600.0) }

    fn view(&self, ctx: &ViewContext) -> Element {
        div()
            .w(Px(ctx.width)).h(Px(ctx.height))
            .bg(Color::from_hex("#1a1b26"))
            .flex_col()
            .items_center()
            .justify_center()
            .gap(16.0)
            .children([
                text(format!("Clicks: {}", self.clicks))
                    .font_size(24.0)
                    .color(Color::from_hex("#c0caf5")),
                button("Click Me")
                    .accent(Color::from_hex("#7aa2f7"))
                    .click(ctx, "btn", |app: &mut App| app.clicks += 1),
            ])
    }
}

fn main() {
    sabitori::run_declarative(App { clicks: 0 });
}
```

Anything you want to interact with needs an id — that is what click, hover, focus, and scroll are keyed on. Keep ids unique: when two elements share one, pressing either runs the second one's handler. A debug build logs both mistakes, a missing id and a shared one.

**Write what a click does next to the element that gets clicked:**

```rust
div().click(ctx, "save", |app: &mut App| app.saved = true)
```

`click` assigns the id and registers the handler in one call, so there is no second place to keep in sync. The handler always takes your app — the type you pass to `run_declarative` — not a part of it. For a list, capture the index instead of parsing it back out of the id:

```rust
div().click(ctx, format!("row-{i}"), move |app: &mut App| app.selected = Some(i))
```

The older form — `.id("save")` plus a `fn on_click(&mut self, id: &str)` that matches on strings — still works and is still there for dynamic dispatch. But a typo in either string compiles fine and silently does nothing, so prefer `click`.

## The five things people get wrong

These come up more than everything else combined. Each has exactly one correct form.

### 1. Scrolling

**Give the container `.scroll(id)` and let the runtime own the offset.**

```rust
div().scroll("file-list").flex_1().flex_col().children(rows)
```

That is the whole wiring. The runtime routes the wheel, runs the momentum spring, and keeps the position across frames. Do **not** implement `on_scroll` for it — the wheel is already delivered, so adding your own handler scrolls twice.

Read the position back with `ctx.scroll_info("file-list")`, and scroll programmatically by returning from `scroll_intents()`. Each intent moves only the axes it names (`ScrollIntent::x` / `::y` / `::xy`), so scrolling one axis never resets the other:

```rust
fn scroll_intents(&mut self) -> Vec<ScrollIntent> {
    self.pending.take().map(|y| ScrollIntent::y("file-list", y)).into_iter().collect()
}
```

For long lists, ask the runtime which rows are visible and pad the rest with spacers so the scrollbar length matches the real data:

```rust
let (first, count) = ctx.visible_range("file-list", ROW_H);
```

`virtual_list(ctx, id, &items, row_h, render)` does that for you.

The other model is `.scroll_manual(x, y)`, where **your app** owns the offset and the runtime never touches it. Pick one; the type says which.

Two wheel details. A `.scroll(id)` container only consumes the wheel while it can still move in that direction; at its end the event falls through to the next container out, and finally to `on_scroll_xy`. And the raw wheel reaches `on_input` **first**, as `InputEvent::Wheel` with the cursor position, modifiers, and trackpad phase, so Cmd+wheel zoom is written there — return `true` and nothing scrolls:

```rust
fn on_input(&mut self, ev: &InputEvent) -> bool {
    match ev {
        InputEvent::Wheel { position, delta_y, modifiers, .. } if modifiers.meta => {
            self.zoom_at(*position, *delta_y);
            true // consumed: nothing scrolls
        }
        _ => false,
    }
}
```

### 2. Text input and the IME

**Put `text_input` in `view()`. That is the entire wiring.**

```rust
struct App { name: TextInputState, saved: Option<String> }

impl DeclarativeApp for App {
    fn view(&self, ctx: &ViewContext) -> Element {
        div().flex_col().children([
            text_input(ctx, "name", &self.name, &TextInputStyle::default_dark()),
            button("Save").click(ctx, "save", |app: &mut App| app.saved = Some(app.name.text())),
        ])
    }
}
```

Nothing else. Keystrokes, IME composition, paste, caret blink, focus state, and the position of the OS candidate window are all handled by the runtime, because the widget registers itself with the `ViewContext` when it builds. There is no `on_focused_input`, no `tick`, no `ime_cursor_area` to forget.

Japanese conversion shows inline with the caret **inside** the preedit, which is how you can tell what is being converted.

Read and write the value through accessors — `text()`, `set_text()`, `clear()`, `is_focused()`, `is_composing()`. The state is a cheap-to-clone shared handle, which is what lets `view(&self)` hand it to the runtime.

If you hand-roll a text field instead (your own element declaring `Role::TextInput`), wiring is back on you — and the runtime will warn, once, when typed characters reach nothing:

```rust
assert!(h.unrouted_text_inputs().is_empty());
```


For a wrapping, multi-line field use `text_area` — same state type, same zero wiring:

```rust
text_area(ctx, "memo", &self.memo, &TextInputStyle::default_dark(), 6)  // 6 lines tall
```

| | `text_input` | `text_area` |
|---|---|---|
| Enter | bubbles to your app (form submit) | inserts a newline |
| Paste | newlines collapse to spaces | newlines preserved |
| ↑ ↓ | bubble to your app | move one **visual** line |
| Home / End | ends of the string | ends of the **visual** line |

"Visual line" is the point: moving by logical line (`\n`) makes one keypress jump a whole wrapped paragraph. `Cmd+Enter` still bubbles out, so you can bind it to "send".

### 3. Focus and keyboard

Elements with `.focusable` take focus on click and via Tab. Keys go to `on_focused_input(id, event)` first; whatever is unhandled falls through to `on_input(event)`.

**`on_input` returning `true` suppresses the built-in behavior** for that key (copy, paste, Escape, Tab). Return `false` when you did not consume it, or you will silently kill the defaults.

### 4. Testing

Apps are testable with no window and no GPU:

```rust
use sabitori::testing::Harness;

let mut h = Harness::new(App::default(), 800.0, 600.0);
h.frame();                  // build + layout
h.click("name");            // focus the field by id
h.text("hello");            // typed input goes to the focused element
h.click("save");            // now the handler sees the typed value
h.scroll("file-list", 400.0);
h.settle();                 // let springs finish (needed for scroll_intents)
assert_eq!(h.app().saved.as_deref(), Some("hello"));
assert!(h.mistakes().is_empty());  // duplicate or missing ids, `click` on the wrong type
```

`mistakes()` collects what compiles and then quietly does nothing. It needs no clicking: an element counts as soon as `frame()` puts it on screen. Running the app in a debug build logs the same lines.

`frame()` does not advance time. Anything spring-driven — momentum scroll, `scroll_intents`, style animation — needs `tick(dt)` or `settle()`.

### 5. Animating in `tick` without saying so

**If `tick(dt)` moves what is on screen, override `is_animating`.**

```rust
fn is_animating(&self) -> bool { true }   // particles, spinners, a clock
fn tick(&mut self, dt: f32) { self.t += dt; }
```

The runtime does not redraw a frame that nothing asked for. It sees its own
animators — scroll springs, style, presence, drag, tooltip delay, and the caret
of a built-in `text_input` — but it cannot see your state. Move a particle in
`tick` without saying so and **the screen stops until the next input event.**

For a one-off change (a worker thread finished, a toast expired) use
`poll_dirty` instead — it is asked once per tick and clears when read.

Returning `false` from `lazy_render` opts the whole window out and redraws
unconditionally. That was the default through 0.8.0; it costs roughly a core
and a slice of the GPU on an idle window, so reach for `is_animating` first.

`run_scene` (`SceneApp`) follows the same rule. **If `render_scene` animates
off its own clock, say so** — an orbiting camera or a particle field comes with
no UI event, so without `is_animating` the scene itself stops until the next
click.

## Layout

Flexbox and grid, both backed by Taffy. If you know CSS you already know this — the names match.

```rust
// Flex
let toolbar = div().flex_row().items_center().justify_between().gap(8.0);

// Grid — a fixed sidebar and a body that takes the rest
let shell = grid()
    .grid_cols([Track::px(240.0), Track::fr(1.0)])
    .gap(12.0)
    .children([sidebar, body]);

// A header spanning every column
let sheet = grid()
    .grid_cols(Track::repeat(3, Track::fr(1.0)))
    .children([header.col_span(3), a, b, c]);
```

`Track` is CSS `minmax(min, max)`: build one with `Track::px / pct / fr / auto / min_content / max_content / minmax`, and repeat it with `Track::repeat(n, track)`. `auto-fill` / `auto-fit` are not implemented — you pick the count.

| | |
|---|---|
| One child opting out of the parent's alignment | `.self_start()` `.self_center()` `.self_end()` `.self_stretch()` |
| Distributing wrapped **lines** | `.align_content(..)` on a `.wrap()` container |
| Locking width-to-height | `.aspect(16.0 / 9.0)` |
| Stacking order among siblings | `.z(5)` |
| Aligning wrapped text | `.text_center()` `.text_right()` |

Three of these have a precondition worth knowing before you decide they are broken:

- **`.aspect()` loses to stretch.** In a `flex_col` the default `align_items: stretch` already fixes the child's width; with two sides determined there is nothing for the ratio to decide. Add `.self_start()` when you want height to drive width.
- **`.text_center()` needs a width.** A text element sizes to its content, and content-sized boxes have no slack to align within. Inside a `flex_col` it stretches to the parent and just works; inside a `flex_row` it will not.
- **`.z()` does not escape the parent**, exactly like a CSS stacking context. It reorders siblings — paint order *and* click order together. To lift something above the whole tree (popups, context menus) use `.overlay()`.

The cheapest hidden element is one you don't emit — that removes its layout cost too. To show or hide by window width, `display: none` is `.hidden()` / `.shown()`, combined with `.at(..)` (`.at(SizeClass::Compact, |e| e.hidden())`).

## Widgets

Two kinds, and the split is the API:

- **State** is a struct you keep on your app: `TextInputState`, `TableState`, `DropdownState`, `SplitPaneState`.
- **Visuals** are free functions you call from `view()`: `text_input(ctx, id, &state, &style) -> Element`.

Element-producing entry points come in four shapes today. **The ones you reach for most — text fields, tables, trees — are all `(ctx, id, &state, &style)`**; the rest are listed below. Unifying them is still open ([#67](https://github.com/Mutafika/sabitori/issues/67)).

| Shape | Call | What uses it |
|---|---|---|
| `(ctx, id, &state, &style)` | `text_input(ctx, "name", &self.name, &style)` | `text_input`, `text_area`, `table`, `tree_view`, `split_pane`, `virtual_list` |
| `(id, …)` — no ctx, colors passed in | `checkbox("agree", "I agree", self.agreed, TEXT, ACCENT, BORDER)` | everything in `sabitori_core::forms` (`checkbox`, `radio`, `slider`, `segment_control`, `progress_bar`, `numeric_input`, `collapsing_header`, `dropdown_trigger`) |
| Methods on the state, plus click interpretation | `self.select.trigger(&style, ctx.hovered.as_deref())` with `menu_inline(..)`, then `handle_click(id)` | `DropdownState`, `DatePickerState`, `ColorPickerState`, `MenuBarState` |
| Builds an overlay the app ticks itself | `modal.to_overlay(..)` | `Modal`, `ToastManager`, `ContextMenuState` |

Besides `default_dark()`, every style type above has **`from_theme(&ctx.theme)`**, so a light business UI (`AppTheme::light()`) does not mean re-assigning colors per widget.

```rust
div().flex_col().children([
    text_input(ctx, "name", &self.name, &TextInputStyle::default_dark()),
    table(ctx, "files", &self.files, &TableStyle::default_dark()),
    tree_view(ctx, "tree", &self.tree, &TreeViewStyle::default_dark()),
])
```

## Accessibility

The window is a GPU surface, so screen readers see nothing unless the tree says what things are. `button()` declares `Role::Button` on its own; describe the rest:

```rust
let close = div().id("close").role(Role::Button).label("Close");   // icon-only button
let heading = text("Settings").role(Role::Heading).heading(2);
```

The tree reaches the OS. On native, an [accesskit](https://accesskit.dev) adapter is attached to the app window, so VoiceOver / NVDA / Orca read the UI and can activate it — a screen reader pressing a button runs the same handler a mouse click would. Nothing is sent while no assistive technology is listening, so the cost of having it is close to zero.

Reading order is the order you wrote things in, and plain text is part of the tree (body copy is read, not just controls). A control's name comes from `.label()` if you set one, otherwise from the text inside it — so `button("Save")` already announces itself. Only what is currently on screen is exposed: rows scrolled out of a list are absent until they scroll back in.

## Examples

```bash
cargo run --example declarative   # Declarative API + hover + click
cargo run --example anim          # Spring animation + mouse follow
cargo run --example effects       # 4 GPU effects (spotlight / magnetic / gravity / fluid)
cargo run --example gpu_flex      # 10,000-particle physics simulation
cargo run --example showcase      # 30-demo grid + modal zoom (low-level: drives GpuRenderer directly)
cargo run --example layout        # Taffy Flexbox layout
cargo run --example text          # cosmic-text integration
cargo run --example tui_demo      # ANSI-based TUI dashboard
cargo run --example tui_gallery   # Component gallery, 55 demos, TUI / Modern skins (tables, trees, split panes, masks, blend modes, SVG, vertical text, window buttons…)
cargo run --example filer         # File manager — runtime-managed scroll, virtualized rows
cargo run --example hello         # Low-level API (`SabitoriApp` trait)
cargo run --example hot_reload    # Hot-reload demo (below)
```

## Hot Reload (experimental)

Edit `view()`, hit save, and the screen updates **while the app keeps its state**.
It uses [subsecond](https://crates.io/crates/subsecond), which patches machine code
into the running process. The patches come from the Dioxus CLI, so you launch with
`dx serve` rather than `cargo run`.

Turning it on is one feature flag — no code changes:

```toml
[dependencies]
sabitori = { git = "https://github.com/Mutafika/sabitori", tag = "v0.67.0", features = ["hot-reload"] }
```

```bash
cargo install dioxus-cli   # once
dx serve --hot-patch       # from your app's crate root, instead of `cargo run`
```

Edit `src/main.rs` and save. The app logs `hot-reload: パッチ適用` on each patch it
applies; measured at roughly 0.7–1.0s per edit on an M2 Max (the first patch after
launch is slower — it warms the patch cache).

**`dx` only watches `<crate>/src`, `<crate>/tests`, and `Cargo.toml`.** Code outside
those paths is invisible to it, so your app has to live in a crate's `src/`. That
also means the bundled `examples/hot_reload.rs` — which this repo keeps at the
workspace root, outside any crate — **cannot hot reload from here**. Read it as a
starting point, copy it into your own crate's `src/main.rs`, and run `dx serve`
there.

- **Reloaded**: the bodies of `view()` / `overlay_view()` / `view_for()` and everything
  they call — layout, colors, copy, branches
- **Not reloaded**: adding, removing, or retyping a field on your state struct. The
  memory layout changes, so `dx` falls back to a full restart
- subsecond only engages when `debug_assertions` is on. In release the boundary folds
  into a plain call, so shipping with the feature enabled costs nothing at runtime
- With no devserver present it disables itself silently — `cargo run` is unchanged
- Native only. On WASM, use `trunk serve` live reload

## Architecture

A 13-crate workspace:

```
sabitori (umbrella)
├── sabitori-core      Element builders / core types / form controls / TUI components
├── sabitori-gpu       wgpu SDF renderer / OrbitCamera / image textures
├── sabitori-style     Theme / ANSI palette / StyleProps (layout types re-exported from core)
├── sabitori-layout    Taffy wrapper (Flexbox + Grid)
├── sabitori-scene     NodeTree / hit test / state management
├── sabitori-input     Pointer abstraction / IME / focus / delivery table
├── sabitori-anim      Spring / Easing / Keyframe / specialized states
├── sabitori-text      cosmic-text integration / glyph atlas
├── sabitori-widgets   Stateful widgets (state structs + Element functions)
├── sabitori-window    winit runtime / EmbeddedRunner
├── sabitori-markdown  Markdown → Element conversion
└── sabitori-net       HTTP fetch (reqwest / wasm fetch). Pulled in by sabitori only with feature `net` (off by default)
```

`sabitori-reel` sits outside the umbrella: it renders a scene — an `Element` tree as a pure function of the frame — offscreen to a PNG sequence or an MP4 (via `ffmpeg`), for programmatic motion-graphics video. Motion blur, rotating / blurring / masking whole subtrees, per-glyph motion, paths, vertical text, SVG and video clips are all available; see the crate docs for a minimal scene.

## WASM Target

`templates/wasm/` contains a `Trunk.toml` + `index.html` template along with a README covering the common pitfalls.

```bash
# One-time setup
rustup target add wasm32-unknown-unknown
cargo install trunk

# Copy the template into your app
cp templates/wasm/{Trunk.toml,index.html} /path/to/your-app/

# Dev server / production build
trunk serve            # hot reload on localhost:8080
trunk build --release  # optimized assets in dist/
```

For WASM-specific requirements (the `webgl` feature on `wgpu`, bundling fonts, the WebGL2 varying limit, etc.) see [`templates/wasm/README.md`](templates/wasm/README.md).

## Roadmap

See [ROADMAP.md](ROADMAP.md) for implemented features and outstanding areas.

Notable open items:
- macOS native integration (NSStatusItem / transparent NSWindow / notifications)
- Physical units (`Mm` / `Pt`) and accurate PPI detection
- crates.io publishing prep (metadata cleanup + `release-plz` automation)

## License

[MIT](LICENSE). For third-party licenses and references to standard techniques used, see [NOTICE.md](NOTICE.md).

## Requirements

- Rust 1.88+ (edition 2024)
- A wgpu 30-compatible GPU backend (Vulkan / Metal / DX12 / WebGPU / WebGL2)
