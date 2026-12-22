//! What the counter sells, read from the server's answers. No GPUI here.

use serde_json::Value;

use crate::format::{Kurus, parse_amount, tr_contains, tr_lower};

/// Bounds the containers in one product, so sums cannot overflow.
const MAX_CONTAINERS: u64 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub barcode: Option<String>,
    /// Price of one, VAT included; `None` if it is not on sale yet.
    pub price: Option<Kurus>,
    /// Set for products in returnable containers.
    pub container: Option<Container>,
}

/// The returnable containers one unit of a product comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Container {
    /// How many: 1 for a carboy.
    pub quantity: u32,
    /// For each of them; 0 if no deposit is set.
    pub deposit: Kurus,
}

/// The server has no categories of its own; this is the split that matters at
/// the counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Carboy,
    Other,
}

impl Category {
    pub const ALL: [Self; 2] = [Self::Carboy, Self::Other];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Carboy => "Damacana",
            Self::Other => "Diğer",
        }
    }
}

impl Product {
    pub fn category(&self) -> Category {
        if self.container.is_some() {
            Category::Carboy
        } else {
            Category::Other
        }
    }

    /// Whether the search field's text leaves this product in view.
    pub fn matches(&self, text: &str) -> bool {
        tr_contains(&self.name, text) || tr_contains(&self.sku, text) || self.barcode.as_deref() == Some(text)
    }
}

/// What a scanned or typed text stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Nothing,
    /// The product at this index.
    One(usize),
    /// This many products; more has to be typed.
    Many(usize),
}

/// A whole barcode or SKU, or else a part of the name of only one product.
pub fn find(products: &[Product], text: &str) -> Found {
    let sku = tr_lower(text);
    if let Some(index) = products
        .iter()
        .position(|p| p.barcode.as_deref() == Some(text) || tr_lower(&p.sku) == sku)
    {
        return Found::One(index);
    }
    let mut matches = (0..products.len()).filter(|&i| tr_contains(&products[i].name, text));
    match (matches.next(), matches.count()) {
        (None, _) => Found::Nothing,
        (Some(index), 0) => Found::One(index),
        (Some(_), more) => Found::Many(more + 1),
    }
}

/// Reads the answers of `/catalog/container-types` and `/catalog/products`:
/// the products on offer, carboys first, as the shop sells them most. `None`
/// if either is not a list of things with an ID and, for products, a name.
pub fn parse_catalog(container_types: &[u8], products: &[u8]) -> Option<Vec<Product>> {
    let deposits = list(container_types)?
        .iter()
        .map(|container| Some((text(&container["id"])?, amount(&container["deposit"]))))
        .collect::<Option<Vec<_>>>()?;
    let mut products = list(products)?
        .iter()
        .filter(|product| product["active"] != false)
        .map(|product| {
            Some(Product {
                id: text(&product["id"])?,
                name: text(&product["name"])?,
                sku: text(&product["sku"]).unwrap_or_default(),
                barcode: text(&product["barcode"]),
                price: amount(&product["price"]),
                container: container(&product["container"], &deposits),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    // Stable, so each half stays in the server's order: by name.
    products.sort_by_key(|product| product.container.is_none());
    Some(products)
}

fn container(link: &Value, deposits: &[(String, Option<Kurus>)]) -> Option<Container> {
    let id = text(&link["container_type_id"])?;
    let quantity = link["quantity"].as_u64().unwrap_or(1).clamp(1, MAX_CONTAINERS);
    let deposit = deposits
        .iter()
        .find(|(of, _)| *of == id)
        .and_then(|(_, deposit)| *deposit);
    Some(Container {
        quantity: u32::try_from(quantity).ok()?,
        deposit: deposit.unwrap_or(0),
    })
}

fn list(body: &[u8]) -> Option<Vec<Value>> {
    match serde_json::from_slice(body).ok()? {
        Value::Array(items) => Some(items),
        _ => None,
    }
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
}

/// `{"amount": "12.50", "currency": "TRY"}`. A negative price is garbage too.
fn amount(money: &Value) -> Option<Kurus> {
    if money["currency"] != "TRY" {
        return None;
    }
    parse_amount(money["amount"].as_str()?).filter(|&kurus| kurus >= 0)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Two carboys with a deposit, two packs, and a pump without a price.
    pub fn sample() -> Vec<Product> {
        let product = |id: &str, name: &str, barcode: Option<&str>, price, deposit: Option<Kurus>| Product {
            id: id.into(),
            sku: id.to_uppercase(),
            name: name.into(),
            barcode: barcode.map(Into::into),
            price,
            container: deposit.map(|deposit| Container { quantity: 1, deposit }),
        };
        vec![
            product("e19", "Erikli 19L", None, Some(18_000), Some(25_000)),
            product("h19", "Hayat 19L", None, Some(15_000), Some(20_000)),
            product("e05", "Erikli 0,5L × 12", Some("8690000000012"), Some(9_000), None),
            product("p5", "Pınar 5L", Some("8690000000029"), Some(6_000), None),
            product("pump", "El pompası", None, None, None),
        ]
    }

    const TYPES: &str = r#"[
        {"id":"c1","brand_id":"b","name":"19 L","active":true,"deposit":{"amount":"250.00","currency":"TRY"}},
        {"id":"c2","brand_id":"b","name":"Kasa","active":true,"deposit":null}
    ]"#;

    #[test]
    fn products_get_their_deposit_and_carboys_come_first() {
        let products = r#"[
            {"id":"1","sku":"P","name":"Pompa","barcode":null,"container":null,"active":true,"price":null},
            {"id":"2","sku":"E","name":"Erikli 19L","barcode":"869","active":true,
             "container":{"container_type_id":"c1","quantity":1},"price":{"amount":"180.00","currency":"TRY"}},
            {"id":"3","sku":"X","name":"Eski","active":false,"price":null},
            {"id":"4","sku":"K","name":"Kasa soda","active":true,
             "container":{"container_type_id":"c2","quantity":24},"price":{"amount":"99.9","currency":"TRY"}}
        ]"#;
        let read = parse_catalog(TYPES.as_bytes(), products.as_bytes()).expect("a catalog");
        let names: Vec<_> = read.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Erikli 19L", "Kasa soda", "Pompa"]);
        assert_eq!(read[0].price, Some(18_000));
        assert_eq!(read[0].barcode.as_deref(), Some("869"));
        assert_eq!(
            read[0].container,
            Some(Container {
                quantity: 1,
                deposit: 25_000
            })
        );
        assert_eq!(
            read[1].container,
            Some(Container {
                quantity: 24,
                deposit: 0
            })
        );
        assert_eq!((read[2].price, read[2].container), (None, None));
    }

    #[test]
    fn answers_that_are_not_a_catalog_are_refused() {
        for bad in [
            "",
            "null",
            "{}",
            "7",
            "[7]",
            "[{}]",
            r#"[{"id":"1"}]"#,
            r#"[{"id":1,"name":"x"}]"#,
        ] {
            assert!(parse_catalog(b"[]", bad.as_bytes()).is_none(), "products: {bad}");
        }
        for bad in ["", "null", "{}", "[7]", r#"[{"name":"x"}]"#] {
            assert!(parse_catalog(bad.as_bytes(), b"[]").is_none(), "types: {bad}");
        }
    }

    #[test]
    fn a_price_that_cannot_be_read_is_no_price() {
        for price in [
            "7",
            r#"{"amount":7,"currency":"TRY"}"#,
            r#"{"amount":"-5","currency":"TRY"}"#,
            r#"{"amount":"5","currency":"USD"}"#,
        ] {
            let products = format!(r#"[{{"id":"1","name":"x","price":{price}}}]"#);
            let read = parse_catalog(b"[]", products.as_bytes()).expect("a catalog");
            assert_eq!(read[0].price, None, "{price}");
        }
    }

    #[test]
    fn a_barcode_or_sku_finds_its_product_before_names_do() {
        let products = sample();
        assert_eq!(find(&products, "8690000000029"), Found::One(3));
        assert_eq!(find(&products, "h19"), Found::One(1));
        assert_eq!(find(&products, "PINAR"), Found::One(3));
        assert_eq!(find(&products, "erikli"), Found::Many(2));
        assert_eq!(find(&products, "869"), Found::Nothing);
    }
}
