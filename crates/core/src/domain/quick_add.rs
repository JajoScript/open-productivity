// SPDX-License-Identifier: GPL-3.0-or-later

//! Reads a task written in one line, like "Comprar pan mañana 18:00 #cocina": the title and,
//! from the end of the line backwards, its date, time, repetition and group. Pure: it knows
//! nothing of the screen or the database.

use std::ops::Range;

use crate::domain::dates::{
    Date, Time, fold, is_weekday_abbreviation, parse_date, parse_time, weekday_offset,
};
use crate::domain::recurrence::{self, Every, MAX_INTERVAL, Recurrence};
use crate::domain::week::Weekday;
use crate::preferences::Language;
use crate::storage::group::{Group, GroupId};
use crate::storage::task::Due;

/// What was found and the bytes of the line it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found<T> {
    pub value: T,
    pub span: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickTask {
    pub title: String,
    pub date: Option<Found<Date>>,
    pub time: Option<Found<Time>>,
    pub recurrence: Option<Found<Recurrence>>,
    pub group: Option<Found<GroupId>>,
}

impl QuickTask {
    /// A time without a date is today; a repetition without a date, its first one from
    /// `today`. A date that was written is kept, even if the rule does not fall on it.
    pub fn due(&self, today: Date) -> Option<Due> {
        let date = match (&self.date, &self.recurrence) {
            (Some(date), _) => date.value,
            (None, Some(rule)) => rule.value.first(today),
            (None, None) if self.time.is_some() => today,
            (None, None) => return None,
        };
        Some(Due {
            date,
            time: self.time.as_ref().map(|t| t.value),
        })
    }
}

#[derive(Clone, Copy)]
enum Unit {
    Day,
    Week,
    Month,
    Year,
}

/// A repetition before the date is known: "every week" falls on the day of the week of the
/// date, which may have been written before or after it.
#[derive(Clone, Copy)]
enum Shape {
    Every(Unit, u16),
    /// A day of the week, Monday as 0.
    On(usize),
}

enum Kind {
    Date(Date),
    Time(Time),
    Repeat(Shape),
    Group(GroupId),
}

/// The words from `first` to where the reading stands.
struct Candidate {
    first: usize,
    kind: Kind,
}

struct Word {
    span: Range<usize>,
    folded: String,
}

fn split_words(line: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices() {
        match (c.is_whitespace(), start) {
            (true, Some(s)) => {
                words.push(word(line, s..i));
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(s) = start {
        words.push(word(line, s..line.len()));
    }
    words
}

fn word(line: &str, span: Range<usize>) -> Word {
    Word {
        folded: fold(&line[span.clone()]),
        span,
    }
}

struct Reader<'a> {
    line: &'a str,
    words: Vec<Word>,
    today: Date,
    language: Language,
    groups: &'a [Group],
}

/// Reads `line` from the end. `ignored` are spans the person turned back into text: no datum
/// takes any part of them, but they do not stop the reading.
pub fn parse(
    line: &str,
    ignored: &[Range<usize>],
    today: Date,
    language: Language,
    groups: &[Group],
) -> QuickTask {
    let reader = Reader {
        line,
        words: split_words(line),
        today,
        language,
        groups,
    };
    let (mut date, mut time, mut repeat, mut group) = (None, None, None, None);
    let mut end = reader.words.len();
    while end > 0 {
        let mut candidates = reader.candidates(
            end,
            [
                date.is_some(),
                time.is_some(),
                repeat.is_some(),
                group.is_some(),
            ],
        );
        candidates.sort_by_key(|c| c.first);
        let span_of =
            |c: &Candidate| reader.words[c.first].span.start..reader.words[end - 1].span.end;
        let mut blocked = None;
        let mut taken = None;
        for c in candidates {
            let span = span_of(&c);
            if touches(ignored, &span) {
                blocked.get_or_insert(c.first);
                continue;
            }
            if matches!(c.kind, Kind::Date(_)) && reader.in_unsupported_every(c.first) {
                blocked = None;
                break;
            }
            let first = c.first;
            match c.kind {
                Kind::Date(value) => date = Some(Found { value, span }),
                Kind::Time(value) => time = Some(Found { value, span }),
                Kind::Repeat(shape) => repeat = Some(Found { value: shape, span }),
                Kind::Group(value) => group = Some(Found { value, span }),
            }
            taken = Some(first);
            break;
        }
        match taken.or(blocked) {
            Some(first) => end = first,
            None => break,
        }
    }

    let recurrence = repeat.map(|Found { value, span }| Found {
        value: build(value, date.as_ref().map(|d| d.value), today),
        span,
    });
    let mut removed: Vec<&Range<usize>> = [
        date.as_ref().map(|f| &f.span),
        time.as_ref().map(|f| &f.span),
        recurrence.as_ref().map(|f| &f.span),
        group.as_ref().map(|f| &f.span),
    ]
    .into_iter()
    .flatten()
    .collect();
    removed.sort_by_key(|r| r.start);
    QuickTask {
        title: title_without(line, &removed),
        date,
        time,
        recurrence,
        group,
    }
}

fn touches(ignored: &[Range<usize>], span: &Range<usize>) -> bool {
    ignored
        .iter()
        .any(|r| r.start < r.end && r.start < span.end && span.start < r.end)
}

/// The line without the spans, trimmed. Where something was taken out, what was around it
/// is left with one space.
fn title_without(line: &str, removed: &[&Range<usize>]) -> String {
    let mut title = String::new();
    let mut at = 0;
    let mut pieces = Vec::new();
    for r in removed {
        pieces.push(&line[at..r.start]);
        at = r.end;
    }
    pieces.push(&line[at..]);
    for (i, piece) in pieces.into_iter().enumerate() {
        if i == 0 {
            title.push_str(piece);
            continue;
        }
        let trimmed = title.trim_end().len();
        let gap = title[trimmed..]
            .chars()
            .next()
            .or_else(|| piece.chars().next().filter(|c| c.is_whitespace()));
        title.truncate(trimmed);
        let piece = piece.trim_start();
        if let Some(gap) = gap
            && !title.is_empty()
            && !piece.is_empty()
        {
            title.push(gap);
        }
        title.push_str(piece);
    }
    title.trim().to_string()
}

fn build(shape: Shape, date: Option<Date>, today: Date) -> Recurrence {
    let anchor = date.unwrap_or(today);
    let on = |offset: usize| Every::Weeks(vec![Weekday::ALL[offset]]);
    let (interval, every) = match shape {
        Shape::On(offset) => (1, on(offset)),
        Shape::Every(unit, n) => (
            n,
            match unit {
                Unit::Day => Every::Days,
                Unit::Week => on(anchor.weekday().to_monday_zero_offset() as usize),
                Unit::Month => Every::Months {
                    day: anchor.day() as u8,
                },
                Unit::Year => Every::Years {
                    month: anchor.month() as u8,
                    day: anchor.day() as u8,
                },
            },
        ),
    };
    Recurrence {
        interval,
        every,
        from: recurrence::From::Due,
    }
}

impl Reader<'_> {
    fn is(&self, index: usize, words: &[&str]) -> bool {
        words.contains(&self.words[index].folded.as_str())
    }

    /// Everything that can end at `end` (the words before it), for the kinds not taken yet:
    /// `[date, time, repetition, group]`.
    fn candidates(&self, end: usize, taken: [bool; 4]) -> Vec<Candidate> {
        let mut found = Vec::new();
        if !taken[0] {
            self.dates(end, &mut found);
        }
        if !taken[1] {
            self.times(end, &mut found);
        }
        if !taken[2] {
            found.extend(
                self.repeats(end)
                    .into_iter()
                    .map(|(first, shape)| Candidate {
                        first,
                        kind: Kind::Repeat(shape),
                    }),
            );
        }
        if !taken[3] {
            self.groups(end, &mut found);
        }
        found
    }

    fn folded_text(&self, first: usize, end: usize) -> String {
        let words: Vec<&str> = self.words[first..end]
            .iter()
            .map(|w| w.folded.as_str())
            .collect();
        words.join(" ")
    }

    fn dates(&self, end: usize, found: &mut Vec<Candidate>) {
        for len in 1..=2.min(end) {
            let first = end - len;
            let text = self.folded_text(first, end);
            let Some(date) = parse_date(&text, self.today, self.language) else {
                continue;
            };
            // Short names are too often words: "mar", "sun".
            if is_weekday_abbreviation(&text, self.language) {
                continue;
            }
            if len == 1 && first > 0 && self.is_part_of_a_phrase(first) {
                continue;
            }
            found.push(Candidate {
                first,
                kind: Kind::Date(date),
            });
            // "el lunes", "el 2027-01-12": only with a day of the week or a number.
            let numeric = text.as_bytes()[0].is_ascii_digit();
            let named = weekday_offset(&text, self.language).is_some();
            let article = match self.language {
                Language::Es => "el",
                Language::En => "on",
            };
            if len == 1 && (numeric || named) && first > 0 && self.is(first - 1, &[article]) {
                found.push(Candidate {
                    first: first - 1,
                    kind: Kind::Date(date),
                });
            }
        }
    }

    /// "la mañana" is the morning, and "the day after tomorrow" is not tomorrow.
    fn is_part_of_a_phrase(&self, at: usize) -> bool {
        match self.language {
            Language::Es => {
                self.is(at, &["manana"]) && self.is(at - 1, &["la", "una", "esta", "toda"])
            }
            Language::En => self.is(at, &["tomorrow"]) && self.is(at - 1, &["after"]),
        }
    }

    fn times(&self, end: usize, found: &mut Vec<Candidate>) {
        let mut add = |first: usize, time: Option<Time>| {
            if let Some(time) = time {
                found.push(Candidate {
                    first,
                    kind: Kind::Time(time),
                });
            }
        };
        let folded = |i: usize| self.words[i].folded.as_str();
        add(end - 1, self.clock(folded(end - 1), false));
        match self.language {
            Language::Es => {
                if end >= 3 && self.is(end - 3, &["a"]) && self.is(end - 2, &["la", "las"]) {
                    add(end - 3, self.clock(folded(end - 1), true));
                }
            }
            Language::En => {
                if end >= 2 && self.is(end - 1, &["am", "pm"]) && is_clock(folded(end - 2)) {
                    let text = self.folded_text(end - 2, end);
                    add(end - 2, parse_time(&text, self.language));
                }
                if end >= 2 && self.is(end - 2, &["at"]) {
                    add(end - 2, self.clock(folded(end - 1), true));
                }
                if end >= 3
                    && self.is(end - 3, &["at"])
                    && self.is(end - 1, &["am", "pm"])
                    && is_clock(folded(end - 2))
                {
                    let text = self.folded_text(end - 2, end);
                    add(end - 3, parse_time(&text, self.language));
                }
            }
        }
    }

    /// One word as a time: "9:30", in English "9pm"; a bare "9" only after "at" or "a las".
    fn clock(&self, word: &str, bare: bool) -> Option<Time> {
        let (core, suffixed) = match (self.language, word) {
            (Language::En, w) if w.ends_with("am") || w.ends_with("pm") => {
                (&w[..w.len() - 2], true)
            }
            _ => (word, false),
        };
        if !is_clock(core) || !(bare || suffixed || core.contains(':')) {
            return None;
        }
        parse_time(word, self.language)
    }

    /// "every week", "every 2 months", "every monday"; Spanish with "cada".
    fn repeats(&self, end: usize) -> Vec<(usize, Shape)> {
        let mut found = Vec::new();
        let every = self.every_word();
        if end >= 2 && self.is(end - 2, &[every]) {
            let last = self.words[end - 1].folded.as_str();
            if let Some(unit) = self.unit(last) {
                found.push((end - 2, Shape::Every(unit, 1)));
            } else if let Some(day) = weekday_offset(last, self.language) {
                found.push((end - 2, Shape::On(day)));
            }
        }
        if end >= 3
            && self.is(end - 3, &[every])
            && let Some(n) = interval(&self.words[end - 2].folded)
            && let Some(unit) = self.unit(&self.words[end - 1].folded)
        {
            found.push((end - 3, Shape::Every(unit, n)));
        }
        found
    }

    fn every_word(&self) -> &'static str {
        match self.language {
            Language::Es => "cada",
            Language::En => "every",
        }
    }

    /// Singular or plural, whatever the number.
    fn unit(&self, word: &str) -> Option<Unit> {
        let names: [[&str; 2]; 4] = match self.language {
            Language::Es => [
                ["dia", "dias"],
                ["semana", "semanas"],
                ["mes", "meses"],
                ["ano", "anos"],
            ],
            Language::En => [
                ["day", "days"],
                ["week", "weeks"],
                ["month", "months"],
                ["year", "years"],
            ],
        };
        let units = [Unit::Day, Unit::Week, Unit::Month, Unit::Year];
        names
            .iter()
            .position(|n| n.contains(&word))
            .map(|i| units[i])
    }

    /// Words that start with `#` up to `end`: the name may have spaces.
    fn groups(&self, end: usize, found: &mut Vec<Candidate>) {
        for first in 0..end {
            let start = self.words[first].span.start;
            if !self.line[start..].starts_with('#') {
                continue;
            }
            let tail = &self.line[start + 1..self.words[end - 1].span.end];
            if let Some(id) = find_group(tail, self.groups) {
                found.push(Candidate {
                    first,
                    kind: Kind::Group(id),
                });
            }
        }
    }

    /// Whether a date that starts at `first` belongs to a repetition that is not supported
    /// ("every monday and thursday", "every 2 mondays", "every morning"): all of it stays in
    /// the title.
    fn in_unsupported_every(&self, first: usize) -> bool {
        let every = self.every_word();
        for k in (0..first).rev() {
            let word = self.words[k].folded.trim_end_matches([',', ';']);
            if word == every {
                return !self.repeats(first).iter().any(|(at, _)| *at == k);
            }
            let joiner: &[&str] = match self.language {
                Language::Es => &["y", "e", "o", "u"],
                Language::En => &["and", "or", "other"],
            };
            let filler = joiner.contains(&word)
                || (!word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()))
                || parse_date(word, self.today, self.language).is_some();
            if !filler {
                return false;
            }
        }
        false
    }
}

/// "9", "09", "9:30": digits and at most one colon, as `parse_time` takes them; it decides.
fn is_clock(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit() || b == b':')
        && (text.len() <= 2 || text.contains(':'))
}

fn interval(word: &str) -> Option<u16> {
    if word.len() > 3 || !word.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    word.parse().ok().filter(|n| (1..=MAX_INTERVAL).contains(n))
}

/// A group by `name` or `Group/Subgroup`, without regard to case or accents. If several
/// have it, the only one at the top level, else none.
fn find_group(text: &str, groups: &[Group]) -> Option<GroupId> {
    let text = fold(text);
    if text.is_empty() {
        return None;
    }
    let matching: Vec<&Group> = groups
        .iter()
        .filter(|g| {
            fold(&g.name) == text
                || parent_of(g, groups)
                    .is_some_and(|p| format!("{}/{}", fold(&p.name), fold(&g.name)) == text)
        })
        .collect();
    if let [only] = matching.as_slice() {
        return Some(only.id);
    }
    let mut top = matching.iter().filter(|g| g.parent.is_none());
    match (top.next(), top.next()) {
        (Some(only), None) => Some(only.id),
        _ => None,
    }
}

fn parent_of<'a>(group: &Group, groups: &'a [Group]) -> Option<&'a Group> {
    let parent = group.parent?;
    groups.iter().find(|g| g.id == parent)
}

/// What the list writes when a group is chosen: `#Name` if `parse` reads that as the group,
/// else `#Group/Name`. `None` if there is no such group or no way to tell it apart.
pub fn group_tag(id: GroupId, groups: &[Group]) -> Option<String> {
    let group = groups.iter().find(|g| g.id == id)?;
    let mut tags = vec![format!("#{}", group.name)];
    if let Some(parent) = parent_of(group, groups) {
        tags.push(format!("#{}/{}", parent.name, group.name));
    }
    tags.into_iter().find(|tag| {
        let read = parse(tag, &[], Date::constant(2000, 1, 1), Language::Es, groups);
        read.title.is_empty() && read.group.is_some_and(|f| f.value == id)
    })
}

/// The groups whose name, or `Group/Subgroup`, has `query` in it, in the order of the panel:
/// each group followed by its subgroups. An empty `query` gives all of them.
pub fn matching_groups<'a>(query: &str, groups: &'a [Group]) -> Vec<&'a Group> {
    let query = fold(query);
    let mut tops: Vec<&Group> = groups.iter().filter(|g| g.parent.is_none()).collect();
    tops.sort_by_key(|g| g.position);
    let mut ordered = Vec::new();
    for top in tops {
        ordered.push(top);
        let mut subs: Vec<&Group> = groups.iter().filter(|g| g.parent == Some(top.id)).collect();
        subs.sort_by_key(|g| g.position);
        ordered.extend(subs);
    }
    // A subgroup whose group is not there is not lost.
    ordered.extend(
        groups
            .iter()
            .filter(|g| parent_of(g, groups).is_none() && g.parent.is_some()),
    );
    ordered.retain(|g| {
        fold(&g.name).contains(&query)
            || parent_of(g, groups)
                .is_some_and(|p| fold(&format!("{}/{}", p.name, g.name)).contains(&query))
    });
    ordered
}

#[cfg(test)]
mod tests;
