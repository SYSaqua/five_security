import assert from "node:assert/strict";
import { test } from "node:test";
import de from "../src/locale/de.json" with { type: "json" };
import en from "../src/locale/en.json" with { type: "json" };

test("both languages have the same texts in the same order", () => {
    assert.deepEqual(Object.keys(en), Object.keys(de));
});

test("both languages fill in the same values", () => {
    const Names = (texts: Record<string, string>) => Object.entries(texts).map(([key, text]) => [key, (text.match(/\{\w+\}/g) ?? []).sort()]);

    assert.deepEqual(Names(en), Names(de));
});

test("both languages mark the recommendation with the word findings.vue looks for", () => {
    const Marked = (texts: Record<string, string>, word: string) => Object.keys(texts).filter((key) => texts[key].includes(` ${word}: `));

    assert.ok(Marked(en, "Recommendation").length > 100);
    assert.deepEqual(Marked(en, "Recommendation"), Marked(de, "Empfehlung"));
});
