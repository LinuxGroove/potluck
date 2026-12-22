//! When holidays are. Their usual days come from here, so a game knows them
//! with no internet; the market can move one for a year.

use crate::{Sort, THEMES};

const DAY: i64 = 86_400;

/// Days since 1970 of a date, and the date of such a day (Howard Hinnant's).
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn year_of(t: i64) -> i64 {
    let mut y = 1970 + t.div_euclid(DAY) * 400 / 146_097;
    while days(y + 1, 1, 1) * DAY <= t {
        y += 1;
    }
    while days(y, 1, 1) * DAY > t {
        y -= 1;
    }
    y
}

/// A holiday itself in a year, as a day since 1970: from the calendar or,
/// for those that follow the moon, a short table.
pub fn day_of(theme: &str, y: i64) -> Option<i64> {
    let moon = |t: &[(i64, i64, i64)]| t.iter().find(|x| x.0 == y).map(|x| days(y, x.1, x.2));
    Some(match theme {
        "new-year" => days(y, 1, 1),
        "valentines" => days(y, 2, 14),
        "independence-day" => days(y, 7, 4),
        "halloween" => days(y, 10, 31),
        "christmas" => days(y, 12, 25),
        // the fourth Thursday of November (1970 began on a Thursday)
        "thanksgiving" => {
            let first = days(y, 11, 1);
            first + (-first).rem_euclid(7) + 21
        }
        // the anonymous Gregorian way of finding Easter
        "easter" => {
            let (a, b, c) = (y % 19, y / 100, y % 100);
            let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
            let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
            let m = (a + 11 * h + 22 * l) / 451;
            let n = h + l - 7 * m + 114;
            days(y, n / 31, n % 31 + 1)
        }
        "lunar-new-year" => moon(&[(2027, 2, 6), (2028, 1, 26), (2029, 2, 13), (2030, 2, 3)])?,
        "diwali" => moon(&[(2026, 11, 8), (2027, 10, 29), (2028, 10, 17), (2029, 11, 5), (2030, 10, 26)])?,
        "hanukkah" => moon(&[(2026, 12, 4), (2027, 12, 24), (2028, 12, 12), (2029, 12, 1), (2030, 12, 20)])?,
        _ => return None,
    })
}

/// How many days before and after its day a holiday's games are promoted.
fn span(theme: &str) -> (i64, i64) {
    match theme {
        "christmas" => (40, 11),
        "halloween" => (30, 2),
        "hanukkah" => (7, 9),
        "new-year" => (4, 4),
        "lunar-new-year" => (10, 15),
        "easter" => (21, 2),
        _ => (12, 2),
    }
}

/// The days a holiday's games are promoted in a year, as seconds: (from, to).
pub fn usual(theme: &str, year: i64) -> Option<(i64, i64)> {
    let (before, after) = span(theme);
    day_of(theme, year).map(|d| ((d - before) * DAY, (d + after + 1) * DAY))
}

/// Whether it's a holiday's time of year. A window can run past the end of
/// its year.
pub fn is_on(theme: &str, t: i64) -> bool {
    let y = year_of(t);
    (y - 1..=y + 1).filter_map(|y| usual(theme, y)).any(|(a, b)| a <= t && t < b)
}

/// The holidays on at a time, by their keys.
pub fn on(t: i64) -> Vec<&'static str> {
    THEMES.iter().filter(|x| x.2 == Sort::Holiday && is_on(x.0, t)).map(|x| x.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holidays_come_when_they_should() {
        let at = |y, m, d| days(y, m, d) * DAY;
        assert_eq!(on(at(2026, 12, 22)), vec!["christmas"]);
        assert_eq!(on(at(2027, 1, 2)), vec!["new-year", "christmas"], "one runs into the next");
        assert_eq!(on(at(2026, 10, 20)), vec!["halloween"]);
        assert!(on(at(2026, 8, 20)).is_empty());
    }
}
