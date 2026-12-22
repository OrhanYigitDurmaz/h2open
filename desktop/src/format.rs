//! Turkish formatting: money, clock and day names, and Turkish-aware case folding.

/// Money is kept in kuruş so sums stay exact.
pub type Kurus = i64;

/// Formats kuruş the way `Intl.NumberFormat('tr-TR', {currency: 'TRY'})` does: `₺4.820,50`.
pub fn money(amount: Kurus) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let abs = amount.unsigned_abs();
    let lira = abs / 100;
    let kurus = abs % 100;
    let digits = lira.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    format!("{sign}₺{grouped},{kurus:02}")
}

/// Keeps sums far from overflowing; no price at a till has more digits.
const MAX_LIRA_DIGITS: usize = 9;

/// Reads an amount as the server writes it, "1250.5" or "-3.10", rounding half
/// up to kuruş.
pub fn parse_amount(text: &str) -> Option<Kurus> {
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (lira, fraction) = match text.split_once('.') {
        Some((_, "")) => return None,
        Some(parts) => parts,
        None => (text, ""),
    };
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if lira.is_empty() || lira.len() > MAX_LIRA_DIGITS || !digits(lira) || !digits(fraction) {
        return None;
    }
    let place = |i: usize| fraction.as_bytes().get(i).map_or(0, |b| Kurus::from(b - b'0'));
    let kurus = lira.parse::<Kurus>().ok()? * 100 + place(0) * 10 + place(1) + Kurus::from(place(2) >= 5);
    Some(if negative { -kurus } else { kurus })
}

const DAYS: [&str; 7] = [
    "Pazartesi",
    "Salı",
    "Çarşamba",
    "Perşembe",
    "Cuma",
    "Cumartesi",
    "Pazar",
];

/// Turkish day name for a weekday counted from Monday (0) to Sunday (6).
pub fn day_name(monday_offset: i8) -> &'static str {
    DAYS[usize::try_from(monday_offset.rem_euclid(7)).unwrap_or(0)]
}

/// Lower-cases with Turkish rules: `I` → `ı`, `İ` → `i`.
///
/// Rust's `to_lowercase` follows the default Unicode mapping, so `"IŞIK"` would
/// become `"işik"` and a search for `ışık` would miss it.
pub fn tr_lower(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'I' => out.push('ı'),
            'İ' => out.push('i'),
            _ => out.extend(ch.to_lowercase()),
        }
    }
    out
}

/// Whether `haystack` contains `needle`, ignoring case the Turkish way.
pub fn tr_contains(haystack: &str, needle: &str) -> bool {
    tr_lower(haystack).contains(&tr_lower(needle))
}

/// The first letters of the first and last name, e.g. "Işıl Naz Gündüz" → "IG".
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next();
    [first, words.next_back()]
        .into_iter()
        .flatten()
        .filter_map(|word| word.chars().next())
        .flat_map(|letter| {
            if letter == 'i' {
                'İ'.to_uppercase()
            } else {
                letter.to_uppercase()
            }
        })
        .collect()
}

/// What a user is, from the server's roles; the one with the most say wins.
pub fn role_text(roles: &[String]) -> &'static str {
    let has = |role: &str| roles.iter().any(|r| r == role);
    if has("admin") {
        "Yönetici"
    } else if has("staff") {
        "Kasiyer"
    } else if has("driver") {
        "Sürücü"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_thousands_with_dots_and_uses_a_comma() {
        assert_eq!(money(482_050), "₺4.820,50");
        assert_eq!(money(5), "₺0,05");
        assert_eq!(money(123_456_789), "₺1.234.567,89");
        assert_eq!(money(-12_000), "-₺120,00");
    }

    #[test]
    fn amounts_are_read_as_the_server_writes_them() {
        assert_eq!(parse_amount("1250.5"), Some(125_050));
        assert_eq!(parse_amount("-3.10"), Some(-310));
        assert_eq!(parse_amount("7"), Some(700));
        assert_eq!(parse_amount("0.995"), Some(100));
        assert_eq!(parse_amount("0.9949"), Some(99));
        for bad in [
            "",
            "-",
            ".",
            "5.",
            ".5",
            "1,5",
            "1e3",
            "+1",
            "--1",
            " 1",
            "1.2.3",
            "1234567890",
            "٣",
        ] {
            assert_eq!(parse_amount(bad), None, "{bad}");
        }
    }

    #[test]
    fn day_names_start_on_monday() {
        assert_eq!(day_name(0), "Pazartesi");
        assert_eq!(day_name(2), "Çarşamba");
        assert_eq!(day_name(6), "Pazar");
    }

    #[test]
    fn turkish_case_folding_keeps_dotted_and_dotless_i_apart() {
        assert_eq!(tr_lower("IŞIK İSTANBUL"), "ışık istanbul");
        assert!(tr_contains("Işıl Gündüz", "ışıl"));
        assert!(tr_contains("İlker Çelik", "ilker"));
        assert!(!tr_contains("Işıl Gündüz", "isil"));
    }
    #[test]
    fn initials_are_the_first_and_last_names_in_turkish_capitals() {
        assert_eq!(initials("Işıl Naz Gündüz"), "IG");
        assert_eq!(initials("ilker çelik"), "İÇ");
        assert_eq!(initials(" ayse "), "A");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn the_role_with_the_most_say_is_shown() {
        let text = |roles: &[&str]| role_text(&roles.iter().map(|&r| r.to_owned()).collect::<Vec<_>>());
        assert_eq!(text(&["driver", "admin"]), "Yönetici");
        assert_eq!(text(&["staff"]), "Kasiyer");
        assert_eq!(text(&["unknown"]), "");
    }
}
