// SPDX-License-Identifier: GPL-3.0-or-later

//! Finding what a person typed in a name: without capitals or accents, every word in any
//! order, and where it was found so it can be marked.

use std::ops::Range;

/// A letter as it is compared: lower case and without its accent. A mark that was written
/// apart from its letter (a decomposed accent) is nothing.
fn fold_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().filter_map(|c| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => Some('a'),
        'é' | 'è' | 'ë' | 'ê' => Some('e'),
        'í' | 'ì' | 'ï' | 'î' => Some('i'),
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => Some('o'),
        'ú' | 'ù' | 'ü' | 'û' => Some('u'),
        'ñ' => Some('n'),
        'ç' => Some('c'),
        '\u{300}'..='\u{36f}' => None,
        _ => Some(c),
    })
}

/// Lower case and without accents, to compare what is written with a name.
pub(crate) fn fold(text: &str) -> String {
    text.chars().flat_map(fold_char).collect()
}

/// Where each of the words of `query` is in `name`, as byte ranges of `name`, in order and
/// joined where they touch; `None` if one of them is not there. Nothing written finds
/// everything, with nothing to mark.
pub(crate) fn find_words(name: &str, query: &str) -> Option<Vec<Range<usize>>> {
    let mut folded = String::new();
    // The bytes of `name` that each byte of `folded` came from.
    let mut origin: Vec<Range<usize>> = Vec::new();
    for (at, c) in name.char_indices() {
        let from = at..at + c.len_utf8();
        for letter in fold_char(c) {
            folded.push(letter);
            origin.extend(std::iter::repeat_n(from.clone(), letter.len_utf8()));
        }
    }
    let mut found: Vec<Range<usize>> = Vec::new();
    for word in fold(query).split_whitespace() {
        let at = folded.find(word)?;
        let end = at + word.len();
        found.push(origin[at].start..origin[end - 1].end);
    }
    found.sort_by_key(|span| span.start);
    let mut joined: Vec<Range<usize>> = Vec::new();
    for span in found {
        match joined.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => joined.push(span),
        }
    }
    Some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(name: &str, query: &str) -> Option<Vec<String>> {
        find_words(name, query)
            .map(|spans| spans.into_iter().map(|s| name[s].to_string()).collect())
    }

    #[test]
    fn capitals_and_accents_do_not_matter_on_either_side() {
        assert_eq!(
            marked("Deshacer la última acción", "ULTIMA"),
            Some(vec!["última".into()])
        );
        assert_eq!(marked("Cocina", "cócina"), Some(vec!["Cocina".into()]));
        assert_eq!(marked("Año", "ano"), Some(vec!["Año".into()]));
        // The accent written apart from its letter.
        assert_eq!(
            marked("Cafe\u{301}", "cafe"),
            Some(vec!["Cafe\u{301}".into()])
        );
        assert_eq!(marked("Café", "cafe\u{301}"), Some(vec!["Café".into()]));
    }

    #[test]
    fn every_word_must_be_there_in_any_order() {
        assert_eq!(
            marked("Hogar › Cocina", "cocina hogar"),
            Some(vec!["Hogar".into(), "Cocina".into()])
        );
        assert_eq!(marked("Hogar › Cocina", "cocina oficina"), None);
        assert_eq!(
            marked("Nueva tarea", "  nu   ta "),
            Some(vec!["Nu".into(), "ta".into()])
        );
    }

    #[test]
    fn marks_that_touch_or_overlap_are_one() {
        assert_eq!(
            marked("Nueva tarea", "nueva tarea"),
            Some(vec!["Nueva tarea".into()])
        );
        assert_eq!(marked("abcdef", "abc cde"), Some(vec!["abcde".into()]));
    }

    #[test]
    fn nothing_written_finds_everything_with_nothing_to_mark() {
        assert_eq!(find_words("Nueva tarea", ""), Some(vec![]));
        assert_eq!(find_words("Nueva tarea", "   "), Some(vec![]));
    }

    #[test]
    fn the_marks_are_bytes_of_the_original_with_accents_and_emoji() {
        let name = "Ir a 🎉 Mañana";
        let spans = find_words(name, "manana").unwrap();
        assert_eq!(&name[spans[0].clone()], "Mañana");
    }
}
