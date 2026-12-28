//! Days and the time of the clock, for calendars, habits, diaries and lists
//! with "Today" and "Yesterday".
//!
//! `std::time` only knows UTC, where "today" changes at the wrong hour for
//! most people. Everything in here is the local time of the user.

use std::ops::{Add, Sub};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

pub const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
pub const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

/// One day, as a number that counts up by one each day. `day + 1` is the day
/// after, `a - b` the days between two. It is saved as a plain number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Day(pub i32);

impl Add<i32> for Day {
    type Output = Day;
    fn add(self, days: i32) -> Day {
        Day(self.0 + days)
    }
}
impl Sub<i32> for Day {
    type Output = Day;
    fn sub(self, days: i32) -> Day {
        Day(self.0 - days)
    }
}
impl Sub for Day {
    type Output = i32;
    fn sub(self, other: Day) -> i32 {
        self.0 - other.0
    }
}

impl Day {
    /// Today, where the user is. Fast enough to ask in every frame.
    pub fn today() -> Day {
        Day::of_time(SystemTime::now())
    }

    /// The day of a moment, such as when a file was changed.
    pub fn of_time(time: SystemTime) -> Day {
        let (y, m, d, ..) = local(time);
        Day::new(y, m, d)
    }

    /// Month 1 to 12, day 1 to 31. A day that is too large runs into the next
    /// month.
    pub fn new(year: i32, month: u32, day: u32) -> Day {
        // Years begin in March here, so the leap day is the last one.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let of_era = y.rem_euclid(400);
        let of_year = (153 * ((month as i32 + 9) % 12) + 2) / 5 + day as i32 - 1;
        Day(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468)
    }

    /// Year, month 1 to 12, day 1 to 31.
    pub fn date(self) -> (i32, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let of_era = z.rem_euclid(146_097);
        let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let m = (5 * of_year + 2) / 153;
        let month = if m < 10 { m + 3 } else { m - 9 };
        let y = year + era * 400 + i32::from(month <= 2);
        (y, month as u32, (of_year - (153 * m + 2) / 5 + 1) as u32)
    }

    /// 0 is Monday, 6 is Sunday. For [`WEEKDAYS`].
    pub fn weekday(self) -> usize {
        (self.0 + 3).rem_euclid(7) as usize
    }

    /// The first day of its month.
    pub fn month_start(self) -> Day {
        self - (self.date().2 as i32 - 1)
    }

    /// The first day of the month that comes `count` later, or before if it is
    /// below 0. For the arrows of a calendar.
    pub fn month_later(self, count: i32) -> Day {
        let (y, m, _) = self.date();
        let all = y * 12 + m as i32 - 1 + count;
        Day::new(all.div_euclid(12), all.rem_euclid(12) as u32 + 1, 1)
    }

    pub fn days_in_month(self) -> u32 {
        (self.month_later(1) - self.month_start()) as u32
    }

    /// Six weeks with the whole month in them, for a calendar with 7 columns.
    /// `first` is the weekday on the left: 0 for Monday, 6 for Sunday. Days
    /// of the months beside it have another `date().1`.
    pub fn month_grid(self, first: usize) -> [Day; 42] {
        let start = self.month_start();
        let start = start - (start.weekday() + 7 - first % 7) as i32 % 7;
        std::array::from_fn(|n| start + n as i32)
    }

    /// "Today", "Yesterday", "Tomorrow", "Tuesday" for the last six days,
    /// "3 March", or "3 March 2024" in another year.
    pub fn words(self) -> String {
        self.words_from(Day::today())
    }
    fn words_from(self, today: Day) -> String {
        let (y, m, d) = self.date();
        match self - today {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            -1 => "Yesterday".into(),
            -6..=-2 => WEEKDAYS[self.weekday()].into(),
            _ if y == today.date().0 => format!("{d} {}", MONTHS[m as usize - 1]),
            _ => format!("{d} {} {y}", MONTHS[m as usize - 1]),
        }
    }

    /// "March 2026"
    pub fn month_words(self) -> String {
        let (y, m, _) = self.date();
        format!("{} {y}", MONTHS[m as usize - 1])
    }
}

/// Hours, minutes and seconds of the clock now.
pub fn clock() -> (u32, u32, u32) {
    clock_of(SystemTime::now())
}

/// Hours, minutes and seconds of a moment.
pub fn clock_of(time: SystemTime) -> (u32, u32, u32) {
    let (_, _, _, h, m, s) = local(time);
    (h, m, s)
}

/// How long until the next day begins. An app that shows "today" and sleeps
/// has to wake up then: `ctx.request_repaint_after(until_tomorrow())`.
pub fn until_tomorrow() -> Duration {
    let (h, m, s) = clock();
    Duration::from_secs(u64::from(86_401 - (h * 3600 + m * 60 + s).min(86_400)))
}

/// Windows sometimes needs a tenth of a second for its time zone, and pages ask
/// for dates in every frame. So the difference is kept: it only changes at
/// quarters of an hour, and is asked for again after an hour.
fn local(time: SystemTime) -> (i32, u32, u32, u32, u32, u32) {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::time::Instant;
    thread_local!(static KEPT: RefCell<(Option<Instant>, HashMap<i64, i64>)> = RefCell::default());
    let utc = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let quarter = utc.div_euclid(900);
    let off = KEPT.with_borrow_mut(|(since, kept)| {
        if since.is_none_or(|s| s.elapsed().as_secs() > 3600) || kept.len() > 20_000 {
            // The newest one is needed first, the others when they are seen.
            kept.clear();
            *since = Some(Instant::now());
        }
        *kept.entry(quarter).or_insert_with(|| {
            let (y, m, d, h, min, s) = ask_windows(time);
            Day::new(y, m, d).0 as i64 * 86_400 + (h * 3600 + min * 60 + s) as i64 - utc
        })
    });
    let here = utc + off;
    let (y, m, d) = Day(here.div_euclid(86_400) as i32).date();
    let s = here.rem_euclid(86_400) as u32;
    (y, m, d, s / 3600, s / 60 % 60, s % 60)
}

fn ask_windows(time: SystemTime) -> (i32, u32, u32, u32, u32, u32) {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // Windows counts from 1601, in steps of 100 nanoseconds.
    let since = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let ticks = since.as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: both only read and write the values given here.
    let fine = unsafe { FileTimeToSystemTime(&file, &mut utc).is_ok() && SystemTimeToTzSpecificLocalTime(None, &utc, &mut here).is_ok() };
    let t = if fine { here } else { utc };
    (t.wYear.into(), t.wMonth.into(), t.wDay.into(), t.wHour.into(), t.wMinute.into(), t.wSecond.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kept difference gives the same as asking, over two years.
    #[test]
    fn kept_time_zone_is_right() {
        for n in 0..4000u64 {
            let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_760_000_000 + n * 16_001);
            assert_eq!(local(t), ask_windows(t));
            assert_eq!(local(t + Duration::from_secs(7)), ask_windows(t + Duration::from_secs(7)));
        }
    }

    #[test]
    fn days_and_dates_fit_together() {
        assert_eq!(Day::new(1970, 1, 1), Day(0));
        assert_eq!(Day::new(2000, 3, 1), Day(11_017));
        let mut day = Day::new(1899, 12, 31);
        let mut last = day.date();
        while day < Day::new(2101, 1, 2) {
            day = day + 1;
            let (y, m, d) = day.date();
            assert_eq!(Day::new(y, m, d), day);
            assert!((y, m, d) > last && (d == last.2 + 1 || d == 1));
            last = (y, m, d);
        }
        let months = |y| (1..=12).map(|m| Day::new(y, m, 9).days_in_month()).collect::<Vec<_>>();
        assert_eq!(months(2024), [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]);
        assert_eq!((months(2026)[1], months(1900)[1], months(2000)[1]), (28, 28, 29));
    }

    #[test]
    fn weekdays_and_months() {
        // 25 December 2026 is a Friday.
        let day = Day::new(2026, 12, 25);
        assert_eq!(WEEKDAYS[day.weekday()], "Friday");
        assert_eq!(day.month_later(1).date(), (2027, 1, 1));
        assert_eq!(day.month_later(-12).date(), (2025, 12, 1));
        for first in 0..7 {
            for m in 1..=12 {
                let month = Day::new(2026, m, 15);
                let grid = month.month_grid(first);
                assert_eq!(grid[0].weekday(), first);
                assert!(grid[..7].contains(&month.month_start()));
                assert!(grid.contains(&(month.month_later(1) - 1)));
            }
        }
    }

    #[test]
    fn words_for_days() {
        let today = Day::new(2026, 3, 4);
        let words = |d: i32| (today + d).words_from(today);
        assert_eq!([0, -1, 1, -2, -6].map(words), ["Today", "Yesterday", "Tomorrow", "Monday", "Thursday"]);
        assert_eq!([-7, 2, -100].map(words), ["25 February", "6 March", "24 November 2025"]);
        assert_eq!(today.month_words(), "March 2026");
    }

    #[test]
    fn now_is_near_utc() {
        let utc = (SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() / 86_400) as i32;
        assert!((Day::today().0 - utc).abs() <= 1);
        assert!(until_tomorrow() <= Duration::from_secs(86_401) && until_tomorrow() > Duration::ZERO);
    }
}
