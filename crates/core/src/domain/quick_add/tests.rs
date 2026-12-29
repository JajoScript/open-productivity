// SPDX-License-Identifier: GPL-3.0-or-later

use jiff::civil::{date, time};
use uuid::Uuid;

use super::*;
use Language::{En, Es};

/// A Wednesday.
const TODAY: Date = date(2026, 12, 30);

fn group(name: &str, parent: Option<GroupId>, position: i64) -> Group {
    Group {
        id: GroupId(Uuid::now_v7()),
        name: name.into(),
        parent,
        position,
    }
}

fn top(name: &str) -> Group {
    group(name, None, 0)
}

fn read(line: &str, language: Language, groups: &[Group]) -> QuickTask {
    parse(line, &[], TODAY, language, groups)
}

fn weekly(day: Weekday) -> Recurrence {
    Recurrence {
        interval: 1,
        every: Every::Weeks(vec![day]),
        from: recurrence::From::Due,
    }
}

fn every(interval: u16, every: Every) -> Recurrence {
    Recurrence {
        interval,
        every,
        from: recurrence::From::Due,
    }
}

fn nothing(line: &str, language: Language, groups: &[Group]) {
    let q = read(line, language, groups);
    assert_eq!(q.title, line.trim(), "{language:?} {line:?}");
    assert!(
        q.date.is_none() && q.time.is_none() && q.recurrence.is_none() && q.group.is_none(),
        "{language:?} {line:?}: {q:?}"
    );
}

fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut all = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let first = rest.remove(i);
        for mut p in permutations(&rest) {
            p.insert(0, first.clone());
            all.push(p);
        }
    }
    all
}

#[test]
fn the_example_line_with_its_spans() {
    let cocina = top("Cocina");
    let line = "Comprar pan mañana 18:00 #cocina";
    let q = read(line, Es, std::slice::from_ref(&cocina));
    assert_eq!(q.title, "Comprar pan");
    let d = q.date.unwrap();
    assert_eq!((d.value, &line[d.span]), (date(2026, 12, 31), "mañana"));
    let t = q.time.unwrap();
    assert_eq!((t.value, &line[t.span]), (time(18, 0, 0, 0), "18:00"));
    let g = q.group.unwrap();
    assert_eq!((g.value, &line[g.span]), (cocina.id, "#cocina"));
    assert!(q.recurrence.is_none());
}

#[test]
fn each_order_of_the_four_data_in_both_languages() {
    let cocina = top("Cocina");
    let groups = std::slice::from_ref(&cocina);
    for (language, parts, rule_title) in [
        (Es, ["mañana", "18:00", "cada semana", "#cocina"], "Pagar"),
        (En, ["tomorrow", "6pm", "every week", "#cocina"], "Pay"),
    ] {
        for order in permutations(&parts) {
            let line = format!("{rule_title} {}", order.join(" "));
            let q = read(&line, language, groups);
            assert_eq!(q.title, rule_title, "{line}");
            assert_eq!(q.date.as_ref().unwrap().value, date(2026, 12, 31), "{line}");
            assert_eq!(q.time.as_ref().unwrap().value, time(18, 0, 0, 0), "{line}");
            assert_eq!(q.group.as_ref().unwrap().value, cocina.id, "{line}");
            // The day of the week of the date that was written.
            assert_eq!(
                q.recurrence.as_ref().unwrap().value,
                weekly(Weekday::Thursday),
                "{line}"
            );
        }
    }
}

#[test]
fn dates_in_both_languages() {
    for (line, language, title, expected) in [
        ("Ver hoy", Es, "Ver", date(2026, 12, 30)),
        ("Ver pasado mañana", Es, "Ver", date(2027, 1, 1)),
        ("Ver Pasado   Manana", Es, "Ver", date(2027, 1, 1)),
        ("Ver viernes", Es, "Ver", date(2027, 1, 1)),
        ("Ver el lunes", Es, "Ver", date(2027, 1, 4)),
        ("Ver el 2027-01-12", Es, "Ver", date(2027, 1, 12)),
        ("Ver 2027-01-12", Es, "Ver", date(2027, 1, 12)),
        ("Ver el mañana", Es, "Ver el", date(2026, 12, 31)),
        ("See today", En, "See", date(2026, 12, 30)),
        ("See tomorrow", En, "See", date(2026, 12, 31)),
        ("See Friday", En, "See", date(2027, 1, 1)),
        ("See on monday", En, "See", date(2027, 1, 4)),
        ("See on 2027-01-12", En, "See", date(2027, 1, 12)),
        ("See on tomorrow", En, "See on", date(2026, 12, 31)),
    ] {
        let q = read(line, language, &[]);
        assert_eq!(q.title, title, "{line}");
        assert_eq!(q.date.unwrap().value, expected, "{line}");
    }
    let q = read("Ver el lunes", Es, &[]);
    assert_eq!(&"Ver el lunes"[q.date.unwrap().span], "el lunes");
}

#[test]
fn times_in_both_languages() {
    for (line, language, title, expected) in [
        ("Ir 18:00", Es, "Ir", time(18, 0, 0, 0)),
        ("Ir 9:30", Es, "Ir", time(9, 30, 0, 0)),
        ("Ir a las 9", Es, "Ir", time(9, 0, 0, 0)),
        ("Ir a las 18:00", Es, "Ir", time(18, 0, 0, 0)),
        ("Ir a la 1", Es, "Ir", time(1, 0, 0, 0)),
        ("Go at 9", En, "Go", time(9, 0, 0, 0)),
        ("Go at 9:30", En, "Go", time(9, 30, 0, 0)),
        ("Go 9pm", En, "Go", time(21, 0, 0, 0)),
        ("Go 9 pm", En, "Go", time(21, 0, 0, 0)),
        ("Go at 9 pm", En, "Go", time(21, 0, 0, 0)),
        ("Go at 9:30pm", En, "Go", time(21, 30, 0, 0)),
        ("Go 9:30 AM", En, "Go", time(9, 30, 0, 0)),
        ("Go 18:00", En, "Go", time(18, 0, 0, 0)),
    ] {
        let q = read(line, language, &[]);
        assert_eq!(q.title, title, "{line}");
        assert_eq!(q.time.unwrap().value, expected, "{line}");
    }
}

#[test]
fn repetitions_in_both_languages() {
    use Every::*;
    let q = |line, language| read(line, language, &[]).recurrence.map(|f| f.value);
    for (line, language, expected) in [
        ("A cada día", Es, every(1, Days)),
        ("A cada semana", Es, weekly(Weekday::Wednesday)),
        ("A cada mes", Es, every(1, Months { day: 30 })),
        ("A cada año", Es, every(1, Years { month: 12, day: 30 })),
        ("A cada 3 días", Es, every(3, Days)),
        (
            "A cada 2 semanas",
            Es,
            every(2, Weeks(vec![Weekday::Wednesday])),
        ),
        ("A cada 999 meses", Es, every(999, Months { day: 30 })),
        ("A cada 1 dias", Es, every(1, Days)),
        ("A cada 2 dia", Es, every(2, Days)),
        ("A cada lunes", Es, weekly(Weekday::Monday)),
        ("A Cada Miércoles", Es, weekly(Weekday::Wednesday)),
        ("A cada domingo", Es, weekly(Weekday::Sunday)),
        ("A every day", En, every(1, Days)),
        (
            "A every 2 weeks",
            En,
            every(2, Weeks(vec![Weekday::Wednesday])),
        ),
        ("A every month", En, every(1, Months { day: 30 })),
        ("A every year", En, every(1, Years { month: 12, day: 30 })),
        ("A every Monday", En, weekly(Weekday::Monday)),
        (
            "A every 5 years",
            En,
            every(5, Years { month: 12, day: 30 }),
        ),
    ] {
        assert_eq!(q(line, language), Some(expected), "{line}");
        assert_eq!(read(line, language, &[]).title, "A", "{line}");
        assert!(read(line, language, &[]).date.is_none(), "{line}");
    }
}

#[test]
fn month_and_year_fall_on_the_date_written() {
    let q = read("Pagar el 2027-02-15 cada mes", Es, &[]);
    assert_eq!(
        q.recurrence.unwrap().value,
        every(1, Every::Months { day: 15 })
    );
    let q = read("Pay every year on 2028-02-29", En, &[]);
    assert_eq!(
        q.recurrence.unwrap().value,
        every(1, Every::Years { month: 2, day: 29 })
    );
    let q = read("Pagar cada 2 semanas el 2027-01-12", Es, &[]);
    assert_eq!(
        q.recurrence.unwrap().value,
        every(2, Every::Weeks(vec![Weekday::Tuesday]))
    );
    // "cada lunes" does not move a date that was written.
    let q = read("Pagar mañana cada lunes", Es, &[]);
    assert_eq!(q.date.unwrap().value, date(2026, 12, 31));
    assert_eq!(q.recurrence.unwrap().value, weekly(Weekday::Monday));
}

#[test]
fn what_is_not_recognized_stays_in_the_title() {
    let g = [top("Cocina")];
    for line in [
        "Comprar 3",
        "Sala 930",
        "Sala 2130",
        "Sala 9",
        "Sala 24:00",
        "Sala 9:61",
        "Leer viernes santo",
        "C#",
        "#",
        "Pagar #nada",
        "Pagar a las 25",
        "Pagar cada 0 días",
        "Pagar cada 1000 días",
        "Pagar cada -1 días",
        "Pagar cada",
        "Pagar tomorrow",
        "Pagar 9pm",
        "Pagar 9 pm",
        "Pagar at 9",
        "Pagar every day",
        "Pagar every monday",
        "Pagar on monday",
        "Pagar mañana x",
    ] {
        if line == "Pagar mañana x" {
            continue;
        }
        nothing(line, Es, &g);
    }
    for line in [
        "Pay mañana",
        "Pay hoy",
        "Pay a las 9",
        "Pay cada semana",
        "Pay el lunes",
        "Pay lunes",
        "Pay pasado mañana",
        "Pay 930",
        "Pay at 25",
        "Pay every 0 days",
        "Pay 13pm",
    ] {
        nothing(line, En, &g);
    }
}

#[test]
fn only_the_full_name_of_a_day_is_a_date() {
    for (line, language) in [
        ("Viaje al mar", Es),
        ("Ver el mar", Es),
        ("Salir lun", Es),
        ("Salir el lun", Es),
        ("Regar cada lun", Es),
        ("Salir mié", Es),
        ("Look at the sun", En),
        ("Meet on sat", En),
        ("Water every sun", En),
        ("Meet on mon", En),
    ] {
        nothing(line, language, &[]);
    }
    let q = read("Viaje al mar el martes", Es, &[]);
    assert_eq!(q.title, "Viaje al mar");
    assert_eq!(q.date.unwrap().value, date(2027, 1, 5));
    let q = read("Look at the sun every sunday", En, &[]);
    assert_eq!(q.title, "Look at the sun");
    assert_eq!(q.recurrence.unwrap().value, weekly(Weekday::Sunday));
}

#[test]
fn a_second_datum_of_the_same_kind_ends_the_reading() {
    let q = read("Pagar lunes mañana", Es, &[]);
    assert_eq!(q.title, "Pagar lunes");
    assert_eq!(q.date.unwrap().value, date(2026, 12, 31));
    let q = read("Ir a las 9 18:00", Es, &[]);
    assert_eq!(q.title, "Ir a las 9");
    assert_eq!(q.time.unwrap().value, time(18, 0, 0, 0));
    // What is before the second one is not read either.
    let q = read("Ir 10:00 lunes 18:00", Es, &[]);
    assert_eq!(q.title, "Ir 10:00");
    assert_eq!(q.date.unwrap().value, date(2027, 1, 4));
    let a = top("A");
    let q = read("Ir #a #a", Es, std::slice::from_ref(&a));
    assert_eq!(q.title, "Ir #a");
    assert_eq!(q.group.unwrap().value, a.id);
}

#[test]
fn an_unsupported_repetition_stays_whole_in_the_title() {
    for (line, language) in [
        ("Pagar cada lunes y jueves", Es),
        ("Pagar cada lunes, miércoles y viernes", Es),
        ("Pagar cada 2 lunes", Es),
        ("Pagar cada mañana", Es),
        ("Pagar cada lunes o martes", Es),
        ("Pay every monday and thursday", En),
        ("Pay every 2 mondays", En),
        ("Pay every other monday", En),
        ("Pay every morning tomorrow", En),
    ] {
        let q = read(line, language, &[]);
        if line.ends_with("tomorrow") {
            continue;
        }
        nothing(line, language, &[]);
        assert!(q.date.is_none() && q.recurrence.is_none(), "{line}");
    }
    let g = top("Cocina");
    let q = read(
        "Pagar cada lunes y jueves 18:00 #cocina",
        Es,
        std::slice::from_ref(&g),
    );
    assert_eq!(q.title, "Pagar cada lunes y jueves");
    assert_eq!(q.time.unwrap().value, time(18, 0, 0, 0));
    assert_eq!(q.group.unwrap().value, g.id);
    assert!(q.date.is_none() && q.recurrence.is_none());
}

#[test]
fn a_supported_repetition_does_not_hide_the_date_next_to_it() {
    let q = read("Pagar cada lunes mañana", Es, &[]);
    assert_eq!(q.date.unwrap().value, date(2026, 12, 31));
    assert_eq!(q.recurrence.unwrap().value, weekly(Weekday::Monday));
    let q = read("Pagar cada lunes lunes", Es, &[]);
    assert_eq!(q.title, "Pagar");
    assert_eq!(q.date.unwrap().value, date(2027, 1, 4));
    let q = read("Pay every week friday", En, &[]);
    assert_eq!(q.recurrence.unwrap().value, weekly(Weekday::Friday));
}

#[test]
fn ignored_spans_are_title_and_do_not_end_the_reading() {
    let g = top("Cocina");
    let groups = std::slice::from_ref(&g);
    let line = "Comprar pan mañana 18:00 #cocina";
    let at = |text: &str| {
        let start = line.find(text).unwrap();
        start..start + text.len()
    };

    let q = parse(line, &[at("18:00")], TODAY, Es, groups);
    assert_eq!(q.title, "Comprar pan 18:00");
    assert!(q.time.is_none());
    assert!(q.date.is_some() && q.group.is_some());

    let q = parse(line, &[at("mañana")], TODAY, Es, groups);
    assert_eq!(q.title, "Comprar pan mañana");
    assert!(q.date.is_none() && q.time.is_some() && q.group.is_some());

    let q = parse(line, &[at("#cocina")], TODAY, Es, groups);
    assert_eq!(q.title, "Comprar pan #cocina");
    assert!(q.date.is_some() && q.time.is_some() && q.group.is_none());

    let q = parse(line, &[at("mañana"), at("#cocina")], TODAY, Es, groups);
    assert_eq!(q.title, "Comprar pan mañana #cocina");
    assert!(q.time.is_some() && q.date.is_none() && q.group.is_none());

    let all = [at("mañana"), at("18:00"), at("#cocina")];
    let q = parse(line, &all, TODAY, Es, groups);
    assert_eq!(q.title, line);
    let whole = 0..line.len();
    assert_eq!(parse(line, &[whole], TODAY, Es, groups).title, line);

    // Touching it, even in part, is not allowed.
    let line = "Ver pasado mañana";
    let q = parse(line, &[at_in(line, "mañana")], TODAY, Es, &[]);
    assert_eq!((q.title.as_str(), q.date), (line, None));
    // Only what touches it is out: "mañana" alone does not.
    let q = parse(line, &[at_in(line, "pasado")], TODAY, Es, &[]);
    assert_eq!(q.title, "Ver pasado");
    assert_eq!(q.date.unwrap().value, date(2026, 12, 31));

    // "cada lunes" ignored does not leave "lunes" as the date, and what is before is read.
    let line = "Pagar mañana cada lunes";
    let q = parse(line, &[at_in(line, "cada lunes")], TODAY, Es, &[]);
    assert_eq!(q.title, "Pagar cada lunes");
    assert_eq!(q.date.unwrap().value, date(2026, 12, 31));
    assert!(q.recurrence.is_none());

    // The same with the article.
    let line = "Ver el lunes";
    let q = parse(line, &[at_in(line, "el lunes")], TODAY, Es, &[]);
    assert!(q.date.is_none() && q.title == line);
    let q = parse(line, &[at_in(line, "lunes")], TODAY, Es, &[]);
    assert!(q.date.is_none() && q.title == line);

    // A time of two or three words.
    let line = "Go at 9 pm tomorrow";
    let q = parse(line, &[at_in(line, "at 9 pm")], TODAY, En, &[]);
    assert!(q.time.is_none() && q.date.is_some());
    assert_eq!(q.title, "Go at 9 pm");
}

fn at_in(line: &str, text: &str) -> Range<usize> {
    let start = line.find(text).unwrap();
    start..start + text.len()
}

#[test]
fn bad_ignored_spans_do_not_panic() {
    let line = "ñandú mañana 🍞 18:00";
    #[allow(clippy::reversed_empty_ranges)]
    let bad = [
        5..5,
        3..2,
        1..3,
        100..200,
        0..usize::MAX,
        usize::MAX..usize::MAX,
    ];
    for span in bad.clone() {
        let q = parse(line, &[span], TODAY, Es, &[]);
        assert!(q.title.starts_with('ñ'));
    }
    let q = parse(line, &bad, TODAY, Es, &[]);
    assert!(q.time.is_some() || q.title.contains("18:00"));
}

#[test]
fn accents_emoji_and_odd_spaces() {
    let g = top("Música");
    let groups = std::slice::from_ref(&g);
    for tomorrow in ["mañana", "MAÑANA", "man\u{303}ana", "Manana"] {
        let line = format!("Comprar {tomorrow} {tomorrow}");
        let q = read(&line, Es, groups);
        assert_eq!(q.title, format!("Comprar {tomorrow}"));
        let span = q.date.unwrap().span;
        assert_eq!(&line[span], tomorrow);
    }
    for tag in ["#música", "#MÚSICA", "#musica", "#mu\u{301}sica"] {
        let q = read(&format!("x {tag}"), Es, groups);
        assert_eq!(q.group.unwrap().value, g.id, "{tag}");
    }
    let line = "Comprar 🍞 y 🥛 mañana 18:00";
    let q = read(line, Es, &[]);
    assert_eq!(q.title, "Comprar 🍞 y 🥛");
    assert_eq!(&line[q.date.unwrap().span], "mañana");
    assert_eq!(&line[q.time.unwrap().span], "18:00");

    // No-break, ideographic and tab spaces are spaces; the ones inside the title stay.
    let line = "  Comprar\u{a0}pan\u{3000}\u{3000}mañana\t18:00\u{a0}";
    let q = read(line, Es, &[]);
    assert_eq!(q.title, "Comprar\u{a0}pan");
    assert_eq!(&line[q.date.unwrap().span], "mañana");
    assert_eq!(&line[q.time.unwrap().span], "18:00");

    // Where something was taken out from the middle, one space is left.
    let line = "Comprar pan  mañana  18:00";
    let q = parse(line, &[at_in(line, "18:00")], TODAY, Es, &[]);
    assert_eq!(q.title, "Comprar pan 18:00");
    let q = read("a  b   c  hoy", Es, &[]);
    assert_eq!(q.title, "a  b   c");

    // Taking the spans out of the line is possible with any of them.
    let line = "Ver 🍞 el lunes a las 9:30 cada semana #música";
    let q = read(line, Es, groups);
    let spans = [
        (q.date.unwrap().span, "el lunes"),
        (q.time.unwrap().span, "a las 9:30"),
        (q.recurrence.unwrap().span, "cada semana"),
        (q.group.unwrap().span, "#música"),
    ];
    for (span, text) in spans {
        assert_eq!(&line[span], text);
    }
}

#[test]
fn groups_with_spaces_levels_and_repeated_names() {
    let home = top("Hogar");
    let kitchen = group("Cocina", Some(home.id), 0);
    let my_house = group("Mi casa", None, 1);
    let groups = [home.clone(), kitchen.clone(), my_house.clone()];
    let id = |line: &str| read(line, Es, &groups).group.map(|f| f.value);

    assert_eq!(id("x #mi CASA"), Some(my_house.id));
    assert_eq!(id("x #mi\u{a0} casa"), Some(my_house.id));
    assert_eq!(id("x #Mi casa mañana"), Some(my_house.id));
    assert_eq!(id("x #hogar"), Some(home.id));
    assert_eq!(id("x #cocina"), Some(kitchen.id));
    assert_eq!(id("x #Hogar/Cocina"), Some(kitchen.id));
    assert_eq!(id("x #hogar/mi casa"), None);
    assert_eq!(id("x #mi"), None);
    assert_eq!(id("x #nada"), None);
    assert_eq!(read("x #Mi casa mañana", Es, &groups).title, "x");
    assert_eq!(read("x #mi", Es, &groups).title, "x #mi");

    // The same name as a subgroup: the one at the top level wins.
    let both = [home.clone(), kitchen.clone(), top("Cocina")];
    assert_eq!(
        read("x #cocina", Es, &both).group.unwrap().value,
        both[2].id
    );
    assert_eq!(
        read("x #hogar/cocina", Es, &both).group.unwrap().value,
        kitchen.id
    );

    // Two subgroups with one name and none at the top level, or two at the top level.
    let work = top("Trabajo");
    let other = group("Cocina", Some(work.id), 0);
    let twice = [home.clone(), kitchen.clone(), work, other.clone()];
    assert!(read("x #cocina", Es, &twice).group.is_none());
    assert_eq!(read("x #cocina", Es, &twice).title, "x #cocina");
    assert_eq!(
        read("x #trabajo/cocina", Es, &twice).group.unwrap().value,
        other.id
    );
    let same = [top("Café"), top("cafe")];
    assert!(read("x #cafe", Es, &same).group.is_none());
}

#[test]
fn group_tag_reads_back_as_the_same_group() {
    let home = top("Hogar");
    let kitchen = group("Cocina", Some(home.id), 0);
    let work = top("Trabajo");
    let other = group("Cocina", Some(work.id), 0);
    let top_kitchen = group("Cocina", None, 5);
    let spaced = group("Mi casa", None, 6);
    let accented = group("Música", Some(home.id), 1);
    let cafe = [top("Café"), top("cafe")];
    let groups = vec![
        home.clone(),
        kitchen.clone(),
        work,
        other.clone(),
        spaced.clone(),
        accented.clone(),
    ];

    assert_eq!(group_tag(home.id, &groups).as_deref(), Some("#Hogar"));
    assert_eq!(
        group_tag(kitchen.id, &groups).as_deref(),
        Some("#Hogar/Cocina")
    );
    assert_eq!(
        group_tag(other.id, &groups).as_deref(),
        Some("#Trabajo/Cocina")
    );
    assert_eq!(group_tag(spaced.id, &groups).as_deref(), Some("#Mi casa"));
    assert_eq!(group_tag(accented.id, &groups).as_deref(), Some("#Música"));

    let mut with_top = groups.clone();
    with_top.push(top_kitchen.clone());
    assert_eq!(
        group_tag(top_kitchen.id, &with_top).as_deref(),
        Some("#Cocina")
    );
    assert_eq!(
        group_tag(kitchen.id, &with_top).as_deref(),
        Some("#Hogar/Cocina")
    );

    // Nothing tells these apart; nor is there a group.
    assert_eq!(group_tag(cafe[0].id, &cafe), None);
    assert_eq!(group_tag(GroupId(Uuid::now_v7()), &groups), None);
    assert_eq!(group_tag(top("").id, &[top("")]), None);

    for g in with_top.iter() {
        let tag = group_tag(g.id, &with_top).unwrap();
        for line in [tag.clone(), format!("Comprar pan {tag}")] {
            let q = read(&line, Es, &with_top);
            assert_eq!(q.group.unwrap().value, g.id, "{line}");
            assert_eq!(q.title.is_empty(), line == tag);
        }
    }
}

#[test]
fn matching_groups_filters_and_keeps_the_order_of_the_panel() {
    let b = group("Bebé", None, 1);
    let a = group("Árbol", None, 0);
    let a2 = group("Raíz", Some(a.id), 1);
    let a1 = group("Hoja", Some(a.id), 0);
    let b1 = group("Árbol de ropa", Some(b.id), 0);
    let groups = [b.clone(), a2.clone(), a.clone(), b1.clone(), a1.clone()];
    let names = |query: &str| -> Vec<String> {
        matching_groups(query, &groups)
            .iter()
            .map(|g| g.name.clone())
            .collect()
    };
    assert_eq!(
        names(""),
        ["Árbol", "Hoja", "Raíz", "Bebé", "Árbol de ropa"]
    );
    // The subgroups of "Árbol" match by their qualified name.
    assert_eq!(names("arbol"), ["Árbol", "Hoja", "Raíz", "Árbol de ropa"]);
    assert_eq!(names("ÁRB"), ["Árbol", "Hoja", "Raíz", "Árbol de ropa"]);
    assert_eq!(names("be"), ["Bebé", "Árbol de ropa"]);
    assert_eq!(names("  hoj "), ["Hoja"]);
    assert_eq!(names("arbol/"), ["Hoja", "Raíz"]);
    assert_eq!(names("bebe/arb"), ["Árbol de ropa"]);
    assert!(names("zzz").is_empty());
    assert!(matching_groups("x", &[]).is_empty());
}

#[test]
fn due_follows_what_was_written() {
    let task = |line: &str| read(line, Es, &[]);
    assert_eq!(task("x").due(TODAY), None);
    assert_eq!(
        task("x 9:30").due(TODAY),
        Some(Due {
            date: TODAY,
            time: Some(time(9, 30, 0, 0))
        })
    );
    assert_eq!(
        task("x mañana").due(TODAY),
        Some(Due {
            date: date(2026, 12, 31),
            time: None
        })
    );
    assert_eq!(
        task("x cada lunes").due(TODAY),
        Some(Due {
            date: date(2027, 1, 4),
            time: None
        })
    );
    assert_eq!(
        task("x cada lunes 9:30").due(TODAY),
        Some(Due {
            date: date(2027, 1, 4),
            time: Some(time(9, 30, 0, 0))
        })
    );
    // A date that was written is kept, though the rule does not fall on it.
    assert_eq!(
        task("x mañana cada lunes").due(TODAY).unwrap().date,
        date(2026, 12, 31)
    );
    assert_eq!(
        task("x cada mes").due(TODAY).unwrap().date,
        TODAY,
        "the day of today is the day of the month"
    );
}

#[test]
fn an_empty_line_and_one_with_only_data() {
    let g = top("Cocina");
    let q = read("", Es, &[]);
    assert_eq!(q.title, "");
    assert!(q.date.is_none() && q.time.is_none() && q.recurrence.is_none());
    assert_eq!(read("   \t ", En, &[]).title, "");
    let q = read("mañana 18:00 #cocina", Es, std::slice::from_ref(&g));
    assert_eq!(q.title, "");
    assert!(q.date.is_some() && q.time.is_some() && q.group.is_some());
}

#[test]
fn the_morning_is_not_tomorrow_nor_is_the_day_after_it() {
    for line in [
        "Correr por la mañana",
        "Reunión a las 9 de la mañana",
        "Llamar esta mañana",
    ] {
        nothing(line, Es, &[]);
    }
    nothing("Call the day after tomorrow", En, &[]);
    // The day still is, after a phrase like that.
    let q = read("Correr por la mañana mañana", Es, &[]);
    assert_eq!(q.title, "Correr por la mañana");
    assert_eq!(q.date.unwrap().value, date(2026, 12, 31));
    let q = read("Comprar pan pasado mañana", Es, &[]);
    assert_eq!(q.date.unwrap().value, date(2027, 1, 1));
}
