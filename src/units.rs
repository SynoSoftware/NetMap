//! Numbers look the same everywhere on the map.

/// A whole number with commas between its thousands.
pub(crate) fn count(value: usize) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The word for a number of things.
pub(crate) fn noun(value: usize, one: &'static str, more: &'static str) -> &'static str {
    if value == 1 { one } else { more }
}

/// Bytes per second in binary units, with at most four digits.
pub(crate) fn rate(mut value: f64) -> String {
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        // From here on, the number would round to the next unit.
        if value < 1023.5 || unit == "PiB" {
            let number = if unit == "B" || value >= 99.95 {
                format!("{value:.0}")
            } else {
                format!("{value:.1}").trim_end_matches(".0").to_owned()
            };
            return format!("{number} {unit}/s");
        }
        value /= 1024.0;
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stay_short_where_they_round_up() {
        const KIB: f64 = 1024.0;
        assert_eq!(rate(1.3 * KIB * KIB), "1.3 MiB/s");
        assert_eq!(rate(99.96 * KIB), "100 KiB/s");
        assert_eq!(rate(1023.4 * KIB), "1023 KiB/s");
        assert_eq!(rate(1023.9 * KIB), "1 MiB/s");
        assert_eq!(count(813), "813");
        assert_eq!(count(1_002_813), "1,002,813");
    }
}
