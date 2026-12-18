//! What an account's labels look like to a client (`docs/labels.md`): the name and the colour of
//! each, in both themes, resolved once here so no client works out a colour or a name itself.
//!
//! Two sources, by what the account keeps (`LabelSupport`):
//!
//! - **Kept on the device** (`LabelRename::OnDevice`, `LabelColours::OnDevice`: IMAP and JMAP). The
//!   name and colour this device holds for the label win. With no entry the name is the engine's
//!   (the keyword text: a keyword cannot give back the name it was made from) and the colour is
//!   derived from the label's id over [`PALETTE`], so every device draws it alike.
//! - **Kept by the account** (Gmail, Outlook). The account's colour is honoured as given, not
//!   snapped to the palette. A label with none is neutral: its look has `coloured` false, and a
//!   client may draw it as plain text or a plain chip instead.

use std::collections::BTreeMap;

use engine_core::mail::{Label, LabelColours, LabelRename, LabelSupport};

use crate::color::{self, PALETTE, Rgb, Swatch};

/// What this device holds for one label: the name it shows, and the colour it draws.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalLabel {
    /// The name to show, or `None` for the account's.
    pub name: Option<String>,
    /// A [`PALETTE`] colour, `#rrggbb`, or `None` for the derived one.
    pub colour: Option<String>,
}

/// One label as a client draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelLook {
    /// The label's id in its text form (`keyword:x`, `mailbox:x`, `category:x`): what a change
    /// is sent with.
    pub id: String,
    /// The name to show, whole: on an account whose labels nest it holds the names above it.
    pub name: String,
    /// Whether the label has a colour of its own. When false the swatches are the neutral grey
    /// ones, and a client may draw the label without a chip.
    pub coloured: bool,
    /// The colour as a picker selects it, `#rrggbb`; `None` when not `coloured`.
    pub colour: Option<String>,
    /// How to draw it in a light theme.
    pub light: Swatch,
    /// How to draw it in a dark theme.
    pub dark: Swatch,
}

/// One colour a picker offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelPaletteEntry {
    /// The colour a change is made with, `#rrggbb`.
    pub colour: String,
    /// How it is drawn in a light theme.
    pub light: Swatch,
    /// How it is drawn in a dark theme.
    pub dark: Swatch,
}

/// The labels of an account as clients draw them, sorted by name as a person reads a list:
/// ignoring case, then by id.
///
/// `local` is what this device holds, by label id text; it is read only where `support` keeps a
/// name or a colour on the device.
#[must_use]
pub fn label_looks(
    labels: &[Label],
    support: &LabelSupport,
    local: &BTreeMap<String, LocalLabel>,
) -> Vec<LabelLook> {
    let mut looks: Vec<LabelLook> = labels
        .iter()
        .map(|label| look_of(label, support, local.get(&label.id.to_string())))
        .collect();
    looks.sort_by_cached_key(|look| (look.name.to_lowercase(), look.id.clone()));
    looks
}

/// The colours a picker offers on an account: the ones its list takes, or [`PALETTE`] where the
/// device keeps the colour.
#[must_use]
pub fn label_palette(support: &LabelSupport) -> Vec<LabelPaletteEntry> {
    match &support.colours {
        LabelColours::OnDevice => PALETTE
            .iter()
            .map(|hex| {
                let resolved = color::resolve(Some(hex), None, 0);
                LabelPaletteEntry {
                    colour: resolved.hex,
                    light: resolved.light,
                    dark: resolved.dark,
                }
            })
            .collect(),
        LabelColours::Palette(colours) => colours
            .iter()
            .map(|colour| {
                let (light, dark) =
                    color::stated_swatches(rgb(colour.background), colour.text.map(rgb));
                LabelPaletteEntry {
                    colour: colour.background.to_string(),
                    light,
                    dark,
                }
            })
            .collect(),
    }
}

pub(crate) fn look_of(
    label: &Label,
    support: &LabelSupport,
    local: Option<&LocalLabel>,
) -> LabelLook {
    let id = label.id.to_string();
    let name = match (
        &support.rename,
        local.and_then(|local| local.name.as_deref()),
    ) {
        (LabelRename::OnDevice, Some(name)) if !name.trim().is_empty() => name.to_owned(),
        _ => label.name.clone(),
    };
    let swatches = match &support.colours {
        LabelColours::OnDevice => {
            let chosen = local.and_then(|local| local.colour.as_deref());
            let resolved = match chosen {
                Some(hex) => color::resolve(Some(hex), None, derived_index(&id)),
                None => color::resolve(None, None, derived_index(&id)),
            };
            Some((resolved.hex, resolved.light, resolved.dark))
        }
        LabelColours::Palette(_) => label.colour.as_ref().map(|colour| {
            let (light, dark) =
                color::stated_swatches(rgb(colour.background), colour.text.map(rgb));
            (colour.background.to_string(), light, dark)
        }),
    };
    let (coloured, colour, light, dark) = if let Some((hex, light, dark)) = swatches {
        (true, Some(hex), light, dark)
    } else {
        let (light, dark) = color::neutral_swatches();
        (false, None, light, dark)
    };
    LabelLook {
        id,
        name,
        coloured,
        colour,
        light,
        dark,
    }
}

/// A [`PALETTE`] slot for `id` that is the same on every device and every run: FNV-1a over the
/// id's text, which a hasher seeded per process would not give.
fn derived_index(id: &str) -> usize {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    usize::try_from(hash % PALETTE.len() as u64).unwrap_or(0)
}

fn rgb(colour: engine_core::mail::Rgb) -> Rgb {
    let [r, g, b] = colour.components();
    Rgb { r, g, b }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
