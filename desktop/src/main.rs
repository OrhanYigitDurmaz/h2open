//! h2open desktop app (GPUI): the Kasa / satış screen, behind a login. The products
//! come from the server; customers and calls are still sample data.

mod api;
mod cart;
mod catalog;
mod counter;
mod format;
mod login;
mod shell;

use std::borrow::Cow;
use std::sync::Arc;

use gpui::*;
use gpui_component::{Root, Theme, ThemeMode, TitleBar};

/// Inter, as in the web app. One file per weight: GPUI draws a variable font at
/// its default weight only, so bold text would look regular.
const INTER: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/inter/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/inter/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/inter/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/inter/Inter-Bold.ttf"),
];

fn main() {
    let client = Arc::new(api::Client::from_environment());
    let shell_client = client.clone();
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx| {
            cx.text_system()
                .add_fonts(INTER.map(Cow::Borrowed).to_vec())
                .expect("the bundled Inter files are valid fonts");
            gpui_component::init(cx);
            // The h2open look: dark, square corners.
            Theme::change(ThemeMode::Dark, None, cx);
            Theme::update(cx, |theme| {
                theme.font_family = "Inter".into();
                theme.radius = px(0.);
                theme.radius_lg = px(0.);
                // The web app's dark primary, oklch(0.424 0.199 265.6) ≈ #193cb8.
                theme.colors.primary = rgb(0x193cb8).into();
                theme.colors.primary_hover = rgb(0x1d4ed8).into();
                theme.colors.primary_active = rgb(0x1e3a8a).into();
                theme.colors.primary_foreground = rgb(0xeff6ff).into();
                // Filled buttons have their own copies of the primary colors.
                theme.colors.button_primary = theme.colors.primary;
                theme.colors.button_primary_hover = theme.colors.primary_hover;
                theme.colors.button_primary_active = theme.colors.primary_active;
                theme.colors.button_primary_foreground = theme.colors.primary_foreground;
                theme.colors.ring = rgb(0x3b82f6).into();
            });

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Maximized(Bounds::centered(
                    None,
                    size(px(1440.), px(900.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("h2open".into()),
                    ..TitleBar::title_bar_options()
                }),
                // GNOME draws no title bar for Wayland apps, so the app draws its own.
                window_decorations: Some(WindowDecorations::Client),
                ..TitleBar::window_options()
            };
            cx.open_window(options, move |window, cx| {
                let shell = cx.new(|cx| shell::Shell::new(shell_client, window, cx));
                // Root draws the dialogs and notifications over the screen.
                cx.new(|cx| Root::new(shell, window, cx))
            })
            .detach_and_log_err(cx);
        });

    // The window is closed: do not leave the login open on the server.
    if let Some(token) = client.take_token() {
        client.end_login(&token);
    }
}
