// The editor chrome's strings.
//
// The bundle ships English (the markup and the defaults below) so a host that never calls
// `setComposerLabels` still reads sensibly; each client passes its own translations from the shared
// l10n catalog. The core carries no runtime locale and the editor is one asset shared across
// platforms, so the strings cannot be baked per-language here.
//
// Every field is optional: a missing one keeps the English default. An `<option>`'s *value* is
// never touched: it is the size, family or heading the document is keyed on; only its visible text
// changes, through the label its `data-label` names.

import type { Labels } from "./wire";

export const DEFAULT_LABELS: Labels = {
  placeholder: "Write your message",
  bold: "Bold",
  italic: "Italic",
  underline: "Underline",
  fontSize: "Font size",
  sizeNormal: "Normal",
  sizeSmall: "Small",
  sizeLarge: "Large",
  sizeHuge: "Huge",
  fontFamily: "Font",
  fontDefault: "Default font",
  blockStyle: "Paragraph style",
  blockNormal: "Normal text",
  heading1: "Heading 1",
  heading2: "Heading 2",
  heading3: "Heading 3",
  heading4: "Heading 4",
  heading5: "Heading 5",
  heading6: "Heading 6",
  bulletedList: "Bulleted list",
  numberedList: "Numbered list",
  indent: "Increase indent",
  outdent: "Decrease indent",
  align: "Alignment",
  alignLeft: "Align left",
  alignCentre: "Centre",
  alignRight: "Align right",
  alignJustify: "Justify",
  horizontalRule: "Horizontal line",
  textColour: "Text colour",
  colourAutomatic: "Automatic",
  highlight: "Highlight",
  highlightNone: "No highlight",
  table: "Table",
  insertTable: "Insert table",
  insertRowAbove: "Insert row above",
  insertRowBelow: "Insert row below",
  insertColumnLeft: "Insert column left",
  insertColumnRight: "Insert column right",
  deleteRow: "Delete row",
  deleteColumn: "Delete column",
  deleteTable: "Delete table",
  link: "Link",
  linkText: "Text to display",
  linkAddress: "Address",
  linkApply: "Apply",
  linkRemove: "Remove link",
  moreFormatting: "More formatting",
  lightBackground: "Show messages with a light background",
  darkBackground: "Show messages with a dark background",
};

/// Merges a host's (possibly partial, possibly JSON-encoded) label set over the defaults, dropping
/// anything that is not a non-empty string; a host that sends a null for one key keeps English for
/// it rather than blanking the control.
export function mergeLabels(current: Labels, incoming: unknown): Labels {
  const source: Record<string, unknown> =
    typeof incoming === "string" ? safeParse(incoming) : ((incoming as Record<string, unknown>) ?? {});
  const merged = { ...current };
  for (const key of Object.keys(DEFAULT_LABELS) as (keyof Labels)[]) {
    const value = source[key];
    if (typeof value === "string" && value.length > 0) merged[key] = value;
  }
  return merged;
}

function safeParse(json: string): Record<string, unknown> {
  try {
    const parsed: unknown = JSON.parse(json);
    return parsed && typeof parsed === "object" ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}
