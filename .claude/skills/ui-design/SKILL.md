---
name: ui-design
description: How to design, redesign, critique and polish ludwie's UI, which is all Rust (egui, in the app and in the browser), with the design skills carried into egui and checked on screenshots. Use it before any change to how the studio looks or behaves (colours, type, spacing, a window, a panel, a part, keys, motion), before reviewing a screen, before running /impeccable on ludwie, and whenever a design skill's advice speaks of HTML, CSS or web pages.
---

# Designing ludwie's UI

## Stay in Rust

ludwie's UI is Rust. The studio, in the app on Mac, Windows and Linux and in the browser, is one egui app
(`crates/ludwie-ui`) that draws everything itself ([0008](../../../docs/src/design/0008-egui.md)).

- Never move any of it to HTML, CSS, JavaScript, a webview or a web framework. `deny.toml` bans their crates.
- Never make a web page to do what the studio can do.
- Never sketch or mock up a screen in HTML. A sketch is egui too: a scratch Rust program, or the studio itself with
  the change in it.

The skills here were written mostly for the web. Take their method and their judgement, and carry their advice into
egui with the table below. These of their tools do not apply to the studio, so do not use them on it:

- Impeccable's `live`, `generate`, `shot`, `detect` and `extract`, and its design hook (it is off);
- the HTML sketches and the decision page of its direction rounds: draw the directions in egui and show them as
  pictures.

| The skill says | In ludwie |
|---|---|
| a design token, a CSS variable | a swatch in `theme.rs` (`TEXT`, `PANEL`, `WELL`, `ACCENT`, …) with its value in `DARK` and `LIGHT`; a size or a radius as a constant beside the part that uses it |
| a component and its variants | a function in `widgets.rs` (`dialog`, `head`, `foot`, `primary`, `segmented`, `option_card`, `chip`, `pill`, `field`, …) |
| flexbox, grid, gap, padding | egui's layouts (`horizontal`, `vertical`, `Grid`, `allocate_ui_with_layout`), a `Frame`'s margins, `ui.spacing_mut()` |
| `:hover`, `:active`, `:focus-visible` | `Response::hovered`, `is_pointer_button_down_on`, `has_focus`; the ring of `widgets::focus_ring` |
| ARIA roles and labels | AccessKit, through `widgets::accessible` |
| media queries, breakpoints | the window's size, from 1100 × 680 points to a full screen (`ui.available_size()`) |
| transitions, keyframes | `ctx.animate_value_with_time` and `animate_bool_with_time`, repainting while it moves |
| a web font, `font-weight` | a static font file per weight in `crates/ludwie-ui/assets/fonts`, registered in `theme.rs`, cut down to the characters shown; its licence beside it, in `NOTICE` and in `docs/src/credits.md` |
| `box-shadow` | `egui::Shadow` on a `Frame`; nothing blurs what is behind it |
| a gradient | a mesh painted by hand, and seldom |
| the browser's devtools, a screenshot | a scripted run's `shot:` ([Seeing it](#seeing-it)) |

## What sets the look

- `DESIGN.md` holds the look: its tokens, type, shapes and parts, and its do's and don'ts. `PRODUCT.md` holds who the
  studio is for, what egui can draw, and each platform's ways.
- The code is the truth:
  - `theme.rs`: the two looks, the swatches by role, the fonts, and the tests that hold text to 4.5:1;
  - `widgets.rs`: the parts;
  - `themes.rs`: themes as data, so every colour of a look has to be a named swatch.
- A change to the look changes `DESIGN.md` and `docs/src/engineering/ui.md` § The design system in the same pull
  request.
- One look on every platform. What differs from one platform to another is behaviour (the window's buttons, the keys,
  the menus, light or dark), never a restyle to look native.

## Which skill for what

- `/impeccable` for the method. Read its craft floor (`reference/craft-floor.md`) before any change.
  - `critique` (scored by its rubric), `polish`, `layout`, `typeset`, `colorize`, `distill`, `bolder` and `quieter`.
  - `clarify`, for the words, held to PRODUCT.md's rules for them.
  - `harden` (errors, empty states, long names), `onboard`, `animate`, `delight` and `shape` (before a new window).
  - `adapt`, for the window's sizes rather than devices.
  - `audit`: its accessibility and state checks apply; its web performance and HTML checks do not.
  - `init` keeps PRODUCT.md, and `document` keeps DESIGN.md.
  - The studio is an Operate surface in Impeccable's terms: precision and restraint, with the brand in the details.
- `macos-design-guidelines` for the Mac app's behaviour: menus, keys, windows, the pointer, alerts, accessibility.
  - Take its rules, never its SwiftUI or AppKit code.
  - Skip its section 9 (system fonts, vibrancy, the system's accent colour): ludwie's look is its own.
- The design plugin, where it is installed: `/design:design-critique` and `/design:accessibility-review` on a
  screenshot, and `/design:ux-copy` for words.
- Windows and Linux have no skill of their own: PRODUCT.md lists their ways.

## Seeing it

Judge screens, not code alone. Shots go under `target/shots/`, which git leaves out.

The studio on the demo song, natively:

```sh
LUDWIE_UI_PLAN='size:1100,680;look:dark;wait:4;shot:target/shots/before-dark-small.png;look:light;wait:1;shot:target/shots/before-light-small.png;exit' \
  cargo run -p ludwie-ui -- --mock
```

The steps are listed in `docs/src/engineering/ui.md` § Scripted runs: `size:`, `look:`, `theme:`, `tab:`, `section:`,
`newsong`, `publish`, `radio`, `click:`, `drag:` and the rest. Write the plan that opens the window being changed.

- In a browser: `cargo xtask web --plan` builds the studio with `?plan=`, which the tests in `site/tests/` drive. The
  live demo, https://ludwie.com/studio/?mock, is the latest release.
- Shoot each screen you change at 1100 × 680 and at 1600 × 1000, in the dark look and the light one, before the change
  and after, and look at them side by side.

## A change to the UI

1. Take the shots before the change.
2. Decide what to change with Impeccable (`critique` first when unsure), against DESIGN.md and PRODUCT.md.
3. Change `theme.rs`, `widgets.rs` or the panel. `cargo test -p ludwie-ui` checks the contrast.
4. Take the shots after, compare them with the ones before, and go again until it is right.
5. Keep DESIGN.md and `ui.md` in step. The pull request shows the shots from before and after.
