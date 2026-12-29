/** What an answer rests on: each tool call as a sentence, with links to its class and records. */

import type { ChatEntry, ClassInfo, Key } from "./api";
import Icon from "./icons";

/** Opens the definitions and records that a conversation names. */
export type Sources = { classes: ClassInfo[]; openClass: (name: string) => void; openRecord: (key: Key) => void };

const SHOWN = 12;

const texts = (value: unknown) => (Array.isArray(value) ? value.map(String) : []);

/** The words around the class name, or the name of the tool. */
function describe({ text, input = {} }: ChatEntry): { before: string; after: string } {
  const list = (word: string, value: unknown) => (texts(value).length ? ` ${word} ${texts(value).join(", ")}` : "");
  switch (text) {
    case "query_records": {
      const totals = texts(input.totals).join(", ") || (texts(input.group_by).length ? "count" : "");
      return {
        before: totals ? `Worked out ${totals} of` : "Read",
        after: list("where", input.filters)
          + (typeof input.latest === "string" ? `, latest ${input.latest} for each ${input.for_each}` : "")
          + list("then where", input.then_where) + list("by", input.group_by) + list("having", input.having)
          + (typeof input.count_groups === "string" ? `, counting each ${input.count_groups}` : "") + list("with", input.follow)
          + list("ordered by", input.sort) + (typeof input.limit === "number" ? `, first ${input.limit}` : "")
          + (typeof input.as_of === "string" ? ` as of ${input.as_of}` : ""),
      };
    }
    case "show_schema": return { before: input.class ? "Read the definition of" : "Read every definition", after: "" };
    case "find_duplicates": return { before: "Looked for duplicates in", after: list("by", input.by) };
    case "find_terms": return { before: `Searched the ontology for “${String(input.text ?? "")}”`, after: "" };
    case "list_schema": return { before: "Listed the classes", after: "" };
    case "run_questions": return { before: "Ran the saved questions", after: "" };
    default: return { before: text.replaceAll("_", " "), after: "" };
  }
}

export default function ChatTrace({ calls, sources }: { calls: ChatEntry[]; sources?: Sources }) {
  const read = new Set(calls.flatMap((call) => call.records ?? []).map((key) => `${key.class}/${key.id}`)).size;
  return <details className="chat-activity">
    <summary>
      <Icon name="caret-right" size={12} />
      {calls.length === 1 ? "Used 1 tool" : `Used ${calls.length} tools`}
      {read ? `, read ${read === 1 ? "1 record" : `${read} records`}` : null}
    </summary>
    <ul>
      {calls.map((call, index) => {
        const { before, after } = describe(call);
        const name = typeof call.input?.class === "string" ? call.input.class : "";
        const records = call.records ?? [];
        const known = sources?.classes.some((item) => item.name === name);
        return <li key={index}>
          {before}
          {name ? <>{" "}{known ? <button className="text-button" type="button" onClick={() => sources!.openClass(name)}>{name}</button> : name}</> : null}
          {after}
          {records.length ? <ul className="chat-records">
            {records.slice(0, SHOWN).map((key) => <li key={`${key.class}/${key.id}`}>
              {sources ? <button className="text-button" type="button" title={`${key.class}/${key.id}`} onClick={() => sources.openRecord(key)}>{key.id}</button> : key.id}
            </li>)}
            {records.length > SHOWN ? <li>and {records.length - SHOWN} more</li> : null}
          </ul> : null}
        </li>;
      })}
    </ul>
  </details>;
}

/** Opens what a name in an answer stands for: `Order`, `Order.status`, or a record that was read. */
export function sourceOf(name: string, records: Key[], sources?: Sources): (() => void) | undefined {
  if (!sources) return undefined;
  const record = records.find((key) => name === `${key.class}/${key.id}` || name === key.id);
  if (record) return () => sources.openRecord(record);
  const [owner, member, ...rest] = name.split(".");
  const info = sources.classes.find((item) => item.name === owner);
  if (!info || rest.length) return undefined;
  if (member !== undefined && ![...info.attributes, ...info.relations, ...info.metrics].some((item) => item.name === member)) return undefined;
  return () => sources.openClass(info.name);
}
