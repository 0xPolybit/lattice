/** What each thing in a project looks like as a form, and the changes its values make. */

import type { Api, Change, ClassInfo, Design, Detail, Entry, Link, Project, RecordRow } from "./api";
import type { Field, Spec } from "./Edit";

const BUILT_IN = ["string", "integer", "decimal", "boolean", "date", "datetime"];

const text = (name: string, label: string, extra: Partial<Field> = {}): Field => ({ name, label, kind: "text", ...extra });
const check = (name: string, label: string): Field => ({ name, label, kind: "check" });
const list = (name: string, label: string): Field => ({ name, label, kind: "list" });
const long = (name: string, label: string): Field => ({ name, label, kind: "long" });
const select = (name: string, label: string, options: string[], required = false): Field => ({
  name,
  label,
  kind: "select",
  options,
  required,
});

const OWNER = text("owner", "Owner", { hint: "The person or team that answers for this definition." });
const TERM = [text("iri", "IRI"), text("deprecated", "Deprecated", { hint: "Why, and what to use instead." })];

function classFields(project: Project, self?: string): Field[] {
  return [
    long("description", "Description"),
    select("is_a", "Is a kind of", project.classes.map((item) => item.name).filter((name) => name !== self)),
    check("abstract", "Abstract: has no records of its own"),
    list("synonyms", "Also called"),
    list("examples", "Examples"),
    OWNER,
    ...TERM,
  ];
}

function attributeFields(project: Project): Field[] {
  return [
    select("type", "Type", [...BUILT_IN, ...project.enums.map((item) => item.name)], true),
    check("required", "Required"),
    check("unique", "Unique"),
    check("many", "Holds many values"),
    long("description", "Description"),
    text("unit", "Unit"),
    { name: "min", label: "At least", kind: "number" },
    { name: "max", label: "At most", kind: "number" },
    text("pattern", "Pattern", { hint: "A regular expression that a text value must match." }),
    list("synonyms", "Also called"),
    list("examples", "Examples"),
    ...TERM,
  ];
}

function relationFields(project: Project): Field[] {
  return [
    select("to", "Points at", project.classes.map((item) => item.name), true),
    check("required", "Required"),
    check("many", "Holds many records"),
    long("description", "Description"),
    text("inverse", "Name of the other direction"),
    ...TERM,
  ];
}

const METRIC: Field[] = [
  text("total", "Total", { required: true, hint: "count, or one such as sum:items.price, sum:quantity * unit_price, or revenue / count." }),
  { name: "where", label: "Where", kind: "list", hint: "Only these records count. One filter per line, such as status=paid." },
  long("description", "Description"),
  list("synonyms", "Also called"),
  OWNER,
  text("deprecated", "Deprecated", { hint: "Why, and what to use instead." }),
];

/** Only the fields that changed are written, so the rest of the entry stays as it is. */
function editEntry(title: string, path: string[], fields: Field[], initial: Entry): Spec {
  return {
    title,
    fields,
    initial,
    changes: (after, changed) =>
      changed.flatMap((name): Change[] => {
        if (after[name] !== undefined) return [{ op: "set", path: [...path, name], value: after[name] }];
        return name in initial ? [{ op: "remove", path: [...path, name] }] : [];
      }),
  };
}

function addEntry(title: string, section: string[], fields: Field[], existing: { name: string }[]): Spec {
  return {
    title,
    fields: [text("name", "Name", { required: true }), ...fields],
    changes: ({ name, ...values }) => {
      if (!name) throw new Error("A name is needed.");
      if (existing.some((item) => item.name === name)) throw new Error(`${name} already exists. Choose another name or edit it instead.`);
      const filled = Object.fromEntries(Object.entries(values).filter(([, value]) => value !== undefined));
      return [{ op: "set", path: [...section, String(name)], value: filled }];
    },
  };
}

export const remove = (title: string, path: string[]): Spec => ({ title, changes: () => [{ op: "remove", path }] });

export const rename = (title: string, path: string[]): Spec => ({
  title,
  fields: [text("to", "New name", { required: true, hint: "Every use of the old name changes too." })],
  initial: { to: path[path.length - 1] },
  changes: ({ to }, changed) => (to && changed.length ? [{ op: "rename", path, to: String(to) }] : []),
});

/** The digest is of the definition on screen, so one that changed since then does not count as reviewed. */
export const markReviewed = (name: string, path: string[], digest: string): Spec => ({
  title: `Mark ${name} as reviewed`,
  fields: [text("by", "Reviewed by", { required: true, hint: "Lattice warns when the definition changes after this." })],
  changes: ({ by }) =>
    by ? [{ op: "set", path: [...path, "reviewed"], value: { by, date: new Date().toISOString().slice(0, 10), digest } }] : [],
});

const entry = (value: unknown): Entry => (value !== null && typeof value === "object" ? (value as Entry) : {});

export const newClass = (project: Project) =>
  addEntry("New class", ["classes"], classFields(project), project.classes);

export const editClass = (project: Project, design: Design, name: string) =>
  editEntry(`Edit ${name}`, ["classes", name], classFields(project, name), entry(design.ontology.classes?.[name]));

export const newAttribute = (project: Project, owner: ClassInfo) =>
  addEntry(`New attribute of ${owner.name}`, ["classes", owner.name, "attributes"], attributeFields(project), owner.attributes);

export const editAttribute = (project: Project, design: Design, owner: string, name: string) =>
  editEntry(
    `Edit ${owner}.${name}`,
    ["classes", owner, "attributes", name],
    attributeFields(project),
    entry(design.ontology.classes?.[owner]?.attributes?.[name]),
  );

export const newRelation = (project: Project, owner: ClassInfo) =>
  addEntry(`New relation of ${owner.name}`, ["classes", owner.name, "relations"], relationFields(project), owner.relations);

export const editRelation = (project: Project, design: Design, owner: string, name: string) =>
  editEntry(
    `Edit ${owner}.${name}`,
    ["classes", owner, "relations", name],
    relationFields(project),
    entry(design.ontology.classes?.[owner]?.relations?.[name]),
  );

export const newMetric = (owner: ClassInfo) =>
  addEntry(`New metric of ${owner.name}`, ["classes", owner.name, "metrics"], METRIC, owner.metrics);

export const editMetric = (design: Design, owner: string, name: string) =>
  editEntry(
    `Edit ${owner}.${name}`,
    ["classes", owner, "metrics", name],
    METRIC,
    entry(design.ontology.classes?.[owner]?.metrics?.[name]),
  );

const enumFields = (values: unknown): Field[] => [
  // Values that carry an IRI or a note are written as mappings, which a list of words would lose.
  Array.isArray(values) && values.some((value) => typeof value === "object")
    ? { name: "values", label: "Values", kind: "json" }
    : list("values", "Values"),
  long("description", "Description"),
  OWNER,
  ...TERM,
];

export const newEnum = (project: Project) => addEntry("New enum", ["enums"], enumFields([]), project.enums);

export const editEnum = (design: Design, name: string) => {
  const initial = entry(design.ontology.enums?.[name]);
  return editEntry(`Edit ${name}`, ["enums", name], enumFields(initial.values), initial);
};

export const renameValue = (name: string, values: string[]): Spec => ({
  title: `Rename a value of ${name}`,
  fields: [select("from", "Value", values, true), text("to", "New name", { required: true })],
  changes: ({ from, to }) =>
    from && to ? [{ op: "rename", path: ["enums", name, "values", String(from)], to: String(to) }] : [],
});

export const editProject = (design: Design): Spec =>
  editEntry(
    "Project details",
    [],
    [text("name", "Name"), text("version", "Version"), long("description", "Description"), text("namespace", "Namespace")],
    design.ontology,
  );

/** Imports and mappings are short lists of small records, edited as JSON. */
function editList(title: string, file: "ontology" | "mappings", key: string, current: unknown, hint: string): Spec {
  return {
    title,
    fields: [{ name: "items", label: title, kind: "json", hint }],
    initial: { items: current ?? [] },
    changes: ({ items }, changed) => {
      if (!changed.length) return [];
      if (!Array.isArray(items)) throw new Error(`${title} must be a JSON array. Use [] to clear the list.`);
      const empty = items.length === 0;
      if (empty && current === undefined) return [];
      // An empty mappings file still needs its key; an ontology just leaves imports out.
      if (empty && file === "ontology") return [{ op: "remove", path: [key] }];
      return [{ op: "set", file, path: [key], value: empty ? [] : items }];
    },
  };
}

export const editImports = (design: Design) =>
  editList("Imports", "ontology", "imports", design.ontology.imports, 'For example [{"path": "core.yaml"}].');

export const editMappings = (design: Design) =>
  editList(
    "Mappings",
    "mappings",
    "mappings",
    design.mappings?.mappings,
    'For example [{"from": "Customer", "to": "Client", "match": "close", "evidence": "Why"}].',
  );

function valueField(project: Project, attribute: ClassInfo["attributes"][number]): Field {
  const { name, type, many, required } = attribute;
  const label = `${name} (${type}${many ? ", many" : ""}${required ? ", required" : ""})`;
  const values = project.enums.find((item) => item.name === type)?.values;
  if (many) return list(name, label);
  if (values) return select(name, label, values);
  if (type === "boolean") return select(name, label, ["true", "false"]);
  if (type === "integer" || type === "decimal") return { name, label, kind: "number" };
  return text(name, label, type === "date" ? { hint: "Such as 2026-12-01." } : type === "datetime" ? { hint: "Such as 2026-12-01T10:00:00Z." } : {});
}

/** A `many` value arrives as lines of text, which are turned into the attribute's type. */
function ofType(type: string, value: unknown, asRaw: (text: string) => unknown): unknown {
  if (Array.isArray(value)) return value.map((item) => ofType(type, item, asRaw));
  if (type === "boolean" && (value === "true" || value === "false")) return value === "true";
  if ((type === "integer" || type === "decimal") && typeof value === "string") return asRaw(value);
  return value;
}

export function recordForm(
  project: Project,
  info: ClassInfo,
  asRaw: (text: string) => unknown,
  record?: Detail["record"],
): Spec {
  const id = text("id", "ID", { required: true });
  return {
    title: record ? `Edit ${record.id}` : `New ${info.name}`,
    fields: [...(record ? [] : [id]), ...info.attributes.map((item) => valueField(project, item))],
    initial: record?.attrs,
    changes: (after, changed) => {
      const key = record?.id ?? String(after.id ?? "");
      if (!key) throw new Error("An ID is needed.");
      const names = record ? changed : info.attributes.map((item) => item.name).filter((name) => after[name] !== undefined);
      if (record && names.length === 0) return [];
      const attrs = Object.fromEntries(
        names.map((name) => {
          const type = info.attributes.find((item) => item.name === name)!.type;
          return [name, after[name] === undefined ? null : ofType(type, after[name], asRaw)];
        }),
      );
      return [{ op: "put_record", class: info.name, id: key, attrs }];
    },
  };
}

export const deleteRecord = (class_: string, id: string): Spec => ({
  title: `Delete ${id}`,
  changes: () => [{ op: "delete_record", class: class_, id }],
});

/** With the ids of a group, both ends are chosen from it. Otherwise the other end is typed. */
export function mergeRecords(api: Api, class_: string, keep: string, ids?: string[]): Spec {
  const suggest = async () => {
    const found = await api<{ rows: RecordRow[] }>("records", { class: class_, limit: 200 });
    return found.rows.map((row) => row.id);
  };
  const end = (name: string, label: string): Field =>
    ids ? select(name, label, ids, true) : text(name, label, { required: true, suggest });
  return {
    title: `Merge ${class_} records`,
    fields: [end("keep", "Keep, with its values"), end("other", "Merge into it and delete")],
    initial: { keep, other: ids?.find((id) => id !== keep) },
    changes: ({ keep, other }) =>
      keep && other ? [{ op: "merge", class: class_, keep: String(keep), other: String(other) }] : [],
  };
}

export const addLink = (api: Api, info: ClassInfo, id: string): Spec => ({
  title: `Link ${id}`,
  fields: [
    select("relation", "Relation", info.relations.map((item) => item.name), true),
    text("to", "Record ID", {
      required: true,
      suggest: async (values) => {
        const target = info.relations.find((item) => item.name === values.relation)?.target;
        if (!target) return [];
        const found = await api<{ rows: RecordRow[] }>("records", { class: target, limit: 200 });
        return found.rows.map((row) => row.id);
      },
    }),
  ],
  changes: ({ relation, to }) =>
    relation && to ? [{ op: "link", class: info.name, id, relation: String(relation), to: String(to) }] : [],
});

export const unlink = (class_: string, id: string, link: Link): Spec => ({
  title: `Remove the link to ${link.label}`,
  changes: () => [{ op: "unlink", class: class_, id, relation: link.relation, to: link.id }],
});

export function questionForm(project: Project, number?: number, current?: unknown): Spec {
  const question = entry(current);
  const query = entry(question.query);
  return {
    title: number ? `Edit question ${number}` : "New question",
    fields: [
      long("question", "Question"),
      select("class", "Class it asks about", project.classes.map((item) => item.name), true),
      { name: "where", label: "Where", kind: "list", hint: "One filter per line, such as status=pending." },
      list("follow", "Follow these relations"),
      text("latest", "Only the latest by", {
        hint: "Such as placed_at, to keep one record for each value of the next field.",
      }),
      text("for_each", "Latest for each", { hint: "Such as customer.id." }),
      {
        name: "then_where",
        label: "Then where",
        kind: "list",
        hint: "Filters on the latest records, one per line. Where chooses the records they are picked from.",
      },
      {
        name: "totals",
        label: "Totals",
        kind: "list",
        hint: "To ask for amounts instead of records: count, a metric, or one such as sum:items.price per line.",
      },
      { name: "group_by", label: "Totals for each", kind: "list", hint: "Such as status or placed_at:month." },
      {
        name: "having",
        label: "Keep groups where",
        kind: "list",
        hint: "A filter on a total per line, such as count>2.",
      },
      text("count_groups", "Count the groups of", {
        hint: "One of the fields above, such as customer.id, for how many there are instead of a list.",
      }),
      {
        name: "sort",
        label: "Order by",
        kind: "list",
        hint: "Such as placed_at, or placed_at:desc for the largest first. With totals, name one of them.",
      },
      { name: "limit", label: "At most", kind: "number", hint: "Leave empty for all rows." },
      {
        name: "expected",
        label: "Expected rows",
        kind: "json",
        hint: "For a new question, leave [] and then use the current answer.",
      },
    ],
    initial: {
      question: question.question,
      class: query.class,
      where: query.where,
      follow: query.follow,
      latest: query.latest,
      for_each: query.for_each,
      then_where: query.then_where,
      totals: query.totals,
      group_by: query.group_by,
      having: query.having,
      count_groups: query.count_groups,
      sort: query.sort,
      limit: query.limit,
      expected: question.expected ?? [],
    },
    changes: (after, changed) => {
      if (number && !changed.length) return [];
      if (!after.question || !after.class) throw new Error("A question and a class are needed.");
      const asked = {
        class: after.class,
        where: after.where,
        follow: after.follow,
        latest: after.latest,
        for_each: after.for_each,
        then_where: after.then_where,
        totals: after.totals,
        group_by: after.group_by,
        having: after.having,
        count_groups: after.count_groups,
        sort: after.sort,
        limit: after.limit,
      };
      return [
        {
          op: "set_question",
          number,
          question: { question: after.question, query: asked, expected: after.expected ?? [] },
        },
      ];
    },
  };
}

export const useAnswer = (number: number, current: unknown, actual: unknown[]): Spec => ({
  title: `Use the current answer for question ${number}`,
  changes: () => [{ op: "set_question", number, question: { ...entry(current), expected: actual } }],
});

export const removeQuestion = (number: number): Spec => ({
  title: `Remove question ${number}`,
  changes: () => [{ op: "remove_question", number }],
});
