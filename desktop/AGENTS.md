# Rules for the h2open desktop app (Rust + GPUI)

These rules hold for all code in `desktop/`. Run `/verify desktop` (or the
commands in `.claude/skills/verify/SKILL.md`) after every change.

## State

Logging in and out is real. Behind it is only the Kasa / satış screen, still
on sample data: no products, customers, orders or incoming calls from the
server yet.

## Layout

- `src/main.rs`: fonts, theme and the one window; ends the login on the server
  after the window closes.
- `src/shell.rs`: the title bar, and which screen is under it.
- `src/login.rs`: the login screen.
- `src/counter.rs`: the Kasa / satış screen and its keys.
- `src/api.rs`: the server client. No GPUI here. The server is at
  `H2OPEN_SERVER_URL`, or `http://127.0.0.1:8000`.
- `src/cart.rs`: the receipt's rules and the sample data. No GPUI here.
- `src/format.rs`: Turkish money, day names, roles and text matching.
- `assets/fonts/inter/`: Inter, one static file per weight. GPUI draws a
  variable font at its default weight only, so do not swap in a variable one.

## Crates

- `gpui` and `gpui_platform` are the official crates from crates.io.
  `gpui-component` pins the exact `gpui` version it is built on, so upgrade
  these together. Do not add `gpui-kit` or the `gpui-pre-*` crates.
- Use stock `gpui-component` widgets and theme colors; do not paint custom
  ones.

## Code

- Logic that can be tested without a window stays out of the views (as in
  `cart.rs`), with tests next to it.
- Money is an integer number of kuruş (`format::Kurus`). Format it with
  `format::money`, never by hand.
- The interface is in Turkish, but the login screen is in English, as in the
  web app.
- Calls to the server block: run them with `cx.background_spawn`. The token
  stays in `api::Client`; views never see or store it, and nothing logs it.
- What the server sends is parsed leniently by hand: a missing required field
  is a failed answer, never a panic. Test new parsers with garbage too.
- Filled buttons take their color from `button_primary*`, not `primary`; set
  both when changing the theme.
- In a flex row, text beside a button needs `min_w_0()` or it pushes the
  button out of its panel.
- GNOME draws no title bar for Wayland apps, so the app draws its own
  (`TitleBar`). X11 without a compositor uses the window manager's.
- `cargo clippy` must pass without warnings.
