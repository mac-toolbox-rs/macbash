//! The date in a line of "ls -l"

use std::time::{SystemTime, UNIX_EPOCH};

/// "Dec 23 21:56", or with the year when that is not this half year.
pub fn date(time: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, seconds) = (time.div_euclid(86400), time.rem_euclid(86400));
    // The days since 1 March of the year 0, in years that begin in March.
    let z = days + 719_468;
    let (era, of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 2 } else { month - 10 };
    let year = year + era * 400 + i64::from(month < 2);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let name = MONTHS[month as usize];
    if (time - now).abs() < 182 * 86400 {
        format!("{name} {day:2} {:02}:{:02}", seconds / 3600, seconds / 60 % 60)
    } else {
        format!("{name} {day:2}  {year}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date(951_782_400), "Feb 29  2000");
        assert_eq!(super::date(-1), "Dec 31  1969");
        assert_eq!(super::date(946_684_800), "Jan  1  2000");
    }
}
