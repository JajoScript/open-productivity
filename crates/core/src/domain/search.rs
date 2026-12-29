// SPDX-License-Identifier: GPL-3.0-or-later

//! Search over the tasks in memory: title, note and steps, with no regard for case or accents.
//! It gives where each task matches and the stretches to mark, as byte ranges that are valid
//! in the text that is returned (the title, or the snippet).

use std::ops::Range;

use crate::domain::task::{Task, TaskId};

/// Letters of a note shown before the first match, and in all, when the note is long.
const SNIPPET_BEFORE: usize = 24;
const SNIPPET_LEN: usize = 96;
const ELLIPSIS: char = '…';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Note,
    Subtask,
}

/// The part of a task other than its title where a word was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub place: Place,
    /// The text, or a stretch of it with `…` where it was cut.
    pub snippet: String,
    /// Where `snippet` is to be marked: sorted, apart from each other, on letter boundaries.
    pub marks: Vec<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub task: TaskId,
    pub completed: bool,
    /// Where the title is to be marked; empty if no word is in it.
    pub title: Vec<Range<usize>>,
    /// The first note or step with a word in it.
    pub context: Option<Context>,
}

/// The tasks that have every word of `query` in their title, note or steps, pending ones
/// first and, in each kind, those with a word in the title before the rest. Within those
/// the order of `tasks` is kept. A query with no words finds nothing.
pub fn search(tasks: &[Task], query: &str) -> Vec<Hit> {
    let words = words(query);
    if words.is_empty() {
        return Vec::new();
    }
    // Most tasks have none of the words: they are told with letters alone, in one buffer,
    // and only the ones that do are folded again with the places of their letters.
    let mut scratch: Vec<char> = Vec::new();
    let mut hits: Vec<Hit> = tasks
        .iter()
        .filter(|task| has_every_word(task, &words, &mut scratch))
        .map(|task| hit(task, &words))
        .collect();
    hits.sort_by_key(|hit| (hit.completed, hit.title.is_empty()));
    hits
}

/// Whether every word is in the title, the note or a step, looking at each text only while a
/// word is still missing.
fn has_every_word(task: &Task, words: &[Vec<char>], scratch: &mut Vec<char>) -> bool {
    let mut missing: Vec<&[char]> = words.iter().map(Vec::as_slice).collect();
    let texts = std::iter::once(task.title.as_str())
        .chain(std::iter::once(task.note.as_str()))
        .chain(task.subtasks.iter().map(|step| step.title.as_str()));
    for text in texts {
        fold_letters(text, scratch);
        missing.retain(|word| !contains(scratch, word));
        if missing.is_empty() {
            return true;
        }
    }
    false
}

fn contains(text: &[char], word: &[char]) -> bool {
    let Some((first, _)) = word.split_first() else {
        return false;
    };
    if text.len() < word.len() {
        return false;
    }
    text[..=text.len() - word.len()]
        .iter()
        .enumerate()
        .any(|(at, c)| c == first && text[at..at + word.len()] == *word)
}

/// The place of each word in a task that has them all.
fn hit(task: &Task, words: &[Vec<char>]) -> Hit {
    let title = Folded::new(&task.title);
    let note = Folded::new(&task.note);
    let steps: Vec<Folded> = task
        .subtasks
        .iter()
        .map(|s| Folded::new(&s.title))
        .collect();
    let title_marks = title.marks(words);
    let mut context = None;
    if !note.chars.is_empty() && !note.marks(words).is_empty() {
        context = Some(snippet(Place::Note, &task.note, &note, words));
    } else {
        for (step, folded) in task.subtasks.iter().zip(&steps) {
            if !folded.marks(words).is_empty() {
                context = Some(snippet(Place::Subtask, &step.title, folded, words));
                break;
            }
        }
    }
    Hit {
        task: task.id,
        completed: task.completed_at.is_some(),
        title: title_marks,
        context,
    }
}

/// A stretch of `text` around the first match, if the text is long, with the marks inside it.
fn snippet(place: Place, text: &str, folded: &Folded, words: &[Vec<char>]) -> Context {
    let marks = folded.marks(words);
    let first = marks[0].start;
    // Lines are spaces here; both are one byte, so the ranges stay valid.
    let flat = |c: char| if c.is_control() { ' ' } else { c };
    let total = text.chars().count();
    let (mut from, mut to) = (0, text.len());
    if total > SNIPPET_LEN {
        let before = text[..first].chars().count().saturating_sub(SNIPPET_BEFORE);
        let start = text.char_indices().nth(before).map_or(0, |(at, _)| at);
        let end = text[start..]
            .char_indices()
            .nth(SNIPPET_LEN)
            .map_or(text.len(), |(at, _)| start + at);
        (from, to) = (start, end);
    }
    let mut out = String::new();
    if from > 0 {
        out.push(ELLIPSIS);
    }
    let lead = out.len();
    out.extend(text[from..to].chars().map(flat));
    let end_cut = to < text.len();
    if end_cut {
        out.push(ELLIPSIS);
    }
    let marks = marks
        .into_iter()
        .filter_map(|m| {
            let (s, e) = (m.start.max(from), m.end.min(to));
            (s < e).then(|| s - from + lead..e - from + lead)
        })
        .collect();
    Context {
        place,
        snippet: out,
        marks,
    }
}

/// The words of the query, folded; each is searched by itself.
fn words(query: &str) -> Vec<Vec<char>> {
    let mut words: Vec<Vec<char>> = query
        .split_whitespace()
        .map(|word| {
            let mut letters = Vec::new();
            fold_letters(word, &mut letters);
            letters
        })
        .filter(|word| !word.is_empty())
        .collect();
    words.sort();
    words.dedup();
    words
}

/// A text as it is compared: lower case and without accents, each letter with the bytes of
/// the original it came from. A letter that unfolds to two (`ß`) has the same bytes in both,
/// and an accent that was apart (`e` and U+0301) belongs to its letter.
struct Folded {
    chars: Vec<(char, usize, usize)>,
}

/// The letters of `text` as they are compared, with no record of where they came from.
fn fold_letters(text: &str, out: &mut Vec<char>) {
    out.clear();
    for original in text.chars() {
        if original.is_ascii() {
            out.push(original.to_ascii_lowercase());
        } else if !is_combining(original) {
            for lower in original.to_lowercase() {
                match plain(lower) {
                    Some(letters) => out.extend(letters.chars()),
                    None => out.push(lower),
                }
            }
        }
    }
}

impl Folded {
    fn new(text: &str) -> Self {
        let mut chars: Vec<(char, usize, usize)> = Vec::with_capacity(text.len());
        for (at, original) in text.char_indices() {
            let end = at + original.len_utf8();
            if original.is_ascii() {
                chars.push((original.to_ascii_lowercase(), at, end));
                continue;
            }
            if is_combining(original) {
                if let Some(last) = chars.last_mut() {
                    last.2 = end;
                }
                continue;
            }
            for lower in original.to_lowercase() {
                match plain(lower) {
                    Some(letters) => chars.extend(letters.chars().map(|c| (c, at, end))),
                    None => chars.push((lower, at, end)),
                }
            }
        }
        Self { chars }
    }

    /// The place of the first match of `word` at or after `from`, as folded letters.
    fn find(&self, word: &[char], from: usize) -> Option<usize> {
        if word.is_empty() || self.chars.len() < word.len() {
            return None;
        }
        (from..=self.chars.len() - word.len()).find(|&at| {
            self.chars[at..at + word.len()]
                .iter()
                .zip(word)
                .all(|(have, want)| have.0 == *want)
        })
    }

    /// Where every word is, as bytes of the original, joined where they touch or overlap.
    fn marks(&self, words: &[Vec<char>]) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        for word in words {
            let mut from = 0;
            while let Some(at) = self.find(word, from) {
                found.push(self.chars[at].1..self.chars[at + word.len() - 1].2);
                from = at + 1;
            }
        }
        found.sort_by_key(|m| (m.start, m.end));
        let mut joined: Vec<Range<usize>> = Vec::new();
        for mark in found {
            match joined.last_mut() {
                Some(last) if mark.start <= last.end => last.end = last.end.max(mark.end),
                _ => joined.push(mark),
            }
        }
        joined
    }
}

fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}')
}

/// The letters of a lower case letter without its accent, for the ones that have one.
fn plain(c: char) -> Option<&'static str> {
    const TABLE: [(&str, &str); 19] = [
        ("àáâãäåāăą", "a"),
        ("çćĉċč", "c"),
        ("ďđ", "d"),
        ("èéêëēĕėęě", "e"),
        ("ĝğġģ", "g"),
        ("ìíîïĩīĭįı", "i"),
        ("ĵ", "j"),
        ("ĺļľł", "l"),
        ("ñńņňŉ", "n"),
        ("òóôõöøōŏő", "o"),
        ("ŕŗř", "r"),
        ("śŝşš", "s"),
        ("ţťŧ", "t"),
        ("ùúûüũūŭůűų", "u"),
        ("ŵ", "w"),
        ("ýÿŷ", "y"),
        ("źżž", "z"),
        ("æ", "ae"),
        ("œ", "oe"),
    ];
    if c.is_ascii() {
        return None;
    }
    if c == 'ß' {
        return Some("ss");
    }
    TABLE
        .iter()
        .find(|(from, _)| from.contains(c))
        .map(|(_, to)| *to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::subtask::Subtask;
    use uuid::Uuid;

    fn task(title: &str, note: &str, steps: &[&str], done: bool) -> Task {
        Task {
            id: TaskId(Uuid::now_v7()),
            title: title.into(),
            created_at: 0,
            completed_at: done.then_some(1),
            progress: Default::default(),
            note: note.into(),
            due: None,
            urgent: false,
            important: false,
            group: None,
            position: 0,
            subtasks: steps
                .iter()
                .map(|s| Subtask {
                    id: TaskId(Uuid::now_v7()),
                    title: (*s).into(),
                    completed_at: None,
                })
                .collect(),
            recurrence: None,
        }
    }

    fn marked<'a>(text: &'a str, marks: &[Range<usize>]) -> Vec<&'a str> {
        marks.iter().map(|m| &text[m.clone()]).collect()
    }

    #[test]
    fn ignores_case_and_accents_both_ways() {
        let tasks = [task("Estudiar CÁLCULO", "", &[], false)];
        for query in ["calculo", "CALCULO", "cálculo", "cÁlCuLo"] {
            let hits = search(&tasks, query);
            assert_eq!(hits.len(), 1, "{query}");
            assert_eq!(marked(&tasks[0].title, &hits[0].title), ["CÁLCULO"]);
        }
        let tasks = [task("calculo", "", &[], false)];
        assert_eq!(search(&tasks, "CÁLCULO").len(), 1);
    }

    #[test]
    fn decomposed_accents_match_and_stay_inside_the_mark() {
        let decomposed = "Estudiar ca\u{301}lculo hoy";
        let tasks = [task(decomposed, "", &[], false)];
        let hits = search(&tasks, "calculo");
        assert_eq!(marked(decomposed, &hits[0].title), ["ca\u{301}lculo"]);
        // A query that has the accent apart finds the letter with it joined.
        let joined = [task("cálculo", "", &[], false)];
        assert_eq!(search(&joined, "ca\u{301}lculo").len(), 1);
        // A mark that ends in the middle of a letter and its accent is not given.
        let hits = search(&tasks, "ca");
        assert_eq!(marked(decomposed, &hits[0].title), ["ca\u{301}"]);
        for m in &hits[0].title {
            assert!(decomposed.is_char_boundary(m.start) && decomposed.is_char_boundary(m.end));
        }
    }

    #[test]
    fn marks_are_on_boundaries_with_letters_that_change_size() {
        let text = "Straße İstanbul ÑANDÚ 🎉 fin";
        let tasks = [task(text, "", &[], false)];
        for query in ["ss", "nandu", "fin", "e"] {
            for hit in search(&tasks, query) {
                for m in hit.title {
                    assert!(text.is_char_boundary(m.start) && text.is_char_boundary(m.end));
                    assert!(m.start < m.end);
                }
            }
        }
        assert_eq!(marked(text, &search(&tasks, "nandu")[0].title), ["ÑANDÚ"]);
    }

    #[test]
    fn says_where_it_was_found() {
        let tasks = [
            task(
                "Pagar la luz",
                "Revisar si subió por la calefacción.",
                &[],
                false,
            ),
            task(
                "Mudanza",
                "",
                &["Embalar platos", "Llamar al camión"],
                false,
            ),
        ];
        let hits = search(&tasks, "calefaccion");
        assert_eq!(hits.len(), 1);
        assert!(hits[0].title.is_empty());
        let context = hits[0].context.as_ref().unwrap();
        assert_eq!(context.place, Place::Note);
        assert_eq!(marked(&context.snippet, &context.marks), ["calefacción"]);
        let hits = search(&tasks, "camion");
        let context = hits[0].context.as_ref().unwrap();
        assert_eq!(context.place, Place::Subtask);
        assert_eq!(context.snippet, "Llamar al camión");
        assert_eq!(marked(&context.snippet, &context.marks), ["camión"]);
    }

    #[test]
    fn every_word_must_appear_anywhere_in_the_task() {
        let tasks = [
            task("Comprar pan", "en la panadería de la esquina", &[], false),
            task("Comprar leche", "", &[], false),
        ];
        assert_eq!(search(&tasks, "comprar esquina").len(), 1);
        assert_eq!(search(&tasks, "comprar pan").len(), 1);
        assert_eq!(search(&tasks, "pan leche").len(), 0);
        assert_eq!(search(&tasks, "  comprar   ").len(), 2);
        let hits = search(&tasks, "comprar esquina");
        assert_eq!(marked(&tasks[0].title, &hits[0].title), ["Comprar"]);
        assert!(hits[0].context.is_some());
    }

    #[test]
    fn overlapping_words_make_one_mark() {
        let tasks = [task("Calcular cálculo", "", &[], false)];
        let hits = search(&tasks, "cal calc");
        assert_eq!(marked(&tasks[0].title, &hits[0].title), ["Calc", "cálc"]);
    }

    #[test]
    fn empty_queries_find_nothing() {
        let tasks = [task("a", "", &[], false)];
        assert!(search(&tasks, "").is_empty());
        assert!(search(&tasks, "  \t ").is_empty());
        assert!(search(&tasks, "\u{301}").is_empty());
    }

    #[test]
    fn pending_before_completed_and_title_before_the_rest() {
        let tasks = [
            task("Otra", "la nota dice luz", &[], false),
            task("Luz vieja", "", &[], true),
            task("Pagar luz", "", &[], false),
            task("Más", "", &["luz"], false),
            task("Luz de la nota", "luz", &[], true),
        ];
        let order: Vec<&str> = search(&tasks, "luz")
            .iter()
            .map(|hit| {
                tasks
                    .iter()
                    .find(|t| t.id == hit.task)
                    .unwrap()
                    .title
                    .as_str()
            })
            .collect();
        assert_eq!(
            order,
            ["Pagar luz", "Otra", "Más", "Luz vieja", "Luz de la nota"]
        );
    }

    #[test]
    fn a_long_note_gives_a_stretch_around_the_match() {
        let long = format!("{} aguja {}", "paja ".repeat(60), "heno ".repeat(60));
        let tasks = [task("Algo", &long, &[], false)];
        let hits = search(&tasks, "AGUJA");
        let context = hits[0].context.as_ref().unwrap();
        assert!(context.snippet.starts_with('…') && context.snippet.ends_with('…'));
        assert!(context.snippet.chars().count() <= SNIPPET_LEN + 2);
        assert_eq!(marked(&context.snippet, &context.marks), ["aguja"]);
        // A note that fits is whole, with its lines as spaces.
        let tasks = [task("Algo", "uno\ndos aguja\r\ntres", &[], false)];
        let context = search(&tasks, "aguja")[0].context.clone().unwrap();
        assert_eq!(context.snippet, "uno dos aguja  tres");
        assert_eq!(marked(&context.snippet, &context.marks), ["aguja"]);
    }

    #[test]
    fn a_snippet_cut_among_wide_letters_is_valid() {
        let long = format!("{}ñandú{}", "áé🎉".repeat(40), "ü€".repeat(40));
        let tasks = [task("x", &long, &[], false)];
        let context = search(&tasks, "nandu")[0].context.clone().unwrap();
        assert_eq!(marked(&context.snippet, &context.marks), ["ñandú"]);
    }

    /// 5.000 tasks with notes. The limit is for the build that is used: one with no
    /// optimization, on a busy computer, takes seconds and says nothing of it.
    #[test]
    fn five_thousand_tasks_with_notes_are_searched_in_a_blink() {
        let note = "Revisar los detalles y avisar a quien corresponda, sin olvidar la dirección. ";
        let tasks: Vec<Task> = (0..5000)
            .map(|n| {
                task(
                    &format!("Tarea número {n} de la lista"),
                    &format!("Nota de la tarea {n}: {}", note.repeat(6)),
                    &["Primer paso", "Segundo paso"],
                    n % 7 == 0,
                )
            })
            .collect();
        for (query, expected) in [
            ("tarea", 5000),
            ("t", 5000),
            ("direccion avisar", 5000),
            ("número 4999", 1),
            ("zzz", 0),
        ] {
            let started = std::time::Instant::now();
            let found = search(&tasks, query);
            let took = started.elapsed();
            eprintln!("search {query:?}: {} found in {took:?}", found.len());
            assert_eq!(found.len(), expected, "{query}");
            if !cfg!(debug_assertions) {
                assert!(
                    took < std::time::Duration::from_millis(100),
                    "{query}: {took:?}"
                );
            }
        }
    }
}
