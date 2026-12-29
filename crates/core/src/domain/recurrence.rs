// SPDX-License-Identifier: GPL-3.0-or-later

//! When something repeats. It knows nothing of tasks: it takes dates and gives dates, and
//! converts to and from the text kept in the database, a subset of iCalendar's RRULE.
//!
//! Weeks are counted from Monday, whatever day the person chose as the first of the week, so
//! that changing that setting never moves a date.

use std::convert::From as _;

use jiff::Unit;

use crate::domain::dates::Date;
use crate::domain::week::Weekday;

/// The largest `interval`.
pub const MAX_INTERVAL: u16 = 999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Every {
    Days,
    /// The days it falls on, which have to be at least one when counting from the due date
    /// and none when counting from the day it is completed.
    Weeks(Vec<Weekday>),
    /// `day` is kept (1 to 31) so that a short month gives its last day and a long one gives
    /// the chosen day back.
    Months {
        day: u8,
    },
    Years {
        month: u8,
        day: u8,
    },
}

/// Where the count starts: the date it was due, or the day it was completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Due,
    Done,
}

impl From {
    pub fn as_str(self) -> &'static str {
        match self {
            From::Due => "due",
            From::Done => "done",
        }
    }

    pub fn parse(text: &str) -> Option<From> {
        match text {
            "due" => Some(From::Due),
            "done" => Some(From::Done),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recurrence {
    /// 1 to [`MAX_INTERVAL`].
    pub interval: u16,
    pub every: Every,
    pub from: From,
}

const CODES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn offset(day: Weekday) -> usize {
    Weekday::ALL.iter().position(|d| *d == day).unwrap_or(0)
}

/// The days sorted from Monday and without repeats.
fn sorted(days: &[Weekday]) -> Vec<usize> {
    let mut offsets: Vec<usize> = days.iter().map(|d| offset(*d)).collect();
    offsets.sort_unstable();
    offsets.dedup();
    offsets
}

impl Recurrence {
    /// Whether the rule can be kept and read back: what [`Recurrence::from_text`] accepts.
    pub fn is_valid(&self) -> bool {
        if !(1..=MAX_INTERVAL).contains(&self.interval) {
            return false;
        }
        match (&self.every, self.from) {
            (Every::Days, _) => true,
            (Every::Weeks(days), From::Due) => !days.is_empty() && sorted(days).len() == days.len(),
            (Every::Weeks(days), From::Done) => days.is_empty(),
            (Every::Months { day }, _) => (1..=31).contains(day),
            (Every::Years { month, day }, _) => {
                (1..=12).contains(month) && (1..=days_in_month_of_leap_year(*month)).contains(day)
            }
        }
    }

    /// The text for `repeat_rule`. The days of a week go from Monday to Sunday.
    pub fn rule_text(&self) -> String {
        let n = self.interval;
        match &self.every {
            Every::Days => format!("FREQ=DAILY;INTERVAL={n}"),
            Every::Weeks(days) if days.is_empty() => format!("FREQ=WEEKLY;INTERVAL={n}"),
            Every::Weeks(days) => {
                let days: Vec<&str> = sorted(days).into_iter().map(|i| CODES[i]).collect();
                format!("FREQ=WEEKLY;INTERVAL={n};BYDAY={}", days.join(","))
            }
            Every::Months { day } => format!("FREQ=MONTHLY;INTERVAL={n};BYMONTHDAY={day}"),
            Every::Years { month, day } => {
                format!("FREQ=YEARLY;INTERVAL={n};BYMONTH={month};BYMONTHDAY={day}")
            }
        }
    }

    /// Reads what `rule_text` and `from.as_str()` wrote. Anything that is not exactly that
    /// (a part that is unknown, repeated, missing, out of range or does not belong to the
    /// frequency) is `None`: a rule is never half understood.
    pub fn from_text(rule: &str, from: &str) -> Option<Recurrence> {
        let from = From::parse(from)?;
        let (mut freq, mut interval, mut by_day, mut by_month_day, mut by_month) =
            (None, None, None, None, None);
        for part in rule.split(';') {
            let (key, value) = part.split_once('=')?;
            let slot = match key {
                "FREQ" => &mut freq,
                "INTERVAL" => &mut interval,
                "BYDAY" => &mut by_day,
                "BYMONTHDAY" => &mut by_month_day,
                "BYMONTH" => &mut by_month,
                _ => return None,
            };
            if slot.replace(value).is_some() {
                return None;
            }
        }
        let interval = number(interval?)?;
        let every = match freq? {
            "DAILY" if (by_day, by_month_day, by_month) == (None, None, None) => Every::Days,
            "WEEKLY" if (by_month_day, by_month) == (None, None) => {
                let mut days = Vec::new();
                for code in by_day.into_iter().flat_map(|text| text.split(',')) {
                    days.push(Weekday::ALL[CODES.iter().position(|c| *c == code)?]);
                }
                // In the order they are kept in, not just any order.
                if sorted(&days).len() != days.len() {
                    return None;
                }
                days.sort_by_key(|d| offset(*d));
                Every::Weeks(days)
            }
            "MONTHLY" if (by_day, by_month) == (None, None) => Every::Months {
                day: u8::try_from(number(by_month_day?)?).ok()?,
            },
            "YEARLY" if by_day.is_none() => Every::Years {
                month: u8::try_from(number(by_month?)?).ok()?,
                day: u8::try_from(number(by_month_day?)?).ok()?,
            },
            _ => return None,
        };
        let rule = Recurrence {
            interval,
            every,
            from,
        };
        rule.is_valid().then_some(rule)
    }

    /// The first date of the series on `today` or after. A series counted from the day it is
    /// completed, or every N days, has no days of its own: it starts today.
    pub fn first(&self, today: Date) -> Date {
        if self.from == From::Done {
            return today;
        }
        match &self.every {
            Every::Days => today,
            Every::Weeks(days) => {
                let days = sorted(days);
                let from = today.weekday().to_monday_zero_offset() as usize;
                (0..7)
                    .find(|ahead| days.contains(&((from + ahead) % 7)))
                    .map_or(today, |ahead| add_days(today, ahead as i64))
            }
            Every::Months { day } => {
                let month = month_index(today);
                let this = month_date(month, *day);
                if this >= today {
                    this
                } else {
                    month_date(month + 1, *day)
                }
            }
            Every::Years { month, day } => {
                let this = year_date(i64::from(today.year()), *month, *day);
                if this >= today {
                    this
                } else {
                    year_date(i64::from(today.year()) + 1, *month, *day)
                }
            }
        }
    }

    /// The date after finishing the one due on `due` on the day `done`: the first of the
    /// series after both. Counting from the due date the series is anchored on `due`'s week
    /// (from Monday), month or year, so what is left of that one still counts when `due` was
    /// set by hand to a date that is not in the rule. Counting from the completion it is
    /// `done` plus the interval, at the end of the month if it has no such day.
    ///
    /// Near the end of the calendar it stops at the last date instead of failing.
    pub fn next(&self, due: Date, done: Date) -> Date {
        let n = i64::from(self.interval);
        if self.from == From::Done {
            return match &self.every {
                Every::Days => add_days(done, n),
                Every::Weeks(_) => add_days(done, n * 7),
                Every::Months { .. } => add_months(done, n),
                Every::Years { .. } => add_months(done, n * 12),
            };
        }
        let after = due.max(done);
        match &self.every {
            Every::Days => {
                let passed = days_between(due, after);
                add_days(due, (passed / n + 1) * n)
            }
            Every::Weeks(days) => {
                let days = sorted(days);
                if days.is_empty() {
                    // Not a rule that can be saved: keep the weekday it is on.
                    let passed = days_between(due, after);
                    return add_days(due, (passed / (n * 7) + 1) * n * 7);
                }
                let anchor = monday(due);
                let mut week = days_between(anchor, monday(after)) / 7 / n * n;
                loop {
                    let start = add_days(anchor, week * 7);
                    for day in &days {
                        let date = add_days(start, *day as i64);
                        if date > after || date == Date::MAX {
                            return date;
                        }
                    }
                    week += n;
                }
            }
            Every::Months { day } => {
                let anchor = month_index(due);
                let mut step = (month_index(after) - anchor) / n * n;
                loop {
                    let date = month_date(anchor + step, *day);
                    if date > after || date == Date::MAX {
                        return date;
                    }
                    step += n;
                }
            }
            Every::Years { month, day } => {
                let anchor = i64::from(due.year());
                let mut step = (i64::from(after.year()) - anchor) / n * n;
                loop {
                    let date = year_date(anchor + step, *month, *day);
                    if date > after || date == Date::MAX {
                        return date;
                    }
                    step += n;
                }
            }
        }
    }
}

impl Recurrence {
    /// The day of the month the rule wanted for `date`, when that month is too short for it
    /// and `date` fell on its last day instead: 29 for the 28th of February. `from` is the
    /// day the series was counted from: for a series counted from the completion, the day it
    /// was completed; otherwise the rule's own day decides and `from` is not read.
    pub fn adjusted_day(&self, date: Date, from: Date) -> Option<u8> {
        let wanted = match (&self.every, self.from) {
            (Every::Days | Every::Weeks(_), _) => return None,
            (Every::Months { .. } | Every::Years { .. }, From::Done) => from.day() as u8,
            (Every::Months { day } | Every::Years { day, .. }, From::Due) => *day,
        };
        (date.day() as u8 != wanted).then_some(wanted)
    }
}

/// ASCII digits only: `str::parse` would also take a sign.
fn number(text: &str) -> Option<u16> {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

fn days_in_month_of_leap_year(month: u8) -> u8 {
    match month {
        2 => 29,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn add_days(date: Date, days: i64) -> Date {
    // `days.days()` panics for a span out of range; this one reports it.
    match jiff::Span::new()
        .try_days(days)
        .and_then(|span| date.checked_add(span))
    {
        Ok(date) => date,
        Err(_) if days < 0 => Date::MIN,
        Err(_) => Date::MAX,
    }
}

fn days_between(from: Date, to: Date) -> i64 {
    to.since((Unit::Day, from))
        .map_or(0, |span| i64::from(span.get_days()))
}

fn monday(date: Date) -> Date {
    add_days(date, -i64::from(date.weekday().to_monday_zero_offset()))
}

/// Months since year 0, so that months can be added without thinking about years.
fn month_index(date: Date) -> i64 {
    i64::from(date.year()) * 12 + i64::from(date.month()) - 1
}

/// `day` of the month with this index, or its last day if it is shorter.
fn month_date(index: i64, day: u8) -> Date {
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as i8 + 1);
    let Ok(year) = i16::try_from(year) else {
        return if year < 0 { Date::MIN } else { Date::MAX };
    };
    let Ok(first) = Date::new(year, month, 1) else {
        return if year < 0 { Date::MIN } else { Date::MAX };
    };
    Date::new(year, month, first.days_in_month().min(day as i8)).unwrap_or(first)
}

fn year_date(year: i64, month: u8, day: u8) -> Date {
    month_date(year * 12 + i64::from(month) - 1, day)
}

fn add_months(date: Date, months: i64) -> Date {
    month_date(month_index(date) + months, date.day() as u8)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use Weekday::{Friday, Monday, Sunday, Thursday, Tuesday, Wednesday};

    fn rule(interval: u16, every: Every) -> Recurrence {
        Recurrence {
            interval,
            every,
            from: From::Due,
        }
    }

    fn done(interval: u16, every: Every) -> Recurrence {
        Recurrence {
            from: From::Done,
            ..rule(interval, every)
        }
    }

    fn weekly(interval: u16, days: &[Weekday]) -> Recurrence {
        rule(interval, Every::Weeks(days.to_vec()))
    }

    fn monthly(interval: u16, day: u8) -> Recurrence {
        rule(interval, Every::Months { day })
    }

    fn yearly(interval: u16, month: u8, day: u8) -> Recurrence {
        rule(interval, Every::Years { month, day })
    }

    #[test]
    fn text_goes_back_and_forth() {
        let cases = [
            (rule(1, Every::Days), "FREQ=DAILY;INTERVAL=1"),
            (rule(3, Every::Days), "FREQ=DAILY;INTERVAL=3"),
            (rule(999, Every::Days), "FREQ=DAILY;INTERVAL=999"),
            (
                weekly(1, &[Monday, Thursday]),
                "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,TH",
            ),
            (weekly(2, &[Sunday]), "FREQ=WEEKLY;INTERVAL=2;BYDAY=SU"),
            (monthly(1, 31), "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=31"),
            (
                yearly(1, 2, 29),
                "FREQ=YEARLY;INTERVAL=1;BYMONTH=2;BYMONTHDAY=29",
            ),
            (done(2, Every::Days), "FREQ=DAILY;INTERVAL=2"),
            (done(4, Every::Weeks(Vec::new())), "FREQ=WEEKLY;INTERVAL=4"),
            (
                done(5, Every::Months { day: 17 }),
                "FREQ=MONTHLY;INTERVAL=5;BYMONTHDAY=17",
            ),
        ];
        for (rule, text) in cases {
            assert!(rule.is_valid(), "{text}");
            assert_eq!(rule.rule_text(), text);
            assert_eq!(
                Recurrence::from_text(text, rule.from.as_str()),
                Some(rule),
                "{text}"
            );
        }
    }

    #[test]
    fn days_are_saved_from_monday_to_sunday_and_read_in_any_order() {
        let shuffled = weekly(1, &[Sunday, Tuesday, Monday]);
        assert_eq!(
            shuffled.rule_text(),
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,TU,SU"
        );
        let read = Recurrence::from_text("FREQ=WEEKLY;INTERVAL=1;BYDAY=SU,TU,MO", "due");
        assert_eq!(read, Some(weekly(1, &[Monday, Tuesday, Sunday])));
    }

    #[test]
    fn what_is_not_exactly_a_rule_is_not_read() {
        let due = [
            "",
            "FREQ=DAILY",
            "INTERVAL=1",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;INTERVAL=1000",
            "FREQ=DAILY;INTERVAL=-1",
            "FREQ=DAILY;INTERVAL=+1",
            "FREQ=DAILY;INTERVAL=",
            "FREQ=DAILY;INTERVAL=1;INTERVAL=2",
            "FREQ=DAILY;FREQ=DAILY;INTERVAL=1",
            "FREQ=DAILY;INTERVAL=1;COUNT=3",
            "FREQ=DAILY;INTERVAL=1;UNTIL=20270101",
            "FREQ=HOURLY;INTERVAL=1",
            "freq=daily;interval=1",
            "FREQ=DAILY;INTERVAL=1;",
            "FREQ=DAILY;INTERVAL=1;BYDAY=MO",
            "FREQ=DAILY;INTERVAL=1;BYMONTHDAY=3",
            "FREQ=WEEKLY;INTERVAL=1",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,MO",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=XX",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=1MO",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO;BYDAY=TU",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO;BYMONTH=1",
            "FREQ=MONTHLY;INTERVAL=1",
            "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=0",
            "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=32",
            "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=-1",
            "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=300",
            "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=1;BYMONTH=1",
            "FREQ=YEARLY;INTERVAL=1",
            "FREQ=YEARLY;INTERVAL=1;BYMONTH=2",
            "FREQ=YEARLY;INTERVAL=1;BYMONTHDAY=2",
            "FREQ=YEARLY;INTERVAL=1;BYMONTH=13;BYMONTHDAY=1",
            "FREQ=YEARLY;INTERVAL=1;BYMONTH=0;BYMONTHDAY=1",
            "FREQ=YEARLY;INTERVAL=1;BYMONTH=2;BYMONTHDAY=30",
            "FREQ=YEARLY;INTERVAL=1;BYMONTH=4;BYMONTHDAY=31",
            "FREQ=YEARLY;INTERVAL=1;BYMONTH=1;BYMONTHDAY=1;BYDAY=MO",
        ];
        for text in due {
            assert_eq!(Recurrence::from_text(text, "due"), None, "{text:?}");
        }
        // Counting from the completion has no days.
        assert_eq!(
            Recurrence::from_text("FREQ=WEEKLY;INTERVAL=1;BYDAY=MO", "done"),
            None
        );
        assert!(Recurrence::from_text("FREQ=WEEKLY;INTERVAL=1", "done").is_some());
        // Counting from the due date needs at least one.
        assert_eq!(Recurrence::from_text("FREQ=WEEKLY;INTERVAL=1", "due"), None);
        // Where it counts from has to be one of the two.
        for from in ["", "Due", "DONE", "never"] {
            assert_eq!(Recurrence::from_text("FREQ=DAILY;INTERVAL=1", from), None);
        }
    }

    #[test]
    fn a_rule_that_could_not_be_read_back_is_not_valid() {
        assert!(!rule(0, Every::Days).is_valid());
        assert!(!rule(1000, Every::Days).is_valid());
        assert!(!weekly(1, &[]).is_valid());
        assert!(!weekly(1, &[Monday, Monday]).is_valid());
        assert!(!done(1, Every::Weeks(vec![Monday])).is_valid());
        assert!(!monthly(1, 0).is_valid());
        assert!(!monthly(1, 32).is_valid());
        assert!(!yearly(1, 13, 1).is_valid());
        assert!(!yearly(1, 2, 30).is_valid());
        assert!(yearly(1, 2, 29).is_valid());
    }

    #[test]
    fn the_first_date_is_today_or_the_first_after_it() {
        let wednesday = date(2027, 3, 10);
        assert_eq!(rule(3, Every::Days).first(wednesday), wednesday);
        assert_eq!(done(3, Every::Days).first(wednesday), wednesday);
        assert_eq!(
            done(3, Every::Months { day: 1 }).first(wednesday),
            wednesday
        );
        assert_eq!(weekly(1, &[Wednesday]).first(wednesday), wednesday);
        assert_eq!(
            weekly(1, &[Monday, Thursday]).first(wednesday),
            date(2027, 3, 11)
        );
        assert_eq!(weekly(2, &[Tuesday]).first(wednesday), date(2027, 3, 16));
        assert_eq!(
            weekly(1, &[Monday]).first(date(2027, 12, 31)),
            date(2028, 1, 3)
        );
        assert_eq!(monthly(1, 10).first(wednesday), wednesday);
        assert_eq!(monthly(1, 9).first(wednesday), date(2027, 4, 9));
        assert_eq!(monthly(1, 31).first(wednesday), date(2027, 3, 31));
        assert_eq!(monthly(1, 31).first(date(2027, 2, 10)), date(2027, 2, 28));
        assert_eq!(monthly(1, 31).first(date(2027, 4, 30)), date(2027, 4, 30));
        assert_eq!(monthly(1, 5).first(date(2027, 12, 6)), date(2028, 1, 5));
        assert_eq!(yearly(1, 3, 10).first(wednesday), wednesday);
        assert_eq!(yearly(1, 3, 9).first(wednesday), date(2028, 3, 9));
        assert_eq!(yearly(1, 2, 29).first(date(2027, 1, 1)), date(2027, 2, 28));
        assert_eq!(yearly(1, 2, 29).first(date(2027, 3, 1)), date(2028, 2, 29));
        assert_eq!(yearly(1, 2, 29).first(date(2100, 1, 1)), date(2100, 2, 28));
    }

    #[test]
    fn every_n_days_skips_what_was_missed_and_does_not_repeat_a_date() {
        let r = rule(3, Every::Days);
        let due = date(2027, 3, 10);
        assert_eq!(r.next(due, due), date(2027, 3, 13));
        // Early: the next one still comes after the date it was due.
        assert_eq!(r.next(due, date(2027, 3, 1)), date(2027, 3, 13));
        // Late by a few days: only one task, on the first date of the series after today.
        assert_eq!(r.next(due, date(2027, 3, 12)), date(2027, 3, 13));
        assert_eq!(r.next(due, date(2027, 3, 13)), date(2027, 3, 16));
        assert_eq!(r.next(due, date(2027, 3, 14)), date(2027, 3, 16));
        // Years late, without walking through them.
        assert_eq!(
            r.next(date(2020, 1, 1), date(2027, 3, 10)),
            date(2027, 3, 13)
        );
        assert_eq!(
            rule(1, Every::Days).next(date(2027, 12, 31), date(2027, 12, 31)),
            date(2028, 1, 1)
        );
    }

    #[test]
    fn weekly_from_the_due_date() {
        // 2027-03-10 is a Wednesday.
        let r = weekly(1, &[Monday, Thursday]);
        let due = date(2027, 3, 11); // Thursday
        assert_eq!(r.next(due, due), date(2027, 3, 15));
        assert_eq!(
            r.next(date(2027, 3, 15), date(2027, 3, 15)),
            date(2027, 3, 18)
        );
        // Three weeks late: one next, the first date after today, not three.
        assert_eq!(r.next(due, date(2027, 4, 1)), date(2027, 4, 5));
        assert_eq!(r.next(due, date(2027, 4, 5)), date(2027, 4, 8));
        // Early.
        assert_eq!(r.next(due, date(2027, 3, 8)), date(2027, 3, 15));
        // A date set by hand that is not in the rule: the rest of its week still counts.
        assert_eq!(
            r.next(date(2027, 3, 10), date(2027, 3, 10)),
            date(2027, 3, 11)
        );
        assert_eq!(
            r.next(date(2027, 3, 9), date(2027, 3, 1)),
            date(2027, 3, 11)
        );
        // Sunday is the end of the week that began on Monday.
        assert_eq!(
            r.next(date(2027, 3, 14), date(2027, 3, 14)),
            date(2027, 3, 15)
        );
        let sunday = weekly(1, &[Sunday]);
        assert_eq!(
            sunday.next(date(2027, 3, 14), date(2027, 3, 14)),
            date(2027, 3, 21)
        );
        assert_eq!(
            sunday.next(date(2027, 3, 8), date(2027, 3, 8)),
            date(2027, 3, 14)
        );
    }

    #[test]
    fn weekly_every_two_or_three_weeks() {
        let r = weekly(2, &[Monday, Friday]);
        let monday = date(2027, 3, 8);
        assert_eq!(r.next(monday, monday), date(2027, 3, 12));
        // The weeks are counted from the one it was due in.
        assert_eq!(
            r.next(date(2027, 3, 12), date(2027, 3, 12)),
            date(2027, 3, 22)
        );
        assert_eq!(
            r.next(date(2027, 3, 22), date(2027, 3, 22)),
            date(2027, 3, 26)
        );
        // Completed in the week in between: it waits for the one that belongs to the series.
        assert_eq!(r.next(monday, date(2027, 3, 16)), date(2027, 3, 22));
        assert_eq!(r.next(monday, date(2027, 3, 22)), date(2027, 3, 26));
        // Late by many weeks.
        assert_eq!(r.next(monday, date(2027, 6, 3)), date(2027, 6, 4));
        assert_eq!(r.next(monday, date(2027, 6, 7)), date(2027, 6, 14));
        // A date by hand in the middle of the first week.
        assert_eq!(
            r.next(date(2027, 3, 10), date(2027, 3, 10)),
            date(2027, 3, 12)
        );
        let three = weekly(3, &[Tuesday]);
        assert_eq!(
            three.next(date(2027, 3, 9), date(2027, 3, 9)),
            date(2027, 3, 30)
        );
        assert_eq!(
            three.next(date(2027, 3, 9), date(2027, 3, 31)),
            date(2027, 4, 20)
        );
        // Across the year.
        assert_eq!(
            three.next(date(2027, 12, 21), date(2027, 12, 21)),
            date(2028, 1, 11)
        );
    }

    #[test]
    fn monthly_keeps_the_day_and_gives_the_last_one_of_short_months() {
        let r = monthly(1, 31);
        assert_eq!(
            r.next(date(2027, 1, 31), date(2027, 1, 31)),
            date(2027, 2, 28)
        );
        assert_eq!(
            r.next(date(2027, 2, 28), date(2027, 2, 28)),
            date(2027, 3, 31)
        );
        assert_eq!(
            r.next(date(2027, 3, 31), date(2027, 3, 31)),
            date(2027, 4, 30)
        );
        assert_eq!(
            r.next(date(2027, 4, 30), date(2027, 4, 30)),
            date(2027, 5, 31)
        );
        assert_eq!(
            r.next(date(2028, 1, 31), date(2028, 1, 31)),
            date(2028, 2, 29)
        );
        assert_eq!(
            r.next(date(2027, 12, 31), date(2027, 12, 31)),
            date(2028, 1, 31)
        );
        // The 30th, in February.
        let r = monthly(1, 30);
        assert_eq!(
            r.next(date(2027, 1, 30), date(2027, 1, 30)),
            date(2027, 2, 28)
        );
        assert_eq!(
            r.next(date(2100, 1, 30), date(2100, 1, 30)),
            date(2100, 2, 28)
        );
        // Every two and thirteen months.
        assert_eq!(
            monthly(2, 15).next(date(2027, 11, 15), date(2027, 11, 15)),
            date(2028, 1, 15)
        );
        assert_eq!(
            monthly(13, 15).next(date(2027, 11, 15), date(2027, 11, 15)),
            date(2028, 12, 15)
        );
        // Late by months: one, the first of the series after today.
        let r = monthly(1, 10);
        assert_eq!(
            r.next(date(2027, 1, 10), date(2027, 3, 10)),
            date(2027, 4, 10)
        );
        assert_eq!(
            r.next(date(2027, 1, 10), date(2027, 3, 9)),
            date(2027, 3, 10)
        );
        assert_eq!(
            monthly(3, 10).next(date(2027, 1, 10), date(2027, 4, 11)),
            date(2027, 7, 10)
        );
        assert_eq!(
            monthly(3, 10).next(date(2027, 1, 10), date(2027, 4, 10)),
            date(2027, 7, 10)
        );
        assert_eq!(
            monthly(3, 10).next(date(2027, 1, 10), date(2027, 4, 9)),
            date(2027, 4, 10)
        );
        // A date by hand that is not the day: what is left of its month counts.
        assert_eq!(
            monthly(1, 20).next(date(2027, 3, 5), date(2027, 3, 5)),
            date(2027, 3, 20)
        );
        assert_eq!(
            monthly(1, 20).next(date(2027, 3, 25), date(2027, 3, 25)),
            date(2027, 4, 20)
        );
        // The 31st when it was set to the 28th of February: back to the 31st.
        assert_eq!(
            monthly(1, 31).next(date(2027, 2, 28), date(2027, 2, 28)),
            date(2027, 3, 31)
        );
    }

    #[test]
    fn yearly_and_the_29th_of_february() {
        let r = yearly(1, 2, 29);
        assert_eq!(
            r.next(date(2027, 2, 28), date(2027, 2, 28)),
            date(2028, 2, 29)
        );
        assert_eq!(
            r.next(date(2028, 2, 29), date(2028, 2, 29)),
            date(2029, 2, 28)
        );
        assert_eq!(
            r.next(date(2099, 2, 28), date(2099, 2, 28)),
            date(2100, 2, 28)
        );
        // 2100 is not a leap year; 2096 and 2104 are.
        assert_eq!(
            r.next(date(2096, 2, 29), date(2096, 2, 29)),
            date(2097, 2, 28)
        );
        assert_eq!(
            r.next(date(2099, 2, 28), date(2100, 2, 28)),
            date(2101, 2, 28)
        );
        assert_eq!(
            r.next(date(2103, 2, 28), date(2103, 2, 28)),
            date(2104, 2, 29)
        );
        assert_eq!(
            yearly(4, 2, 29).next(date(2028, 2, 29), date(2028, 2, 29)),
            date(2032, 2, 29)
        );
        assert_eq!(
            yearly(100, 2, 29).next(date(2000, 2, 29), date(2000, 2, 29)),
            date(2100, 2, 28)
        );
        // Other days.
        let r = yearly(1, 12, 31);
        assert_eq!(
            r.next(date(2027, 12, 31), date(2027, 12, 31)),
            date(2028, 12, 31)
        );
        // Two years late.
        let r = yearly(1, 6, 15);
        assert_eq!(
            r.next(date(2025, 6, 15), date(2027, 3, 10)),
            date(2027, 6, 15)
        );
        assert_eq!(
            r.next(date(2025, 6, 15), date(2027, 6, 15)),
            date(2028, 6, 15)
        );
        assert_eq!(
            yearly(2, 6, 15).next(date(2025, 6, 15), date(2027, 6, 14)),
            date(2027, 6, 15)
        );
        assert_eq!(
            yearly(2, 6, 15).next(date(2025, 6, 15), date(2027, 6, 16)),
            date(2029, 6, 15)
        );
        // Moved by hand before the day: it is still this year's.
        assert_eq!(
            r.next(date(2027, 3, 1), date(2027, 3, 1)),
            date(2027, 6, 15)
        );
    }

    #[test]
    fn from_the_completion_adds_the_interval_to_that_day() {
        let day = date(2027, 3, 10);
        // `due` does not matter.
        for due in [date(2020, 1, 1), day, date(2030, 1, 1)] {
            assert_eq!(done(3, Every::Days).next(due, day), date(2027, 3, 13));
            assert_eq!(
                done(2, Every::Weeks(Vec::new())).next(due, day),
                date(2027, 3, 24)
            );
            assert_eq!(
                done(1, Every::Months { day: 1 }).next(due, day),
                date(2027, 4, 10)
            );
            assert_eq!(
                done(1, Every::Years { month: 1, day: 1 }).next(due, day),
                date(2028, 3, 10)
            );
        }
        let months = done(1, Every::Months { day: 1 });
        assert_eq!(months.next(day, date(2027, 1, 31)), date(2027, 2, 28));
        assert_eq!(months.next(day, date(2028, 1, 31)), date(2028, 2, 29));
        assert_eq!(months.next(day, date(2027, 3, 31)), date(2027, 4, 30));
        assert_eq!(months.next(day, date(2027, 12, 31)), date(2028, 1, 31));
        assert_eq!(
            done(6, Every::Months { day: 1 }).next(day, date(2027, 8, 31)),
            date(2028, 2, 29)
        );
        let years = done(1, Every::Years { month: 1, day: 1 });
        assert_eq!(years.next(day, date(2028, 2, 29)), date(2029, 2, 28));
        assert_eq!(years.next(day, date(2099, 2, 28)), date(2100, 2, 28));
        assert_eq!(
            done(4, Every::Years { month: 1, day: 1 }).next(day, date(2096, 2, 29)),
            date(2100, 2, 28)
        );
        assert_eq!(
            done(1, Every::Days).next(day, date(2027, 12, 31)),
            date(2028, 1, 1)
        );
    }

    #[test]
    fn near_the_end_of_the_calendar_nothing_panics() {
        let last = Date::MAX;
        let first = Date::MIN;
        let rules = [
            rule(999, Every::Days),
            weekly(999, &[Monday, Sunday]),
            monthly(999, 31),
            yearly(999, 2, 29),
            done(999, Every::Days),
            done(999, Every::Weeks(Vec::new())),
            done(999, Every::Months { day: 31 }),
            done(999, Every::Years { month: 2, day: 29 }),
        ];
        for rule in rules {
            for day in [
                last,
                date(9999, 12, 1),
                date(9998, 6, 15),
                first,
                date(-9999, 1, 5),
            ] {
                for other in [last, day, first] {
                    let _ = rule.first(day);
                    let _ = rule.next(day, other);
                }
            }
            // At the end there is nothing later to give.
            assert!(rule.next(last, last) <= last);
        }
        assert_eq!(rule(1, Every::Days).next(last, last), last);
        assert_eq!(
            yearly(1, 12, 31).next(date(9998, 12, 31), date(9998, 12, 31)),
            last
        );
        assert_eq!(
            monthly(1, 31).next(date(9999, 11, 30), date(9999, 11, 30)),
            last
        );
    }

    /// Whether `date` is a date of the series the rule makes from `anchor`, counted from it.
    fn in_series(rule: &Recurrence, anchor: Date, date: Date) -> bool {
        let n = i64::from(rule.interval);
        match &rule.every {
            Every::Days => days_between(anchor, date) % n == 0,
            Every::Weeks(days) => {
                days.iter()
                    .any(|d| offset(*d) == date.weekday().to_monday_zero_offset() as usize)
                    && (days_between(monday(anchor), monday(date)) / 7) % n == 0
            }
            Every::Months { day } => {
                let wanted = (*day as i8).min(date.days_in_month());
                date.day() == wanted && (month_index(date) - month_index(anchor)) % n == 0
            }
            Every::Years { month, day } => {
                let wanted = (*day as i8).min(
                    Date::new(date.year(), *month as i8, 1)
                        .unwrap()
                        .days_in_month(),
                );
                date.month() == *month as i8
                    && date.day() == wanted
                    && i64::from(date.year() - anchor.year()) % n == 0
            }
        }
    }

    #[test]
    fn each_kind_walks_for_years_always_forward_and_inside_its_series() {
        let start = date(2026, 12, 28);
        let rules = [
            rule(1, Every::Days),
            rule(3, Every::Days),
            rule(10, Every::Days),
            weekly(1, &[Monday]),
            weekly(1, &[Monday, Thursday, Sunday]),
            weekly(2, &[Tuesday, Friday]),
            weekly(5, &Weekday::ALL),
            monthly(1, 31),
            monthly(1, 30),
            monthly(1, 29),
            monthly(1, 1),
            monthly(2, 31),
            monthly(5, 15),
            yearly(1, 2, 29),
            yearly(1, 12, 31),
            yearly(4, 2, 29),
            yearly(3, 3, 1),
        ];
        for rule in rules {
            let text = rule.rule_text();
            let first = rule.first(start);
            assert!(first >= start, "{text}");
            assert!(in_series(&rule, first, first), "{text}: first {first}");
            let mut previous = first;
            let mut count = 0;
            // Completed on the due date, and then a few days early or late.
            for step in 0..400 {
                let done = match step % 4 {
                    0 => previous,
                    1 => add_days(previous, -3),
                    2 => add_days(previous, 5),
                    _ => add_days(previous, 40),
                };
                let next = rule.next(previous, done);
                assert!(next > previous, "{text}: {previous} -> {next}");
                assert!(next > done, "{text}: {previous} done {done} -> {next}");
                assert!(
                    in_series(&rule, first, next),
                    "{text}: {previous} -> {next}"
                );
                // And no date of the series was skipped that comes after both.
                let mut between = add_days(previous.max(done), 1);
                while between < next {
                    assert!(
                        !in_series(&rule, first, between),
                        "{text}: {previous} done {done}: skipped {between}"
                    );
                    between = add_days(between, 1);
                }
                previous = next;
                count += 1;
            }
            assert_eq!(count, 400);
        }
    }

    #[test]
    fn counting_from_the_completion_walks_forward_too() {
        let rules = [
            done(1, Every::Days),
            done(7, Every::Days),
            done(1, Every::Weeks(Vec::new())),
            done(3, Every::Weeks(Vec::new())),
            done(1, Every::Months { day: 1 }),
            done(7, Every::Months { day: 1 }),
            done(1, Every::Years { month: 1, day: 1 }),
            done(2, Every::Years { month: 1, day: 1 }),
        ];
        for rule in rules {
            let mut day = date(2027, 1, 31);
            for _ in 0..300 {
                let next = rule.next(day, day);
                assert!(next > day, "{}: {day}", rule.rule_text());
                day = next;
            }
            let day = date(2028, 2, 29);
            assert!(rule.next(day, day) > day);
        }
    }

    #[test]
    fn a_date_moved_by_a_short_month_says_the_day_it_wanted() {
        let monthly = monthly(1, 29);
        assert_eq!(
            monthly.adjusted_day(date(2027, 2, 28), date(2027, 1, 29)),
            Some(29)
        );
        assert_eq!(
            monthly.adjusted_day(date(2027, 3, 29), date(2027, 2, 28)),
            None
        );
        // A leap year keeps the 29th of February.
        assert_eq!(
            monthly.adjusted_day(date(2028, 2, 29), date(2028, 1, 29)),
            None
        );
        let leap = yearly(1, 2, 29);
        assert_eq!(
            leap.adjusted_day(date(2027, 2, 28), date(2026, 2, 28)),
            Some(29)
        );
        assert_eq!(
            leap.adjusted_day(date(2028, 2, 29), date(2027, 2, 28)),
            None
        );
        // Counting from the completion, the day it was completed is the one that counts.
        let after = done(1, Every::Months { day: 31 });
        assert_eq!(
            after.adjusted_day(date(2027, 2, 28), date(2027, 1, 31)),
            Some(31)
        );
        assert_eq!(
            after.adjusted_day(date(2027, 3, 15), date(2027, 2, 15)),
            None
        );
        // Days and weeks never move.
        assert_eq!(
            rule(1, Every::Days).adjusted_day(date(2027, 2, 28), date(2027, 2, 27)),
            None
        );
        assert_eq!(
            weekly(1, &[Monday]).adjusted_day(date(2027, 3, 1), date(2027, 2, 22)),
            None
        );
        // What `next` gives is what is asked: the chain from the 29th passes through the 28th.
        let first = monthly.next(date(2027, 1, 29), date(2027, 1, 29));
        assert_eq!(first, date(2027, 2, 28));
        assert_eq!(monthly.next(first, first), date(2027, 3, 29));
    }
}
