import { describe, expect, test } from "bun:test";

import { documentBlocks } from "../src/document";
import type { ListValue } from "../src/types";
import { harness } from "./support";

/// A list as the outline a reader sees: each item's words, then its sub-list's outline, if any.
type Outline = (string | Outline)[];

function outline(list: ListValue): Outline {
  return list.items.flatMap((item) => {
    const words = item.content.map((inline) => ("Text" in inline ? inline.Text.text : "")).join("");
    return item.child ? [words, outline(item.child)] : [words];
  });
}

function listOutline(body: string): Outline {
  const blocks = documentBlocks(harness(body).editor);
  expect(blocks).toHaveLength(1);
  const block = blocks[0]!;
  if (!("List" in block)) throw new Error(`expected a list, got ${Object.keys(block)[0]}`);
  return outline(block.List);
}

// A browser draws every one of these as nested bullets, so the user cannot tell them apart; each
// has to reach the sent message as the list they saw.
describe("a sub-list keeps its items whatever markup holds it", () => {
  test("inside the item above it", () => {
    expect(listOutline("<ul><li>Rights:<ul><li>Mail.Read</li><li>User.Read</li></ul></li></ul>")).toEqual([
      "Rights:",
      ["Mail.Read", "User.Read"],
    ]);
  });

  test("directly inside the list, after the item it belongs to", () => {
    // WebKit's own list editing writes this shape, as do Thunderbird and Outlook.
    expect(
      listOutline("<ul><li>Redirect URI:</li><ul><li>a</li></ul><li>Rights:</li><ul><li>b</li><li>c</li></ul><li>d</li></ul>"),
    ).toEqual(["Redirect URI:", ["a"], "Rights:", ["b", "c"], "d"]);
  });

  test("directly inside the list, with no item before it", () => {
    expect(listOutline("<ul><ul><li>a</li></ul><li>b</li></ul>")).toEqual(["", ["a"], "b"]);
  });

  test("beside a sub-list the item already has", () => {
    expect(listOutline("<ul><li>Rights:<ul><li>a</li></ul></li><ul><li>b</li></ul></ul>")).toEqual([
      "Rights:",
      ["a", "b"],
    ]);
  });

  test("wrapped in a line of its own inside the item", () => {
    expect(listOutline("<ul><li><div>Rights:</div><div><ul><li>a</li></ul></div></li></ul>")).toEqual([
      "Rights:",
      ["a"],
    ]);
  });

  test("one of two sub-lists in the same item", () => {
    expect(listOutline("<ul><li>Rights:<ul><li>a</li></ul><ul><li>b</li></ul></li></ul>")).toEqual([
      "Rights:",
      ["a", "b"],
    ]);
  });

  test("two levels down", () => {
    expect(listOutline("<ul><li>a</li><ul><li>b</li><ul><li>c</li></ul></ul></ul>")).toEqual([
      "a",
      ["b", ["c"]],
    ]);
  });
});
