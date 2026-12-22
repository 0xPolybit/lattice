/** The routes of `lattice explore`. A host can pass its own `Api`, as the website demo does. */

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

export type ClassInfo = {
  name: string;
  description: string | null;
  parent: string | null;
  abstract: boolean;
  synonyms: string[];
  count: number;
  attributes: Attribute[];
  relations: Relation[];
};

export type Project = {
  name: string | null;
  errors: boolean;
  record_error: string | null;
  classes: ClassInfo[];
  enums: { name: string; description: string | null; values: string[] }[];
  relations: Record<string, number>;
  records: number;
  links: number;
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

export type Params = Record<string, string | number | string[] | undefined>;
export type Api = <T>(route: string, params?: Params) => Promise<T>;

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
    if (response.status === 401) {
      throw new Error("This address has expired. Open the one that `lattice explore` printed.");
    }
    const body = await response.text();
    let message = body;
    try {
      message = (JSON.parse(body) as { error: string }).error;
    } catch {
      // The body is already plain text.
    }
    throw new Error(message);
  };
}

export const keyOf = (item: Key) => `${item.class} ${item.id}`;
