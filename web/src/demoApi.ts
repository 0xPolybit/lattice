import type { Api, Checks, Detail, GraphData, Key, Params, Project, Questions, RecordRow } from "./explorer/api";
import { keyOf } from "./explorer/api";

/** One state of the shop, as `scripts/capture_shop_demo.py` reads it from `lattice explore`. */
export type Snapshot = { project: Project; questions: Questions; checks: Checks; records: Detail[] };

/** Answers the explorer's routes from a snapshot. It has no history, so it ignores `as_of`. */
export function demoApi(snapshot: Snapshot): Api {
  const byKey = new Map(snapshot.records.map((detail) => [keyOf(detail.record), detail]));
  const linked = (key: Key) => {
    const detail = byKey.get(keyOf(key));
    return detail ? [...detail.out, ...detail.in] : [];
  };
  const matches = ({ record }: Detail, needle: string) =>
    [record.id, ...Object.values(record.attrs).map((value) => (typeof value === "string" ? value : JSON.stringify(value)))]
      .some((text) => text.toLowerCase().includes(needle));
  const find = (params: Params) => {
    const hidden = new Set([params.hide ?? []].flat());
    const needle = String(params.q ?? "").toLowerCase();
    const shown = snapshot.records.filter((detail) => !hidden.has(detail.record.class));
    return { hidden, shown, found: shown.filter((detail) => matches(detail, needle)) };
  };
  const graph = (keys: Key[], total: number): GraphData => {
    const position = new Map(keys.map((key, index) => [keyOf(key), index]));
    const nodes = keys.map((key) => ({ class: key.class, id: key.id, label: byKey.get(keyOf(key))!.label }));
    const edges = keys.flatMap((key, from) =>
      byKey.get(keyOf(key))!.out.flatMap((link) => {
        const to = position.get(keyOf(link));
        return to === undefined ? [] : [{ from, to, relation: link.relation }];
      }),
    );
    return { nodes, edges, total };
  };
  const unique = (keys: Key[]) => [...new Map(keys.map((key) => [keyOf(key), key])).values()];

  const answer = (route: string, params: Params): unknown => {
    if (route === "project") return snapshot.project;
    if (route === "questions") return snapshot.questions;
    if (route === "checks") return snapshot.checks;
    // The demo cannot merge, so it shows no list of duplicates.
    if (route === "duplicates") return null;
    if (route === "records") {
      const rows: RecordRow[] = find(params)
        .found.filter((detail) => !params.class || detail.record.class === params.class)
        .map((detail) => ({ ...detail.record, label: detail.label }));
      const offset = Number(params.offset ?? 0);
      return { total: rows.length, rows: rows.slice(offset, offset + Number(params.limit ?? 50)) };
    }
    if (route === "graph") {
      const { hidden, shown, found } = find(params);
      const keys = found.flatMap((detail) => [detail.record, ...linked(detail.record)]);
      return graph(unique(keys.filter((key) => !hidden.has(key.class))), shown.length);
    }
    const key = { class: String(params.class), id: String(params.id) };
    const detail = byKey.get(keyOf(key));
    if (!detail) throw new Error("No such record.");
    if (route === "record") return detail;
    const keys = unique([key, ...linked(key)]);
    return graph(keys, keys.length);
  };

  return <T>(route: string, params: Params = {}) => new Promise<T>((resolve) => resolve(answer(route, params) as T));
}
