//! The window's content: its title bar, and under it the login or, once
//! someone has logged in, the counter.

use std::sync::Arc;

use gpui::*;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit_assets::IconName;

use crate::api::Client;
use crate::counter::{Counter, Leave};
use crate::login::{LoggedIn, Login};

enum Screen {
    Login(Entity<Login>),
    Counter(Entity<Counter>),
}

pub struct Shell {
    client: Arc<Client>,
    screen: Screen,
    /// Kept for the next login; the password never is.
    username: String,
    /// Listens to the screen that is shown.
    _subscription: Subscription,
}

impl Shell {
    pub fn new(client: Arc<Client>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (screen, subscription) = Self::login(&client, "", None, window, cx);
        Self {
            client,
            screen,
            username: String::new(),
            _subscription: subscription,
        }
    }

    fn login(
        client: &Arc<Client>,
        username: &str,
        error: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Screen, Subscription) {
        let login = cx.new(|cx| Login::new(client.clone(), username, error, window, cx));
        let subscription = cx.subscribe_in(&login, window, |this, _, LoggedIn(user), window, cx| {
            this.username.clone_from(&user.username);
            let counter = cx.new(|cx| Counter::new(this.client.clone(), user.clone(), window, cx));
            this._subscription = cx.subscribe_in(&counter, window, |this, _, leave, window, cx| {
                this.log_out(leave, window, cx);
            });
            this.screen = Screen::Counter(counter);
            cx.notify();
        });
        (Screen::Login(login), subscription)
    }

    fn log_out(&mut self, leave: &Leave, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(token) = self.client.take_token() {
            let client = self.client.clone();
            cx.background_spawn(async move { client.end_login(&token) }).detach();
        }
        let error = match leave {
            Leave::LogOut => None,
            Leave::LoggedOut => Some("Your login has expired. Log in again.".into()),
        };
        (self.screen, self._subscription) = Self::login(&self.client, &self.username, error, window, cx);
        cx.notify();
    }

    /// Drag it to move the window, double-click it to maximize; it has the
    /// minimize, maximize and close buttons.
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.screen {
            Screen::Login(_) => "Log in",
            Screen::Counter(_) => "Kasa / satış",
        };
        TitleBar::new().child(
            h_flex()
                .gap_2()
                .text_sm()
                .child(Icon::new(IconName::Droplet).small().text_color(cx.theme().primary))
                .child(div().font_weight(FontWeight::BOLD).child("h2open"))
                .child(div().text_color(cx.theme().muted_foreground).child(title)),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = match &self.screen {
            Screen::Login(login) => login.clone().into_any_element(),
            Screen::Counter(counter) => counter.clone().into_any_element(),
        };
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(div().flex_1().min_h_0().w_full().child(screen))
    }
}
