import type { DiffLine, Finding } from "./report";

/** Two copies of a resource share their name, so the folder counts. Only findings in `server.cfg` have none. */
export const Key = (f: Pick<Finding, "rule" | "dir" | "resource" | "file" | "line" | "detail">): string =>
    `${f.rule}|${f.dir || f.resource}|${f.file}|${f.line}|${f.detail}`;

/** The marks after a change to this file. The mark of a deleted line goes. */
export const Move = <T,>(marks: Record<string, T>, dir: string, file: string, start: number, diff: DiffLine[]): Record<string, T> => {
    const moved = new Map<number, number | null>();
    let [old, now] = [start, start];

    for (const [tag] of diff) {
        if (tag !== "+") moved.set(old++, tag === " " ? now : null);
        if (tag !== "-") now++;
    }

    const Line = (line: number) => (line < start ? line : line >= old ? line + now - old : moved.get(line));

    return Object.fromEntries(
        Object.entries(marks).flatMap(([key, mark]) => {
            const [rule, folder, name, line, ...detail] = key.split("|");
            if (folder !== dir || name !== file) return [[key, mark]];

            const target = Line(Number(line));

            return target == null ? [] : [[[rule, folder, name, target, ...detail].join("|"), mark]];
        })
    );
};
