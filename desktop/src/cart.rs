//! The receipt being put together at the counter, apart from the UI, and the
//! sample customers shown until they come from the server.

use crate::catalog::Product;
use crate::format::Kurus;

/// More of one thing than any sale has. Typed quantities stop here, so sums
/// cannot overflow.
const MAX_QUANTITY: u32 = 9_999;

/// The product, by name, cannot be sold: it has no price.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoPrice(pub String);

/// The key that adds the product at `index`: `1`…`9`, then `0`.
pub fn product_key(index: usize) -> Option<char> {
    match index {
        0..=8 => char::from_digit(u32::try_from(index + 1).ok()?, 10),
        9 => Some('0'),
        _ => None,
    }
}

/// The product index a key adds.
pub fn key_index(key: char) -> Option<usize> {
    let digit = usize::try_from(key.to_digit(10)?).ok()?;
    Some(if digit == 0 { 9 } else { digit - 1 })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub product: usize,
    pub quantity: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Courier,
    Counter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payment {
    Cash,
    Card,
    Transfer,
    Credit,
}

impl Payment {
    pub const ALL: [Self; 4] = [Self::Cash, Self::Card, Self::Transfer, Self::Credit];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cash => "Nakit",
            Self::Card => "Kart",
            Self::Transfer => "Havale / EFT",
            Self::Credit => "Veresiye",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Cash => "Alt N",
            Self::Card => "Alt K",
            Self::Transfer => "Alt H",
            Self::Credit => "Alt V",
        }
    }
}

/// The receipt: lines, the selected row, and the quantity typed before a product key.
#[derive(Debug)]
pub struct Cart {
    pub products: Vec<Product>,
    pub lines: Vec<Line>,
    pub selected: Option<usize>,
    /// Digits typed so far, before `×` or a product key.
    pub digits: String,
    /// "3 ×": the next product key adds this many.
    pub pending: Option<u32>,
    pub delivery: Delivery,
    pub payment: Payment,
    /// Empties the customer hands back, so no deposit is charged for them.
    pub empties_back: u32,
}

impl Cart {
    pub fn new(products: Vec<Product>) -> Self {
        Self {
            products,
            lines: Vec::new(),
            selected: None,
            digits: String::new(),
            pending: None,
            delivery: Delivery::Courier,
            payment: Payment::Cash,
            empties_back: 0,
        }
    }

    /// Adds `quantity` of a product to its line, or starts one, and selects it.
    /// An unknown product is ignored, as a key may stand for none.
    pub fn add(&mut self, product: usize, quantity: u32) -> Result<(), NoPrice> {
        self.clear_quantity();
        let Some(sold) = self.products.get(product) else {
            return Ok(());
        };
        if sold.price.is_none() {
            return Err(NoPrice(sold.name.clone()));
        }
        let quantity = quantity.clamp(1, MAX_QUANTITY);
        let row = if let Some(row) = self.lines.iter().position(|l| l.product == product) {
            self.lines[row].quantity = (self.lines[row].quantity + quantity).min(MAX_QUANTITY);
            row
        } else {
            self.lines.push(Line { product, quantity });
            self.lines.len() - 1
        };
        self.selected = Some(row);
        Ok(())
    }

    /// A digit key: with a pending quantity it picks the product, otherwise it
    /// is collected until `×` or [`Cart::flush_digits`].
    pub fn digit(&mut self, key: char) -> Result<(), NoPrice> {
        match (self.pending, key_index(key)) {
            (Some(quantity), Some(index)) => self.add(index, quantity),
            (None, Some(_)) => {
                self.digits.push(key);
                Ok(())
            }
            (_, None) => Ok(()),
        }
    }

    /// `×`: the digits typed so far become the quantity for the next product key.
    pub fn times(&mut self) {
        if let Ok(n) = self.digits.parse::<u32>() {
            self.pending = Some(n.clamp(1, MAX_QUANTITY));
        }
        self.digits.clear();
    }

    /// No `×` followed the digits: they were a product key after all.
    pub fn flush_digits(&mut self) -> Result<(), NoPrice> {
        let digits = std::mem::take(&mut self.digits);
        let mut chars = digits.chars();
        if let (Some(key), None) = (chars.next(), chars.next())
            && let Some(index) = key_index(key)
        {
            return self.add(index, 1);
        }
        Ok(())
    }

    /// Esc: clears a typed quantity first; returns whether there was one.
    pub fn clear_quantity(&mut self) -> bool {
        let had = self.pending.is_some() || !self.digits.is_empty();
        self.pending = None;
        self.digits.clear();
        had
    }

    pub fn move_selection(&mut self, down: bool) {
        let Some(last) = self.lines.len().checked_sub(1) else {
            return;
        };
        self.selected = Some(match (self.selected, down) {
            (None, _) => 0,
            (Some(row), true) => (row + 1).min(last),
            (Some(row), false) => row.saturating_sub(1),
        });
    }

    /// `+` / `−` on the selected line; a line taken down to zero is removed.
    pub fn change_quantity(&mut self, up: bool) {
        let Some(row) = self.selected else { return };
        let Some(line) = self.lines.get_mut(row) else { return };
        if up {
            line.quantity = (line.quantity + 1).min(MAX_QUANTITY);
        } else if line.quantity > 1 {
            line.quantity -= 1;
        } else {
            self.remove_selected();
        }
    }

    pub fn remove_selected(&mut self) {
        let Some(row) = self.selected else { return };
        if row < self.lines.len() {
            self.lines.remove(row);
        }
        self.selected = if self.lines.is_empty() {
            None
        } else {
            Some(row.min(self.lines.len() - 1))
        };
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.selected = None;
        self.clear_quantity();
        self.empties_back = 0;
    }

    pub fn line_total(&self, line: &Line) -> Kurus {
        self.products[line.product].price.unwrap_or(0) * Kurus::from(line.quantity)
    }

    pub fn goods(&self) -> Kurus {
        self.lines.iter().map(|l| self.line_total(l)).sum()
    }

    /// Per line, the containers handed over that have a deposit, and what it is.
    fn containers_out(&self) -> impl Iterator<Item = (u32, Kurus)> {
        self.lines.iter().filter_map(|line| {
            let container = self.products[line.product].container?;
            (container.deposit > 0).then_some((line.quantity * container.quantity, container.deposit))
        })
    }

    /// Deposit for containers handed over and not matched by an empty back.
    pub fn deposits(&self) -> Kurus {
        let out: u32 = self.containers_out().map(|(quantity, _)| quantity).sum();
        let mut unmatched = out.saturating_sub(self.empties_back);
        let mut sum = 0;
        for (quantity, deposit) in self.containers_out() {
            let charged = quantity.min(unmatched);
            unmatched -= charged;
            sum += deposit * Kurus::from(charged);
        }
        sum
    }

    pub fn total(&self) -> Kurus {
        self.goods() + self.deposits()
    }
}

pub struct Customer {
    pub name: &'static str,
    pub phone: &'static str,
    pub address: &'static str,
    pub directions: &'static str,
    pub notes: &'static str,
    pub debt: Kurus,
    pub bottles_held: u32,
    pub last_order: &'static str,
}

pub fn sample_customers() -> Vec<Customer> {
    vec![
        Customer {
            name: "Işıl Gündüz",
            phone: "0532 418 22 61",
            address: "Caferağa Mah. Moda Cad. No 14 D 6, Kadıköy",
            directions: "Apartman görevlisine bırakılabilir",
            notes: "Zil bozuk, telefonla arayın",
            debt: 36_000,
            bottles_held: 3,
            last_order: "2 × Erikli 19L · 3 gün önce",
        },
        Customer {
            name: "İlker Çelik",
            phone: "0216 345 90 12",
            address: "Osmanağa Mah. Söğütlüçeşme Cad. No 3, Kadıköy",
            directions: "",
            notes: "",
            debt: 0,
            bottles_held: 1,
            last_order: "1 × Hayat 19L · 9 gün önce",
        },
        Customer {
            name: "Şükrü Öztürk",
            phone: "0544 201 77 30",
            address: "Rasimpaşa Mah. Uzunhafız Sok. No 21, Kadıköy",
            directions: "Arka kapı",
            notes: "",
            debt: 0,
            bottles_held: 2,
            last_order: "2 × Pınar 19L · dün",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Container, tests::sample};

    fn cart() -> Cart {
        Cart::new(sample())
    }

    #[test]
    fn keys_one_to_nine_then_zero_map_to_the_first_ten_products() {
        assert_eq!(product_key(0), Some('1'));
        assert_eq!(product_key(9), Some('0'));
        assert_eq!(product_key(10), None);
        assert_eq!(key_index('1'), Some(0));
        assert_eq!(key_index('0'), Some(9));
    }

    #[test]
    fn quantity_then_times_then_product_key_adds_that_many() {
        let mut c = cart();
        c.digit('3').unwrap();
        c.times();
        assert_eq!(c.pending, Some(3));
        c.digit('1').unwrap();
        assert_eq!(
            c.lines,
            vec![Line {
                product: 0,
                quantity: 3
            }]
        );
        assert_eq!(c.pending, None);
    }

    #[test]
    fn a_lone_digit_adds_one_of_that_product() {
        let mut c = cart();
        c.digit('2').unwrap();
        c.flush_digits().unwrap();
        c.digit('2').unwrap();
        c.flush_digits().unwrap();
        assert_eq!(
            c.lines,
            vec![Line {
                product: 1,
                quantity: 2
            }]
        );
    }

    #[test]
    fn minus_on_a_single_item_removes_the_line() {
        let mut c = cart();
        c.add(0, 1).unwrap();
        c.add(2, 2).unwrap();
        c.move_selection(false);
        c.change_quantity(false);
        assert_eq!(
            c.lines,
            vec![Line {
                product: 2,
                quantity: 2
            }]
        );
        assert_eq!(c.selected, Some(0));
    }

    #[test]
    fn deposits_are_charged_only_for_containers_not_swapped() {
        let mut c = cart();
        c.add(0, 3).unwrap(); // 3 × Erikli 19L
        c.add(2, 1).unwrap(); // a pack, no deposit
        c.empties_back = 2;
        assert_eq!(c.goods(), 3 * 18_000 + 9_000);
        assert_eq!(c.deposits(), 25_000);
        assert_eq!(c.total(), 3 * 18_000 + 9_000 + 25_000);
    }

    #[test]
    fn escape_clears_a_typed_quantity_before_anything_else() {
        let mut c = cart();
        c.add(0, 1).unwrap();
        c.digit('4').unwrap();
        assert!(c.clear_quantity());
        assert!(!c.clear_quantity());
        assert_eq!(c.lines.len(), 1);
    }
    #[test]
    fn a_product_without_a_price_is_not_sold() {
        let mut c = cart();
        c.digit('2').unwrap();
        c.times();
        assert_eq!(c.digit('5'), Err(NoPrice("El pompası".into())));
        assert!(c.lines.is_empty());
        assert_eq!(c.pending, None);
    }

    #[test]
    fn a_key_without_a_product_does_nothing() {
        let mut c = cart();
        c.digit('9').unwrap();
        c.flush_digits().unwrap();
        assert!(c.lines.is_empty());
    }

    #[test]
    fn every_container_in_a_product_has_its_deposit() {
        let mut products = sample();
        products[0].container = Some(Container {
            quantity: 24,
            deposit: 500,
        });
        let mut c = Cart::new(products);
        c.add(0, 2).unwrap();
        assert_eq!(c.deposits(), 48 * 500);
    }

    #[test]
    fn quantities_stop_before_sums_overflow() {
        let mut products = sample();
        products[0].price = Some(99_999_999_999);
        products[0].container = Some(Container {
            quantity: 100,
            deposit: 99_999_999_999,
        });
        let mut c = Cart::new(products);
        for digit in "4000000000".chars() {
            c.digit(digit).unwrap();
        }
        c.times();
        c.digit('1').unwrap();
        c.add(0, u32::MAX).unwrap();
        c.change_quantity(true);
        assert_eq!(c.lines[0].quantity, MAX_QUANTITY);
        assert!(c.total() > 0);
    }
}
