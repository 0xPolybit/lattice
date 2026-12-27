/** The routes of `lattice explore`. A host can pass its own `Api`, as the website demo does. */

import { Raw } from "./Edit";

export type Key = { class: string; id: string };
export type Node = Key & { label: string };
export type Link = Node & { relation: string };
export type Edge = { from: number; to: number; relation: string };
export type GraphData = { nodes: Node[]; edges: Edge[]; total: number };

export type Attribute = {
  name: string;
  type: string;
  required: boolean;
  unique: boolean;
  many: boolean;
  unit: string | null;
  pattern: string | null;
  min: string | null;
  max: string | null;
  description: string | null;
};

export type Relation = {
  name: string;
  target: string;
  required: boolean;
  many: boolean;
  description: string | null;
};

/** `digest` stands for what a definition says now, and `review` is the last time a person agreed with it. */
export type Reviewable = {
  owner: string | null;
  review: { by: string; date: string; current: boolean } | null;
  digest: string;
};

/** A total with a name. `definition` is what it works out, such as `sum:items.price where status=paid`. */
export type Metric = Reviewable & {
  name: string;
  definition: string;
  synonyms: string[];
  description: string | null;
};

export type ClassInfo = Reviewable & {
  name: string;
  description: string | null;
  parent: string | null;
  abstract: boolean;
  synonyms: string[];
  count: number;
  attributes: Attribute[];
  relations: Relation[];
  metrics: Metric[];
};

export type Project = {
  name: string | null;
  errors: boolean;
  record_error: string | null;
  classes: ClassInfo[];
  enums: (Reviewable & { name: string; description: string | null; values: string[] })[];
  relations: Record<string, number>;
  records: number;
  links: number;
  /** False in the website demo and in read-only mode. */
  editable?: boolean;
};

export type Entry = Record<string, unknown>;

type Members = Entry & { attributes?: Entry; relations?: Entry; metrics?: Entry };

/** What the files say, without imported classes. */
export type Design = {
  ontology: Entry & { classes?: Record<string, Members>; enums?: Record<string, Entry>; imports?: unknown };
  mappings: { mappings?: unknown } | null;
  questions: { questions?: unknown[] } | null;
};

/** One change, in the form `lattice` takes it. */
export type Change =
  | { op: "set"; file?: "ontology" | "mappings" | "tables"; path: string[]; value: unknown }
  | { op: "remove"; file?: "ontology" | "mappings" | "tables"; path: string[] }
  | { op: "put_record"; class: string; id: string; attrs: Entry }
  | { op: "delete_record"; class: string; id: string }
  | { op: "merge"; class: string; keep: string; other: string }
  | { op: "link" | "unlink"; class: string; id: string; relation: string; to: string }
  | { op: "set_question"; number?: number; question: unknown }
  | { op: "remove_question"; number: number }
  | { op: "rename"; path: string[]; to: string };

export type Preview = {
  base: string;
  files: { file: string; diff: string }[];
  problems: string[];
  failing: string[];
  breaking: string[];
  notes: string[];
};

/** Changes made in the page, or the id of a suggestion that the server holds. */
export type Work = { changes: Change[] } | { proposal: string };

export type Proposal = { id: string; summary: string };

export type Agent = { id: string; name: string; limits: string; consented: boolean; efforts: string[] };

export type Chat = {
  /** Changes when a new conversation starts. */
  conversation: number;
  agent: string | null;
  settings?: { model: string | null; effort: string | null };
  /** The open branch, and how many there are after forking. */
  branch?: number;
  branches?: number;
  running: boolean;
  entries: ChatEntry[];
};

export type ChatEntry = {
  kind: "you" | "text" | "tool" | "error";
  text: string;
  /** What a tool was asked, and the first records it answered with. */
  input?: Record<string, unknown>;
  records?: Key[];
};

export type Editor = {
  chat: (action: "send" | "stop" | "new" | "fork" | "branch" | "open" | "close", body?: unknown, session?: string) => Promise<unknown>;
  preview: (work: Work) => Promise<Preview>;
  apply: (work: Work, base: string) => Promise<Preview>;
  discard: (proposal: string) => Promise<unknown>;
};

export type RecordRow = Key & {
  label: string;
  attrs: Record<string, unknown>;
  relations: Record<string, string[]>;
  source: string | null;
  updated_at: string;
};

export type Detail = {
  record: Omit<RecordRow, "label">;
  label: string;
  /** The first records of each relation; the counts include the ones not sent. */
  out: Link[];
  in: Link[];
  out_counts: Record<string, number>;
  in_counts: Record<string, number>;
};

export type Questions = {
  passed: boolean;
  questions: {
    number: number;
    question: string;
    class: string;
    passed: boolean;
    expected: unknown[];
    actual: unknown[];
  }[];
};

export type Checks = {
  summary: string;
  design: { severity: string; code: string; message: string; line: number; help: string | null }[];
  errors: string[];
  warnings: string[];
  record_error: string | null;
};

/** Records of one class that are probably the same thing. */
export type Duplicates = {
  total: number;
  groups: { class: string; attribute: string; value: string; records: Node[] }[];
};

export type Params = Record<string, string | number | string[] | undefined>;
export type Api = <T>(route: string, params?: Params) => Promise<T>;

const EXPIRED = "This address has expired. Open the one that `lattice explore` printed.";

async function failure(response: Response): Promise<Error> {
  if (response.status === 401) return new Error(EXPIRED);
  const body = await response.text();
  try {
    return new Error((JSON.parse(body) as { error: string }).error);
  } catch {
    // The body is already plain text.
    return new Error(body);
  }
}

/** JSON in which a `Raw` number is written as it was typed. */
function encode(value: unknown): string {
  const mark = crypto.randomUUID();
  return JSON.stringify(value, (_, item: unknown) => (item instanceof Raw ? `${mark}${item.text}` : item)).replace(
    new RegExp(`"${mark}([^"]*)"`, "g"),
    "$1",
  );
}

export function httpEditor(token: string): Editor {
  const post = async (route: string, body: unknown) => {
    const response = await fetch(`/api/${route}`, {
      method: "POST",
      headers: { "X-Lattice-Token": token, "Content-Type": "application/json" },
      body: encode(body),
    });
    if (!response.ok) throw await failure(response);
    return (await response.json()) as Preview;
  };
  return {
    chat: (action, body = {}, session) => post(`chat/${action}${session ? `?session=${encodeURIComponent(session)}` : ""}`, body),
    preview: (work) => post("preview", work),
    apply: (work, base) => post("apply", { ...work, base }),
    discard: (proposal) => post("discard", { proposal }),
  };
}

export function httpApi(token: string): Api {
  return async <T>(route: string, params: Params = {}) => {
    const query = new URLSearchParams();
    for (const [name, value] of Object.entries(params)) {
      for (const item of Array.isArray(value) ? value : [value]) {
        if (item !== undefined && item !== "") query.append(name, String(item));
      }
    }
    const response = await fetch(`/api/${route}?${query}`, { headers: { "X-Lattice-Token": token } });
    if (response.ok) return (await response.json()) as T;
    throw await failure(response);
  };
}

export const keyOf = (item: Key) => `${item.class} ${item.id}`;
