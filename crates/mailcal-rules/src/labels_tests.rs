use std::collections::BTreeMap;

use engine_core::mail::{
    Label, LabelAxis, LabelColour, LabelId, LabelRename, LabelSupport, Rgb as EngineRgb,
};

use super::*;
use crate::color::{PALETTE, contrast};

fn keyword(text: &str) -> LabelId {
    format!("keyword:{text}").parse().unwrap()
}

fn category(text: &str) -> LabelId {
    format!("category:{text}").parse().unwrap()
}

fn rgb(hex: &str) -> Rgb {
    let value = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    Rgb {
        r: value(1),
        g: value(3),
        b: value(5),
    }
}

fn assert_legible(swatch: &Swatch) {
    assert!(
        contrast(rgb(&swatch.background), rgb(&swatch.text)) >= 4.5,
        "{swatch:?}"
    );
}

fn presets() -> Vec<LabelColour> {
    vec![
        LabelColour::new(EngineRgb::new(0xe7, 0x4c, 0x3c)),
        LabelColour::new(EngineRgb::new(0xf5, 0xe6, 0x6b)),
    ]
}

fn outlook() -> LabelSupport {
    LabelSupport::listed(LabelAxis::Category, LabelRename::Retag, presets())
}

#[test]
fn a_device_kept_label_with_no_entry_shows_the_engines_name_and_a_derived_colour() {
    let labels = [Label::new(keyword("receipts"), "receipts")];
    let looks = label_looks(&labels, &LabelSupport::keywords(), &BTreeMap::new());

    assert_eq!(looks[0].id, "keyword:receipts");
    assert_eq!(looks[0].name, "receipts");
    assert!(looks[0].coloured);
    let colour = looks[0].colour.clone().unwrap();
    assert!(PALETTE.contains(&colour.as_str()), "{colour}");
}

#[test]
fn the_derived_colour_is_fixed_by_the_id_alone() {
    let a = [Label::new(keyword("receipts"), "receipts")];
    let b = [
        Label::new(keyword("travel"), "travel"),
        Label::new(keyword("receipts"), "receipts"),
    ];
    let support = LabelSupport::keywords();
    let first = label_looks(&a, &support, &BTreeMap::new());
    let second = label_looks(&b, &support, &BTreeMap::new());
    let again = second.iter().find(|look| look.id == "keyword:receipts");
    assert_eq!(Some(&first[0]), again);
    // Pinned, so a change of the hash shows: every device must agree across versions.
    assert_eq!(derived_index("keyword:receipts"), 9);
    assert_eq!(first[0].colour.as_deref(), Some(PALETTE[9]));
}

#[test]
fn derived_colours_spread_over_the_palette() {
    let used: std::collections::BTreeSet<usize> = (0..60)
        .map(|n| derived_index(&format!("keyword:label{n}")))
        .collect();
    assert!(used.len() >= 6, "{used:?}");
}

#[test]
fn the_name_and_colour_this_device_holds_win_on_a_device_kept_account() {
    let labels = [Label::new(keyword("receipts"), "receipts")];
    let local = BTreeMap::from([(
        "keyword:receipts".to_owned(),
        LocalLabel {
            name: Some("Receipts 2026".to_owned()),
            colour: Some(PALETTE[7].to_owned()),
        },
    )]);
    let looks = label_looks(&labels, &LabelSupport::keywords(), &local);
    assert_eq!(looks[0].name, "Receipts 2026");
    assert_eq!(looks[0].colour.as_deref(), Some(PALETTE[7]));
}

#[test]
fn a_blank_local_name_falls_back_to_the_engines() {
    let labels = [Label::new(keyword("a"), "a")];
    let local = BTreeMap::from([(
        "keyword:a".to_owned(),
        LocalLabel {
            name: Some("  ".to_owned()),
            colour: None,
        },
    )]);
    assert_eq!(
        label_looks(&labels, &LabelSupport::keywords(), &local)[0].name,
        "a"
    );
}

#[test]
fn what_the_device_holds_is_ignored_where_the_account_keeps_it() {
    let label = Label::new(category("Work"), "Work")
        .with_colour(Some(LabelColour::new(EngineRgb::new(0xe7, 0x4c, 0x3c))));
    let local = BTreeMap::from([(
        "category:Work".to_owned(),
        LocalLabel {
            name: Some("Elsewhere".to_owned()),
            colour: Some(PALETTE[0].to_owned()),
        },
    )]);
    let looks = label_looks(&[label], &outlook(), &local);
    assert_eq!(looks[0].name, "Work");
    assert_eq!(looks[0].colour.as_deref(), Some("#e74c3c"));
}

#[test]
fn an_account_colour_is_honoured_as_given_with_a_legible_dark_variant() {
    let pale = EngineRgb::new(0xf5, 0xe6, 0x6b);
    let label = Label::new(category("Soon"), "Soon").with_colour(Some(LabelColour::new(pale)));
    let looks = label_looks(&[label], &outlook(), &BTreeMap::new());

    assert_eq!(looks[0].light.background, "#f5e66b");
    assert_ne!(looks[0].dark.background, looks[0].light.background);
    assert_legible(&looks[0].light);
    assert_legible(&looks[0].dark);
}

#[test]
fn the_accounts_text_colour_is_used_where_it_is_legible_and_not_where_it_is_not() {
    let background = EngineRgb::new(0x16, 0xa7, 0x66);
    let white = EngineRgb::new(0xff, 0xff, 0xff);
    let near = EngineRgb::new(0x20, 0xb0, 0x70);
    let support = outlook();
    let legible = Label::new(category("a"), "a").with_colour(Some(
        LabelColour::new(EngineRgb::new(0x04, 0x4d, 0x2c)).with_text(white),
    ));
    let clashing = Label::new(category("b"), "b")
        .with_colour(Some(LabelColour::new(background).with_text(near)));
    let looks = label_looks(&[legible, clashing], &support, &BTreeMap::new());
    assert_eq!(looks[0].light.text, "#ffffff");
    assert_legible(&looks[1].light);
    assert_ne!(looks[1].light.text, "#20b070");
}

#[test]
fn a_label_without_a_colour_is_neutral() {
    let looks = label_looks(
        &[Label::new(category("Plain"), "Plain")],
        &outlook(),
        &BTreeMap::new(),
    );
    assert!(!looks[0].coloured);
    assert_eq!(looks[0].colour, None);
    assert_legible(&looks[0].light);
    assert_legible(&looks[0].dark);
}

#[test]
fn labels_sort_by_name_ignoring_case() {
    let labels = [
        Label::new(category("work"), "work"),
        Label::new(category("Banking"), "Banking"),
        Label::new(category("alpha"), "alpha"),
        Label::new(category("Zeta"), "Zeta"),
    ];
    let names: Vec<_> = label_looks(&labels, &outlook(), &BTreeMap::new())
        .into_iter()
        .map(|look| look.name)
        .collect();
    assert_eq!(names, ["alpha", "Banking", "work", "Zeta"]);
}

#[test]
fn the_sort_follows_the_local_name() {
    let labels = [Label::new(keyword("a"), "a"), Label::new(keyword("b"), "b")];
    let local = BTreeMap::from([(
        "keyword:a".to_owned(),
        LocalLabel {
            name: Some("Zebra".to_owned()),
            colour: None,
        },
    )]);
    let names: Vec<_> = label_looks(&labels, &LabelSupport::keywords(), &local)
        .into_iter()
        .map(|look| look.name)
        .collect();
    assert_eq!(names, ["b", "Zebra"]);
}

#[test]
fn the_picker_offers_the_palette_on_a_device_kept_account_and_the_accounts_own_elsewhere() {
    let device = label_palette(&LabelSupport::keywords());
    assert_eq!(device.len(), PALETTE.len());
    assert_eq!(device[0].colour, PALETTE[0]);

    let account = label_palette(&outlook());
    let colours: Vec<_> = account.iter().map(|entry| entry.colour.as_str()).collect();
    assert_eq!(colours, ["#e74c3c", "#f5e66b"]);
    for entry in device.iter().chain(&account) {
        assert_legible(&entry.light);
        assert_legible(&entry.dark);
    }
}
