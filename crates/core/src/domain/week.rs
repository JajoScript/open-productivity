// SPDX-License-Identifier: GPL-3.0-or-later

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Weekday::Monday => "monday",
            Weekday::Tuesday => "tuesday",
            Weekday::Wednesday => "wednesday",
            Weekday::Thursday => "thursday",
            Weekday::Friday => "friday",
            Weekday::Saturday => "saturday",
            Weekday::Sunday => "sunday",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Weekday> {
        Weekday::ALL.into_iter().find(|d| d.as_str() == s)
    }

    /// The seven days in order, starting at `self`.
    pub fn week_from(self) -> [Weekday; 7] {
        let start = Weekday::ALL.iter().position(|d| *d == self).unwrap_or(0);
        std::array::from_fn(|i| Weekday::ALL[(start + i) % 7])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn week_from_starts_at_the_given_day() {
        assert_eq!(Weekday::Monday.week_from(), Weekday::ALL);
        use Weekday::*;
        assert_eq!(
            Sunday.week_from(),
            [
                Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday
            ]
        );
        assert_eq!(
            Thursday.week_from(),
            [
                Thursday, Friday, Saturday, Sunday, Monday, Tuesday, Wednesday
            ]
        );
    }
}
