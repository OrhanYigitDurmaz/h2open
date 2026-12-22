//! The login screen.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit_assets::IconName;

use crate::api::{Client, User};

/// Someone logged in.
pub struct LoggedIn(pub User);

pub struct Login {
    client: Arc<Client>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    error: Option<SharedString>,
    /// The login under way, if any.
    attempt: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<LoggedIn> for Login {}

impl Login {
    /// `username` is who was logged in before, or empty; `error` is why they no
    /// longer are, if they did not log out.
    pub fn new(
        client: Arc<Client>,
        username: &str,
        error: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = username.to_owned();
        let username = cx.new(|cx| InputState::new(window, cx).default_value(name.clone()));
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        let first = if name.is_empty() { &username } else { &password };
        window.focus(&first.read(cx).focus_handle(cx), cx);

        let subscriptions = [
            cx.subscribe_in(&username, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    window.focus(&this.password.read(cx).focus_handle(cx), cx);
                }
            }),
            cx.subscribe_in(&password, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
            }),
        ];
        Self {
            client,
            username,
            password,
            error,
            attempt: None,
            _subscriptions: subscriptions,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.attempt.is_some() {
            return;
        }
        cx.notify();
        let username = self.username.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).value().to_string();
        if username.is_empty() || password.is_empty() {
            self.error = Some("Enter your username and password.".into());
            let empty = if username.is_empty() {
                &self.username
            } else {
                &self.password
            };
            window.focus(&empty.read(cx).focus_handle(cx), cx);
            return;
        }
        self.error = None;
        let client = self.client.clone();
        let answer = cx.background_spawn(async move { client.login(&username, &password) });
        self.attempt = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            // The window may have closed meanwhile.
            let _ = this.update_in(cx, |this, window, cx| {
                this.attempt = None;
                this.password.update(cx, |input, cx| input.set_value("", window, cx));
                match answer {
                    Ok(user) => cx.emit(LoggedIn(user)),
                    Err(error) => {
                        this.error = Some(error.to_string().into());
                        window.focus(&this.password.read(cx).focus_handle(cx), cx);
                    }
                }
                cx.notify();
            });
        }));
    }
}

impl Render for Login {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.attempt.is_some();
        let muted = cx.theme().muted_foreground;
        let field = |label: &'static str, input: &Entity<InputState>| {
            v_flex()
                .gap_1p5()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
                .child(Input::new(input).disabled(busy))
        };
        v_flex().size_full().items_center().justify_center().child(
            v_flex()
                .w(px(360.))
                .p_6()
                .gap_4()
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .gap_2()
                                .mb_1()
                                .child(Icon::new(IconName::Droplet).small().text_color(cx.theme().primary))
                                .child(div().text_sm().font_weight(FontWeight::BOLD).child("h2open")),
                        )
                        .child(div().text_xl().font_weight(FontWeight::BOLD).child("Log in"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child("Use the account your admin gave you."),
                        ),
                )
                .child(field("Username", &self.username))
                .child(field("Password", &self.password))
                .when_some(self.error.clone(), |card, error| {
                    card.child(div().text_sm().text_color(cx.theme().danger).child(error))
                })
                .child(
                    Button::new("log-in")
                        .primary()
                        .w_full()
                        .label(if busy { "Logging in…" } else { "Log in" })
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                ),
        )
    }
}
