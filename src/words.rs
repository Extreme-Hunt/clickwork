//! Numbers as people type and read them.

/// A number typed by hand. An empty field and anything that isn't a whole number from 1 up is `None`.
pub fn parse_number(text: &str) -> Option<u32> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    // Commas only between thousands: "2,5" is not 25.
    if digits.split(',').skip(1).any(|group| group.len() != 3) || digits.starts_with(',') {
        return None;
    }
    let digits = digits.replace(',', "");
    digits.parse().ok().filter(|number| *number > 0)
}

/// A place on the screens. Left of the main screen and above it are below 0.
pub fn parse_position(text: &str) -> Option<i32> {
    text.trim().replace('−', "-").parse().ok()
}

/// "300,000" for 300000.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// What comes after a number of times.
pub fn times(number: u64) -> &'static str {
    if number == 1 { "time" } else { "times" }
}

/// "10 per second", "every 2.5 s" or "every 5 min": the interval in words.
pub fn rate(interval_ms: u32) -> String {
    match interval_ms {
        0..=1000 => format!("{} per second", one_decimal(1000.0 / f64::from(interval_ms.max(1)))),
        _ => format!("every {}", time(interval_ms.into())),
    }
}

/// "500 ms", "2.5 s", "5 min" or "1.5 h".
pub fn time(ms: u64) -> String {
    let long = ms as f64;
    match ms {
        0..1000 => format!("{ms} ms"),
        1000..60_000 => format!("{} s", one_decimal(long / 1000.0)),
        60_000..3_600_000 => format!("{} min", one_decimal(long / 60_000.0)),
        _ => format!("{} h", one_decimal(long / 3_600_000.0)),
    }
}

fn one_decimal(number: f64) -> String {
    let tenths = (number * 10.0).round() as u64;
    let whole = grouped(tenths / 10);
    if tenths.is_multiple_of(10) { whole } else { format!("{whole}.{}", tenths % 10) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_numbers() {
        assert_eq!(parse_number(" 300,000 "), Some(300_000));
        assert_eq!(parse_number("300 000"), Some(300_000));
        for bad in
            ["", " ", "0", "-5", "1.5", "2,5", "1,00", ",5", "1,0000", "abc", "99999999999", ","]
        {
            assert_eq!(parse_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn typed_positions() {
        for (text, position) in [("0", Some(0)), (" 1920 ", Some(1920)), ("−40", Some(-40))] {
            assert_eq!(parse_position(text), position);
        }
        for bad in ["", "-", "1.5", "x", "99999999999"] {
            assert_eq!(parse_position(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn numbers_in_words() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(1284), "1,284");
        assert_eq!(grouped(300_000), "300,000");
        assert_eq!(rate(100), "10 per second");
        assert_eq!(rate(1), "1,000 per second");
        assert_eq!(rate(300), "3.3 per second");
        assert_eq!(rate(1000), "1 per second");
        assert_eq!(rate(2500), "every 2.5 s");
        assert_eq!(rate(300_000), "every 5 min");
        assert_eq!(rate(5_400_000), "every 1.5 h");
    }
}
