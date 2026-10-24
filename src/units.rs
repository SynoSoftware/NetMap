//! Byte quantities use the same binary units in the map, table and status bar.

pub(crate) fn bytes(value: u64) -> String {
    amount(value as f64)
}

pub(crate) fn rate(value: f64) -> String {
    format!("{}/s", amount(value))
}

fn amount(mut value: f64) -> String {
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        if value < 1024.0 || unit == "PiB" {
            let number = if unit == "B" {
                format!("{value:.0}")
            } else {
                format!("{value:.1}").trim_end_matches(".0").to_owned()
            };
            return format!("{number} {unit}");
        }
        value /= 1024.0;
    }
    unreachable!()
}

pub(crate) fn exact(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3 + 2);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped.push_str(" B");
    grouped
}
