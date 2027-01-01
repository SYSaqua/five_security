export interface Report {
  resources: Resource[];
  findings: Finding[];
}

export interface Resource {
  name: string;
  dir: string;
  escrow: boolean;
  files: SourceFile[];
  refs: string[];
}

export interface SourceFile {
  path: string;
  server: boolean;
  client: boolean;
  script: boolean;
  encrypted: boolean;
}

export type Severity = "Info" | "Low" | "Medium" | "High" | "Critical";

export interface Place {
  file: string;
  line: number;
}

export interface Finding {
  rule: string;
  severity: Severity;
  resource: string;
  /** The folder of the resource. Empty for what `server.cfg` loads. */
  dir: string;
  file: string;
  line: number;
  detail: string;
  certain: boolean;
  entry: Place | null;
  path: Place[];
  start: number;
  snippet: string;
}

/** One entry of `knowledge/rules.json`; PERF-06 has no example. */
export interface RuleProfile {
  version: number;
  links: string[];
  file: string;
  bad: string;
  good: string;
}

export type DiffLine = ["-" | "+" | " ", string];

export interface FixPreview {
  file: string;
  start: number;
  diff: DiffLine[];
}

export interface Verdict {
  verdict: "confirmed" | "false_alarm" | "unclear";
  reason: string;
  lines: Place[];
  attack: string;
  missing: string[];
  fix_error: string | null;
  fix: FixPreview | null;
  id: number;
  model: string;
}
