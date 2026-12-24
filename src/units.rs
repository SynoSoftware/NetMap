//! Byte rates use the same binary units everywhere on the map.

pub(crate) fn rate(mut value: f64) -> String {
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        if value < 1024.0 || unit == "PiB" {
            let number = if unit == "B" {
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
