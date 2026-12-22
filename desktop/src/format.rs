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
