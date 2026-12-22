//! The Kasa / satış screen from the Stitch design (`code.flow.html`), built from
//! stock gpui-component parts. Sample data only: nothing talks to the server.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, TitleBar, WindowExt as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    date_picker::{DatePicker, DatePickerState},
    h_flex,
    input::{Input, InputEvent, InputState},
    kbd::Kbd,
    notification::Notification,
    sidebar::{Sidebar, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuItem},
    tab::{Tab, TabBar},
    table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow},
    tag::Tag,
    v_flex,
};
use gpui_kit_assets::IconName;
use jiff::civil::Weekday;

use crate::cart::{Cart, Category, Customer, Delivery, Payment, product_key, sample_catalog, sample_customers};
use crate::format::{self, money, tr_contains};

/// How long a lone digit waits for `×` before it counts as a product key.
const DIGIT_WAIT: Duration = Duration::from_millis(600);

const SCREENS: [(&str, IconName, &str); 7] = [
    ("Kasa / satış", IconName::Store, "F2"),
    ("Siparişler", IconName::ReceiptText, "F3"),
    ("Dağıtım & havuz", IconName::Truck, "F4"),
    ("Müşteriler", IconName::Users, "F5"),
    ("Çağrı geçmişi", IconName::PhoneCall, "F6"),
    ("Veresiye & cari", IconName::Wallet, "F7"),
    ("Stok & depo", IconName::Boxes, "F8"),
];

pub struct Counter {
    focus: FocusHandle,
    cart: Cart,
    customers: Vec<Customer>,
    customer: Option<usize>,
    category: Option<Category>,
    search: Entity<InputState>,
    scan: Entity<InputState>,
    delivery_day: Entity<DatePickerState>,
    /// The incoming call the receipt belongs to, until it is put aside.
    call_active: bool,
    digit_timer: Option<Task<()>>,
    _clock: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Counter {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Müşteri ara: ad, telefon, adres"));
        let scan = cx.new(|cx| InputState::new(window, cx).placeholder("Barkod veya ürün adı"));
        let delivery_day = cx.new(|cx| {
            let mut state = DatePickerState::new(window, cx)
                .date_format("%d.%m.%Y")
                .first_day_of_week(Weekday::Monday);
            state.set_date(jiff::ZonedDateTime::now().date(), window, cx);
            state
        });

        let subscriptions = vec![
            cx.subscribe_in(&search, window, |_, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&scan, window, Self::on_scan),
        ];

        // Repaint the header clock.
        let clock = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(15)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });

        window.focus(&focus, cx);
        Self {
            focus,
            cart: Cart::new(sample_catalog()),
            customers: sample_customers(),
            customer: Some(0),
            category: None,
            search,
            scan,
            delivery_day,
            call_active: true,
            digit_timer: None,
            _clock: clock,
            _subscriptions: subscriptions,
        }
    }

    fn on_scan(&mut self, state: &Entity<InputState>, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::PressEnter { .. }) {
            return;
        }
        let text = state.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let matches: Vec<usize> = (0..self.cart.products.len())
            .filter(|&i| tr_contains(self.cart.products[i].name, &text) || self.cart.products[i].id == text)
            .collect();
        if let [only] = matches[..] {
            let quantity = self.cart.pending.unwrap_or(1);
            self.cart.add(only, quantity);
            state.update(cx, |s, cx| s.set_value("", window, cx));
            window.focus(&self.focus, cx);
        } else {
            let message = if matches.is_empty() {
                format!("“{text}” bulunamadı")
            } else {
                format!("“{text}” {} ürünle eşleşti, daha fazla yazın", matches.len())
            };
            window.push_notification(Notification::warning(message), cx);
        }
        cx.notify();
    }

    fn typing(&self, window: &Window, cx: &App) -> bool {
        self.search.read(cx).focus_handle(cx).is_focused(window)
            || self.scan.read(cx).focus_handle(cx).is_focused(window)
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let m = &stroke.modifiers;
        let key = stroke.key.as_str();

        // Keys that work everywhere, even in a field.
        match (key, m.control, m.alt) {
            ("f1", false, false) => return self.open_shortcuts(window, cx),
            ("k", true, false) => {
                window.focus(&self.search.read(cx).focus_handle(cx), cx);
                return cx.stop_propagation();
            }
            ("f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8", false, false) => {
                window.push_notification("Bu ekran prototipte yok; yalnızca Kasa / satış var.", cx);
                return cx.stop_propagation();
            }
            ("escape", false, false) if self.typing(window, cx) => {
                window.focus(&self.focus, cx);
                return cx.stop_propagation();
            }
            _ => {}
        }
        if self.typing(window, cx) || m.control || m.platform {
            return;
        }

        let typed = stroke.key_char.as_deref().unwrap_or(key);
        if m.alt {
            match key {
                "t" => self.toggle_delivery(),
                "n" => self.cart.payment = Payment::Cash,
                "k" => self.cart.payment = Payment::Card,
                "h" => self.cart.payment = Payment::Transfer,
                "v" => self.cart.payment = Payment::Credit,
                "b" => self.hold(window, cx),
                "r" => self.repeat_last_order(),
                "u" => window.focus(&self.scan.read(cx).focus_handle(cx), cx),
                _ => return,
            }
        } else if typed.len() == 1 && typed.as_bytes()[0].is_ascii_digit() {
            let digit = char::from(typed.as_bytes()[0]);
            self.cart.digit(digit);
            if !self.cart.digits.is_empty() {
                self.schedule_flush(cx);
            }
        } else {
            match (key, typed) {
                (_, "*" | "x" | "X" | "×") => {
                    self.digit_timer = None;
                    self.cart.times();
                }
                ("up", _) => self.cart.move_selection(false),
                ("down", _) => self.cart.move_selection(true),
                (_, "+") => self.cart.change_quantity(true),
                (_, "-") => self.cart.change_quantity(false),
                ("delete", _) => self.cart.remove_selected(),
                ("enter", _) => self.commit(window, cx),
                ("escape", _) => self.escape(window, cx),
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn schedule_flush(&mut self, cx: &mut Context<Self>) {
        self.digit_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DIGIT_WAIT).await;
            let _ = this.update(cx, |this, cx| {
                this.cart.flush_digits();
                cx.notify();
            });
        }));
    }

    fn toggle_delivery(&mut self) {
        self.cart.delivery = match self.cart.delivery {
            Delivery::Courier => Delivery::Counter,
            Delivery::Counter => Delivery::Courier,
        };
    }

    fn repeat_last_order(&mut self) {
        if self.customer.is_some() {
            self.cart.add(0, 2);
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.digit_timer = None;
        if self.cart.clear_quantity() {
            return;
        }
        if self.call_active {
            self.call_active = false;
            window.push_notification("Çağrı köşede bekliyor (F9 ile dönülür).", cx);
            return;
        }
        if !self.cart.lines.is_empty() {
            self.cart.clear();
            window.push_notification("Fiş iptal edildi.", cx);
        }
    }

    fn hold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cart.lines.is_empty() {
            return;
        }
        self.cart.clear();
        window.push_notification(Notification::info("Fiş #8812 bekletmeye alındı."), cx);
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cart.lines.is_empty() {
            return;
        }
        let total = money(self.cart.total());
        let how = match self.cart.delivery {
            Delivery::Courier => "kuryeye gönderildi",
            Delivery::Counter => "kapatıldı",
        };
        let day = self.delivery_day.read(cx).date().format("%d.%m.%Y").unwrap_or_default();
        let payment = self.cart.payment.label();
        self.cart.clear();
        window.push_notification(
            Notification::success(format!("Sipariş {how}: {total}, {}, teslim {day}", payment)),
            cx,
        );
    }

    fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.open_dialog(cx, |dialog, _, cx| {
            dialog.title("Kısayollar").w(px(720.)).child(shortcut_guide(cx))
        });
    }

    fn select_customer(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.customer = Some(index);
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // ---- Rendering -------------------------------------------------------

    /// The window's own title bar: drag to move, double-click to maximize, and
    /// the minimize, maximize and close buttons.
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        TitleBar::new().child(
            h_flex()
                .gap_2()
                .text_sm()
                .child(Icon::new(IconName::Droplet).small().text_color(cx.theme().primary))
                .child(div().font_weight(FontWeight::BOLD).child("h2open"))
                .child(div().text_color(cx.theme().muted_foreground).child(SCREENS[0].0)),
        )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let now = jiff::ZonedDateTime::now();
        let day = format::day_name(now.weekday().to_monday_zero_offset());
        h_flex()
            .h(px(52.))
            .px_4()
            .gap_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(Tag::warning().small().child("2 geciken · 4 havuzda bekliyor"))
                    .child(Kbd::label("F4")),
            )
            .child(
                h_flex().w(px(360.)).flex_shrink_1().gap_2().child(
                    Input::new(&self.search)
                        .prefix(Icon::new(IconName::Search).small())
                        .suffix(Kbd::label("Ctrl K"))
                        .cleanable(true),
                ),
            )
            .child(div().flex_1())
            .child(
                v_flex()
                    .items_end()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(now.strftime("%H:%M").to_string()),
                    )
                    .child(div().text_xs().text_color(cx.theme().muted_foreground).child(day)),
            )
            .child(
                v_flex()
                    .items_end()
                    .child(div().text_sm().child("Kadıköy Merkez Şube"))
                    .child(Tag::success().small().child("Çevrimiçi · yerel DB")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .size(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(cx.theme().secondary)
                            .text_sm()
                            .child("AY"),
                    )
                    .child(
                        v_flex()
                            .child(div().text_sm().child("Ahmet Yılmaz"))
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Kasiyer")),
                    ),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let operations = SidebarMenu::new().children(SCREENS.iter().enumerate().map(|(i, (label, icon, key))| {
            let key = *key;
            SidebarMenuItem::new(*label)
                .id(*label)
                .icon(*icon)
                .active(i == 0)
                .suffix(move |_, _| Kbd::label(key))
        }));
        let admin = SidebarMenu::new()
            .child(SidebarMenuItem::new("Satınalma & tedarik").icon(IconName::Store))
            .child(SidebarMenuItem::new("Ürün kataloğu").icon(IconName::Boxes))
            .child(SidebarMenuItem::new("Sistem ayarları").icon(IconName::Settings));

        Sidebar::new("nav")
            .w(px(240.))
            .header(
                SidebarHeader::new().child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("POS terminal 01"),
                ),
            )
            .child(SidebarGroup::new("Operasyon").child(operations))
            .child(SidebarGroup::new("Yönetim").child(admin))
            .footer(
                SidebarFooter::new().child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Vardiya kasası"),
                        )
                        .child(div().text_xl().font_weight(FontWeight::BOLD).child(money(482_050)))
                        .child(
                            Button::new("guide")
                                .outline()
                                .w_full()
                                .icon(IconName::Info)
                                .label("Kısayollar")
                                .child(Kbd::label("F1"))
                                .on_click(cx.listener(|this, _, window, cx| this.open_shortcuts(window, cx))),
                        ),
                ),
            )
    }

    fn render_call(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let row = h_flex()
            .h(px(44.))
            .px_3()
            .gap_3()
            .border_1()
            .border_color(cx.theme().border);
        if !self.call_active {
            return row
                .child(div().text_color(cx.theme().muted_foreground).child("Aktif çağrı yok"))
                .child(div().flex_1())
                .child(
                    Button::new("back-to-call")
                        .ghost()
                        .small()
                        .label("Bekleyen çağrıya dön")
                        .child(Kbd::label("F9"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.call_active = true;
                            cx.notify();
                        })),
                );
        }
        row.child(div().text_color(cx.theme().success).child("● Görüşmede"))
            .child(div().font_weight(FontWeight::BOLD).child("0532 418 22 61"))
            .child(div().child("Işıl Gündüz · 00:42"))
            .child(
                div()
                    .text_color(cx.theme().success)
                    .text_sm()
                    .child("Fiş bu çağrıya bağlı"),
            )
            .child(div().flex_1())
            .child(
                Button::new("call-later")
                    .ghost()
                    .small()
                    .label("Sonraya bırak")
                    .child(Kbd::label("Esc"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.call_active = false;
                        cx.notify();
                    })),
            )
    }

    fn render_customer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = v_flex()
            .w(px(300.))
            .flex_none()
            .h_full()
            .p_3()
            .gap_3()
            .border_1()
            .border_color(cx.theme().border);
        let query = self.search.read(cx).value().trim().to_owned();
        if !query.is_empty() {
            let hits: Vec<usize> = self
                .customers
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    tr_contains(c.name, &query)
                        || tr_contains(c.address, &query)
                        || c.phone.replace(' ', "").contains(&query.replace(' ', ""))
                })
                .map(|(i, _)| i)
                .collect();
            let count = hits.len();
            return panel
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("“{query}” için {count} müşteri")),
                )
                .children(hits.into_iter().map(|i| {
                    let c = &self.customers[i];
                    Button::new(("hit", i))
                        .outline()
                        .w_full()
                        .child(
                            v_flex()
                                .items_start()
                                .child(div().font_weight(FontWeight::BOLD).child(c.name))
                                .child(div().text_xs().child(format!("{} · {}", c.phone, c.address))),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| this.select_customer(i, window, cx)))
                }));
        }
        let Some(c) = self.customer.and_then(|i| self.customers.get(i)) else {
            return panel.child(div().child("Müşteri seçilmedi"));
        };
        let muted = cx.theme().muted_foreground;
        panel
            .child(
                h_flex()
                    .child(div().flex_1().text_sm().font_weight(FontWeight::BOLD).child("Müşteri"))
                    .child(Kbd::label("Ctrl K")),
            )
            .child(div().text_xl().font_weight(FontWeight::BOLD).child(c.name))
            .child(div().text_sm().text_color(muted).child(c.phone))
            .child(div().text_sm().child(c.address))
            .when(!c.directions.is_empty(), |el| {
                el.child(div().text_sm().text_color(muted).child(c.directions))
            })
            .when(!c.notes.is_empty(), |el| {
                el.child(div().text_sm().text_color(cx.theme().warning).child(c.notes))
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Tag::secondary()
                            .small()
                            .child(format!("Emanette {} şişe", c.bottles_held)),
                    )
                    .when(c.debt > 0, |el| {
                        el.child(Tag::danger().small().child(format!("Borç {}", money(c.debt))))
                    }),
            )
            .child(div().text_xs().text_color(muted).child("Son sipariş"))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().text_sm().child(c.last_order))
                    .child(
                        Button::new("repeat")
                            .flex_none()
                            .outline()
                            .small()
                            .label("Tekrarla")
                            .child(Kbd::label("Alt R"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.repeat_last_order();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_catalog(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let selected_tab = self
            .category
            .and_then(|c| Category::ALL.iter().position(|&x| x == c))
            .map_or(0, |i| i + 1);
        let pending = if !self.cart.digits.is_empty() {
            format!("{} · × basın", self.cart.digits)
        } else if let Some(n) = self.cart.pending {
            format!("{n} × ürün tuşu")
        } else {
            "Miktar: sayı ×".to_owned()
        };

        let products = self
            .cart
            .products
            .iter()
            .enumerate()
            .filter(|(_, p)| self.category.is_none_or(|c| p.category == c));
        let tiles = div().flex().flex_wrap().gap_2().children(products.map(|(i, p)| {
            Button::new(("product", i))
                .outline()
                .w(px(180.))
                .h(px(84.))
                .child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .items_start()
                        .child(
                            h_flex()
                                .w_full()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::BOLD)
                                        .child(p.name),
                                )
                                .children(product_key(i).map(|k| Kbd::label(k.to_string()))),
                        )
                        .child(div().text_sm().child(money(p.price)))
                        .when(p.deposit > 0, |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("depozito {}", money(p.deposit))),
                            )
                        }),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    let quantity = this.cart.pending.unwrap_or(1);
                    this.cart.add(i, quantity);
                    window.focus(&this.focus, cx);
                    cx.notify();
                }))
        }));

        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_3()
            .gap_3()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                TabBar::new("categories")
                    .pill()
                    .selected_index(selected_tab)
                    .child(Tab::new().label("Tümü"))
                    .children(Category::ALL.iter().map(|c| Tab::new().label(c.label())))
                    .on_click(move |index, _, cx| {
                        view.update(cx, |this, cx| {
                            this.category = index.checked_sub(1).and_then(|i| Category::ALL.get(i).copied());
                            cx.notify();
                        });
                    }),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.scan).prefix(Icon::new(IconName::Search).small())),
                    )
                    .child(div().text_sm().text_color(cx.theme().muted_foreground).child(pending)),
            )
            .child(tiles)
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child("Miktar: sayı, sonra × (veya X), sonra ürün tuşu. Örnek 3 × 1"),
                    )
                    .child(
                        Button::new("no-barcode")
                            .flex_none()
                            .ghost()
                            .small()
                            .label("Barkodsuz ürün")
                            .child(Kbd::label("Alt U"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.scan.read(cx).focus_handle(cx), cx)
                            })),
                    ),
            )
    }

    fn render_receipt(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let selected_bg = theme.secondary;
        let rows = self.cart.lines.iter().enumerate().map(|(row, line)| {
            let p = &self.cart.products[line.product];
            TableRow::new()
                .id(("line", line.product))
                .when(self.cart.selected == Some(row), |r| r.bg(selected_bg))
                .child(TableCell::new().child(p.name))
                .child(TableCell::new().text_right().child(line.quantity.to_string()))
                .child(TableCell::new().text_right().child(money(self.cart.line_total(line))))
        });
        let table = Table::new()
            .small()
            .child(
                TableHeader::new().child(
                    TableRow::new()
                        .child(TableHead::new().child("Ürün"))
                        .child(TableHead::new().text_right().child("Adet"))
                        .child(TableHead::new().text_right().child("Tutar")),
                ),
            )
            .child(TableBody::new().children(rows));

        let courier = self.cart.delivery == Delivery::Courier;
        let summary_row = |label: &'static str, value: String| {
            h_flex()
                .text_sm()
                .child(div().flex_1().text_color(muted).child(label))
                .child(value)
        };

        v_flex()
            .w(px(380.))
            .flex_none()
            .h_full()
            .p_3()
            .gap_3()
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child("Aktif fiş #8812"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{} satır", self.cart.lines.len())),
                    ),
            )
            .child(div().flex_1().child(if self.cart.lines.is_empty() {
                div()
                    .text_sm()
                    .text_color(muted)
                    .child("Fiş boş. Ürün tuşlarına (1–0) basın.")
                    .into_any_element()
            } else {
                table.into_any_element()
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("minus")
                            .outline()
                            .small()
                            .icon(IconName::Minus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cart.change_quantity(false);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("plus")
                            .outline()
                            .small()
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cart.change_quantity(true);
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("delete-line")
                            .ghost()
                            .small()
                            .label("Satırı sil")
                            .child(Kbd::label("Del"))
                            .disabled(self.cart.selected.is_none())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cart.remove_selected();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_xs().text_color(muted).child("Teslimat"))
                    .child(Kbd::label("Alt T"))
                    .child(div().flex_1())
                    .child(
                        ButtonGroup::new("delivery")
                            .outline()
                            .small()
                            .child(
                                Button::new("courier")
                                    .icon(IconName::Truck)
                                    .label("Kuryeyle teslim")
                                    .selected(courier),
                            )
                            .child(
                                Button::new("counter")
                                    .icon(IconName::Store)
                                    .label("Tezgâhtan")
                                    .selected(!courier),
                            )
                            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                                this.cart.delivery = if selected.first() == Some(&1) {
                                    Delivery::Counter
                                } else {
                                    Delivery::Courier
                                };
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().text_xs().text_color(muted).child("Teslim günü"))
                    .child(div().w(px(200.)).child(DatePicker::new(&self.delivery_day).small())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("Geri alınan boş şişe: {}", self.cart.empties_back)),
                    )
                    .child(
                        Button::new("empty-minus")
                            .outline()
                            .xsmall()
                            .icon(IconName::Minus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cart.empties_back = this.cart.empties_back.saturating_sub(1);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("empty-plus")
                            .outline()
                            .xsmall()
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cart.empties_back += 1;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(summary_row("Ürünler", money(self.cart.goods())))
                    .child(summary_row("Depozito", money(self.cart.deposits())))
                    .child(
                        h_flex()
                            .items_end()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Toplam"))
                                    .child(div().text_xs().text_color(muted).child("KDV dahil")),
                            )
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(FontWeight::BOLD)
                                    .child(money(self.cart.total())),
                            ),
                    ),
            )
            .child(div().text_xs().text_color(muted).child("Ödeme"))
            .child(h_flex().gap_2().flex_wrap().children(Payment::ALL.iter().map(|&p| {
                Button::new(p.label())
                    .outline()
                    .small()
                    .label(p.label())
                    .child(Kbd::label(p.key()))
                    .selected(self.cart.payment == p)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cart.payment = p;
                        cx.notify();
                    }))
            })))
            .child(
                Button::new("commit")
                    .primary()
                    .large()
                    .w_full()
                    .icon(IconName::Check)
                    .label(if courier {
                        "Onayla, kuryeye gönder"
                    } else {
                        "Satışı kapat"
                    })
                    .child(Kbd::label("Enter"))
                    .disabled(self.cart.lines.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.commit(window, cx))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("hold")
                            .outline()
                            .flex_1()
                            .label("Beklet")
                            .child(Kbd::label("Alt B"))
                            .on_click(cx.listener(|this, _, window, cx| this.hold(window, cx))),
                    )
                    .child(
                        Button::new("cancel")
                            .danger()
                            .flex_1()
                            .label("İptal")
                            .child(Kbd::label("Esc"))
                            .on_click(cx.listener(|this, _, window, cx| this.escape(window, cx))),
                    ),
            )
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = |keys: &'static str, what: &'static str| h_flex().gap_1().child(Kbd::label(keys)).child(what);
        h_flex()
            .h(px(36.))
            .px_3()
            .gap_4()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .border_t_1()
            .border_color(cx.theme().border)
            .child(hint("1–0", "Ürün"))
            .child(hint("↑ ↓", "Satır"))
            .child(hint("+ −", "Adet"))
            .child(hint("Del", "Satırı sil"))
            .child(hint("Alt R", "Son siparişi tekrarla"))
            .child(hint("F2–F8", "Ekranlar"))
            .child(hint("F1", "Tüm kısayollar"))
            .child(div().flex_1())
            .child("POS terminal 01 · GPUI prototipi")
    }
}

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.render_header(cx))
            .child(
                v_flex().flex_1().p_3().gap_3().child(self.render_call(cx)).child(
                    h_flex()
                        .flex_1()
                        .items_start()
                        .gap_3()
                        .child(self.render_customer(cx))
                        .child(self.render_catalog(cx))
                        .child(self.render_receipt(cx)),
                ),
            )
            .child(self.render_footer(cx));

        v_flex()
            .id("counter")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_sidebar(cx))
                    .child(screen),
            )
    }
}

const GUIDE: [(&str, &[(&str, &str)]); 4] = [
    (
        "Fiş",
        &[
            ("Ürün ekle", "1 – 0"),
            ("Miktarlı ekle, örnek 3 adet ürün 1", "3 × 1"),
            ("Satır seç", "↑ ↓"),
            ("Adet artır / azalt", "+ −"),
            ("Satırı sil", "Del"),
            ("Son siparişi tekrarla", "Alt R"),
            ("Barkodsuz ürün", "Alt U"),
        ],
    ),
    (
        "Teslimat ve ödeme",
        &[
            ("Kurye / tezgâh", "Alt T"),
            ("Nakit", "Alt N"),
            ("Kart", "Alt K"),
            ("Havale / EFT, tezgâhta", "Alt H"),
            ("Veresiye", "Alt V"),
            ("Onayla", "Enter"),
        ],
    ),
    (
        "Çağrı ve fiş durumu",
        &[
            ("Çağrıyı sonraya bırak, köşede bekler", "Esc"),
            ("Müşteri ara", "Ctrl K"),
            ("Fişi beklet", "Alt B"),
            ("Miktarı temizle, sonra fişi iptal et", "Esc"),
        ],
    ),
    (
        "Ekranlar",
        &[
            ("Kısayollar", "F1"),
            ("Kasa / satış", "F2"),
            ("Siparişler", "F3"),
            ("Çağrı geçmişi", "F6"),
        ],
    ),
];

fn shortcut_guide(cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .gap_6()
        .children(GUIDE.iter().map(|(title, keys)| {
            v_flex()
                .w(px(320.))
                .gap_1()
                .child(div().font_weight(FontWeight::BOLD).mb_1().child(*title))
                .children(keys.iter().map(|(what, key)| {
                    h_flex()
                        .text_sm()
                        .child(div().flex_1().text_color(cx.theme().muted_foreground).child(*what))
                        .child(Kbd::label(*key))
                }))
        }))
}
