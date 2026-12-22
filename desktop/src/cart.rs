//! The receipt being put together at the counter, apart from the UI, and the
//! sample data the prototype shows instead of calling the server.

use crate::format::Kurus;

#[derive(Clone, Debug)]
pub struct Product {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    /// Price of one, VAT included.
    pub price: Kurus,
    /// Deposit for each returnable container it hands over (0 if none).
    pub deposit: Kurus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Carboy,
    Pack,
    Pump,
    Mineral,
}

impl Category {
    pub const ALL: [Self; 4] = [Self::Carboy, Self::Pack, Self::Pump, Self::Mineral];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Carboy => "19L damacana",
            Self::Pack => "Paket / pet",
            Self::Pump => "Pompalar",
            Self::Mineral => "Maden suyu",
        }
    }
}

/// The catalog the counter keys map onto: key `1` is the first product, `0` the tenth.
pub fn sample_catalog() -> Vec<Product> {
    use Category::{Carboy, Mineral, Pack, Pump};
    vec![
        Product {
            id: "erikli19",
            name: "Erikli 19L",
            category: Carboy,
            price: 18_000,
            deposit: 25_000,
        },
        Product {
            id: "hayat19",
            name: "Hayat 19L",
            category: Carboy,
            price: 15_000,
            deposit: 25_000,
        },
        Product {
            id: "pinar19",
            name: "Pınar 19L",
            category: Carboy,
            price: 16_500,
            deposit: 25_000,
        },
        Product {
            id: "saka19",
            name: "Saka 19L",
            category: Carboy,
            price: 17_000,
            deposit: 25_000,
        },
        Product {
            id: "erikli05x12",
            name: "Erikli 0,5L × 12",
            category: Pack,
            price: 9_000,
            deposit: 0,
        },
        Product {
            id: "hayat15x6",
            name: "Hayat 1,5L × 6",
            category: Pack,
            price: 8_500,
            deposit: 0,
        },
        Product {
            id: "pinar5",
            name: "Pınar 5L",
            category: Pack,
            price: 6_000,
            deposit: 0,
        },
        Product {
            id: "pompa-el",
            name: "El pompası",
            category: Pump,
            price: 12_000,
            deposit: 0,
        },
        Product {
            id: "pompa-sarj",
            name: "Şarjlı pompa",
            category: Pump,
            price: 45_000,
            deposit: 0,
        },
        Product {
            id: "beypazari6",
            name: "Beypazarı maden suyu × 6",
            category: Mineral,
            price: 7_500,
            deposit: 0,
        },
    ]
}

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
    pub fn add(&mut self, product: usize, quantity: u32) {
        if product >= self.products.len() || quantity == 0 {
            return;
        }
        let row = if let Some(row) = self.lines.iter().position(|l| l.product == product) {
            self.lines[row].quantity += quantity;
            row
        } else {
            self.lines.push(Line { product, quantity });
            self.lines.len() - 1
        };
        self.selected = Some(row);
        self.pending = None;
        self.digits.clear();
    }

    /// A digit key: with a pending quantity it picks the product, otherwise it
    /// is collected until `×` or [`Cart::flush_digits`].
    pub fn digit(&mut self, key: char) {
        if let Some(quantity) = self.pending {
            if let Some(index) = key_index(key) {
                self.add(index, quantity);
            }
            return;
        }
        if key.is_ascii_digit() {
            self.digits.push(key);
        }
    }

    /// `×`: the digits typed so far become the quantity for the next product key.
    pub fn times(&mut self) {
        if let Ok(n) = self.digits.parse::<u32>() {
            self.pending = Some(n.max(1));
        }
        self.digits.clear();
    }

    /// No `×` followed the digits: they were a product key after all.
    pub fn flush_digits(&mut self) {
        let digits = std::mem::take(&mut self.digits);
        let mut chars = digits.chars();
        if let (Some(key), None) = (chars.next(), chars.next())
            && let Some(index) = key_index(key)
        {
            self.add(index, 1);
        }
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
            line.quantity += 1;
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
        self.products[line.product].price * Kurus::from(line.quantity)
    }

    pub fn goods(&self) -> Kurus {
        self.lines.iter().map(|l| self.line_total(l)).sum()
    }

    /// Returnable containers handed over.
    pub fn containers_out(&self) -> u32 {
        self.lines
            .iter()
            .filter(|l| self.products[l.product].deposit > 0)
            .map(|l| l.quantity)
            .sum()
    }

    /// Deposit for containers handed over and not matched by an empty back.
    pub fn deposits(&self) -> Kurus {
        let mut unmatched = self.containers_out().saturating_sub(self.empties_back);
        let mut sum = 0;
        for line in &self.lines {
            let deposit = self.products[line.product].deposit;
            if deposit == 0 || unmatched == 0 {
                continue;
            }
            let charged = line.quantity.min(unmatched);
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

    fn cart() -> Cart {
        Cart::new(sample_catalog())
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
        c.digit('3');
        c.times();
        assert_eq!(c.pending, Some(3));
        c.digit('1');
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
        c.digit('2');
        c.flush_digits();
        c.digit('2');
        c.flush_digits();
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
        c.add(0, 1);
        c.add(4, 2);
        c.move_selection(false);
        c.change_quantity(false);
        assert_eq!(
            c.lines,
            vec![Line {
                product: 4,
                quantity: 2
            }]
        );
        assert_eq!(c.selected, Some(0));
    }

    #[test]
    fn deposits_are_charged_only_for_containers_not_swapped() {
        let mut c = cart();
        c.add(0, 3); // 3 × Erikli 19L
        c.add(4, 1); // a pack, no deposit
        c.empties_back = 2;
        assert_eq!(c.goods(), 3 * 18_000 + 9_000);
        assert_eq!(c.deposits(), 25_000);
        assert_eq!(c.total(), 3 * 18_000 + 9_000 + 25_000);
    }

    #[test]
    fn escape_clears_a_typed_quantity_before_anything_else() {
        let mut c = cart();
        c.add(0, 1);
        c.digit('4');
        assert!(c.clear_quantity());
        assert!(!c.clear_quantity());
        assert_eq!(c.lines.len(), 1);
    }
}
