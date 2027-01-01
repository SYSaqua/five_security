import assert from "node:assert/strict";
import { test } from "node:test";
import { Key, Move } from "../src/lib/marks.ts";
import type { DiffLine } from "../src/lib/report.ts";

const DIR = "C:\\server\\resources\\[a]\\shop";
const COPY = "C:\\server\\resources\\[old]\\shop";

const At = (line: number, dir = DIR, file = "server.lua") => Key({ rule: "SEC-01", dir, resource: "shop", file, line, detail: "sec01.amount" });

const Marks = (...keys: string[]) => Object.fromEntries(keys.map((key) => [key, "checked"]));

/** Line 10 stays, 11 becomes two lines, 12 goes, 13 stays. */
const DIFF: DiffLine[] = [[" ", "a"], ["-", "b"], ["+", "b1"], ["+", "b2"], ["+", "b3"], ["-", "c"], [" ", "d"]];

test("two copies of a resource have their own marks", () => {
    assert.notEqual(At(4), At(4, COPY));
});

test("marks follow their line, and the mark of a deleted line goes", () => {
    const moved = Move(Marks(At(9), At(10), At(11), At(12), At(13), At(14)), DIR, "server.lua", 10, DIFF);

    assert.deepEqual(moved, Marks(At(9), At(10), At(14), At(15)));
});

test("other files, copies and server.cfg keep their marks", () => {
    const config = Key({ rule: "SEC-06", dir: "", resource: "", file: "server.cfg", line: 12, detail: "sec06.rcon_weak" });
    const marks = Marks(At(12, COPY), At(12, DIR, "client.lua"), config);

    assert.deepEqual(Move(marks, DIR, "server.lua", 10, DIFF), marks);
});

test("undo brings a mark back to its line", () => {
    const swapped = DIFF.map(([tag, text]): DiffLine => [tag === "-" ? "+" : tag === "+" ? "-" : tag, text]);
    const marks = Marks(At(9), At(10), At(13), At(20));

    assert.deepEqual(Move(Move(marks, DIR, "server.lua", 10, DIFF), DIR, "server.lua", 10, swapped), marks);
});
