import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import Icon from "./icons";
import { keyOf, type Edge, type Node } from "./api";

type Point = { x: number; y: number };
type Box = Point & { w: number; h: number };
type Size = { w: number; h: number };

const FONT = '600 12px "Manrope Variable", system-ui, sans-serif';
const shorten = (label: string) => (label.length > 28 ? `${label.slice(0, 27)}…` : label);

/** Where the line from `from` leaves the box of a node at `at`. */
function border(at: Point, size: Size, from: Point, gap = 0): Point {
  const dx = from.x - at.x;
  const dy = from.y - at.y;
  if (!dx && !dy) return at;
  const scale = Math.min((size.w / 2 + gap) / Math.abs(dx || 1e-9), (size.h / 2 + gap) / Math.abs(dy || 1e-9), 1);
  return { x: at.x + dx * scale, y: at.y + dy * scale };
}

/** Places every node at once, without animation. Nodes that were already placed stay close to where
 * they were, so that expanding a node does not rearrange the picture. */
function layout(nodes: Node[], edges: Edge[], sizes: Size[], previous: Map<string, Point>) {
  const points = nodes.map((node, index) => {
    const old = previous.get(keyOf(node));
    const angle = index * 2.4;
    const radius = 30 * Math.sqrt(index + 1);
    return { x: old?.x ?? radius * Math.cos(angle), y: old?.y ?? radius * Math.sin(angle) };
  });
  const links = edges.map((edge) => ({ source: edge.from, target: edge.to }));
  forceSimulation(points)
    .force("link", forceLink(links).distance((_, index) => 90 + (sizes[edges[index].from].w + sizes[edges[index].to].w) / 2))
    .force("charge", forceManyBody().strength(-420))
    .force("collide", forceCollide((_, index) => sizes[index].w / 2 + 20))
    .force("x", forceX(0).strength(0.05))
    .force("y", forceY(0).strength(0.07))
    .stop()
    .tick(previous.size ? 80 : 300);
  return points;
}

/** The part of the drawing that shows every node in a view of this size, at most slightly enlarged. */
function fit(points: Point[], view: Size): Box {
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  const [left, right] = points.length ? [Math.min(...xs), Math.max(...xs)] : [0, 0];
  const [top, bottom] = points.length ? [Math.min(...ys), Math.max(...ys)] : [0, 0];
  const scale = Math.min(1.15, view.w / (right - left + 200), view.h / (bottom - top + 100));
  const [w, h] = [view.w / scale, view.h / scale];
  return { x: (left + right - w) / 2, y: (top + bottom - h) / 2, w, h };
}

export default function Graph({
  nodes,
  edges,
  colorOf,
  selected,
  isSelected,
  onSelect,
  onExpand,
}: {
  nodes: Node[];
  edges: Edge[];
  colorOf: (name: string) => string;
  selected: string | null;
  isSelected?: (node: Node) => boolean;
  onSelect: (node: Node) => void;
  onExpand?: (node: Node) => void;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const placed = useRef(new Map<string, Point>());
  // The names are measured, and measured again when their font has arrived.
  const [fontReady, setFontReady] = useState(() => document.fonts.check(FONT));
  useEffect(() => {
    if (!fontReady) document.fonts.load(FONT).then(() => setFontReady(true));
  }, [fontReady]);
  const labels = nodes.length <= 150;
  const sizes = useMemo(() => {
    const context = document.createElement("canvas").getContext("2d")!;
    context.font = FONT;
    return nodes.map((node) => (labels ? { w: Math.ceil(context.measureText(shorten(node.label)).width) + 38, h: 32 } : { w: 18, h: 18 }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nodes, labels, fontReady]);
  const points = useMemo(() => {
    const next = layout(nodes, edges, sizes, placed.current);
    placed.current = new Map(nodes.map((node, index) => [keyOf(node), next[index]]));
    return next;
  }, [nodes, edges, sizes]);
  const [box, setBox] = useState<Box>({ x: 0, y: 0, w: 1, h: 1 });
  const view = useRef<Size>({ w: 0, h: 0 });
  const showAll = () => {
    view.current = { w: svg.current!.clientWidth || 1, h: svg.current!.clientHeight || 1 };
    setBox(fit(points, view.current));
  };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useLayoutEffect(showAll, [points]);

  // When the pane beside it opens, the drawing stays where it is, so that a double click still lands
  // on its node. It moves only when the pane would cover the selected node.
  useEffect(() => {
    const index = nodes.findIndex((node) => keyOf(node) === selected);
    const observer = new ResizeObserver(([{ contentRect }]) => {
      const old = view.current;
      const next = { w: contentRect.width || 1, h: contentRect.height || 1 };
      if (old.w === next.w && old.h === next.h) return;
      view.current = next;
      if (old.w === 1 || old.h === 1) return setBox(fit(points, next));
      setBox((box) => {
        const w = (box.w * next.w) / old.w;
        const h = (box.h * next.h) / old.h;
        const covered = index < 0 ? 0 : points[index].x + sizes[index].w / 2 + 16 - (box.x + w);
        return { x: box.x + Math.max(0, covered), y: box.y, w, h };
      });
    });
    observer.observe(svg.current!);
    return () => observer.disconnect();
  }, [nodes, points, sizes, selected]);

  // Screen positions of the fingers or mouse button that are down on the background.
  const pointers = useRef(new Map<number, Point>());

  const zoom = (factor: number, at?: Point) => {
    setBox((old) => {
      const centre = at ?? { x: old.x + old.w / 2, y: old.y + old.h / 2 };
      return {
        x: centre.x - (centre.x - old.x) * factor,
        y: centre.y - (centre.y - old.y) * factor,
        w: old.w * factor,
        h: old.h * factor,
      };
    });
  };

  const toGraph = (clientX: number, clientY: number): Point => {
    const matrix = svg.current!.getScreenCTM()!.inverse();
    return new DOMPoint(clientX, clientY).matrixTransform(matrix);
  };

  // A wheel listener that may cancel the page scroll cannot be attached through React.
  useEffect(() => {
    const element = svg.current!;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      zoom(event.deltaY > 0 ? 1.12 : 1 / 1.12, toGraph(event.clientX, event.clientY));
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, []);

  const release = (event: { pointerId: number }) => pointers.current.delete(event.pointerId);

  /** One pointer drags the picture; two drag and pinch it. */
  const move = (event: { pointerId: number; clientX: number; clientY: number }) => {
    const old = pointers.current.get(event.pointerId);
    if (!old) return;
    const now = { x: event.clientX, y: event.clientY };
    pointers.current.set(event.pointerId, now);
    const count = pointers.current.size;
    const from = toGraph(old.x, old.y);
    const to = toGraph(now.x, now.y);
    setBox((box) => ({ ...box, x: box.x + (from.x - to.x) / count, y: box.y + (from.y - to.y) / count }));
    const other = [...pointers.current].find(([id]) => id !== event.pointerId)?.[1];
    if (!other) return;
    const apart = Math.hypot(now.x - other.x, now.y - other.y);
    const before = Math.hypot(old.x - other.x, old.y - other.y);
    if (apart > 0 && before > 0) zoom(before / apart, toGraph((now.x + other.x) / 2, (now.y + other.y) / 2));
  };

  const near = new Set(
    edges
      .filter((edge) => keyOf(nodes[edge.from]) === selected || keyOf(nodes[edge.to]) === selected)
      .flatMap((edge) => [edge.from, edge.to]),
  );
  return (
    <div className="graph">
      <svg
        aria-label={`Graph of ${nodes.length} nodes and ${edges.length} links`}
        onPointerDown={(event) => {
          if ((event.target as Element).closest(".node")) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          pointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
        }}
        onPointerCancel={release}
        onPointerMove={move}
        onPointerUp={release}
        ref={svg}
        role="group"
        viewBox={`${box.x} ${box.y} ${box.w} ${box.h}`}
      >
        <defs>
          <marker id="arrow" markerHeight="7" markerUnits="userSpaceOnUse" markerWidth="7" orient="auto-start-reverse" refX="7" refY="3.5">
            <path className="arrow" d="M0 0 7 3.5 0 7z" />
          </marker>
        </defs>
        {edges.map((edge, index) => {
          const from = border(points[edge.from], sizes[edge.from], points[edge.to]);
          const to = border(points[edge.to], sizes[edge.to], points[edge.from], 3);
          const lit = keyOf(nodes[edge.from]) === selected || keyOf(nodes[edge.to]) === selected;
          return (
            <g className={lit ? "edge lit" : "edge"} key={index}>
              <line markerEnd="url(#arrow)" x1={from.x} x2={to.x} y1={from.y} y2={to.y} />
              {lit || edges.length <= 12 ? (
                <text x={(from.x + to.x) / 2} y={(from.y + to.y) / 2 + 3}>
                  {edge.relation}
                </text>
              ) : null}
            </g>
          );
        })}
        {nodes.map((node, index) => {
          const point = points[index];
          const size = sizes[index];
          const chosen = isSelected ? isSelected(node) : keyOf(node) === selected;
          return (
            <g
              aria-label={`${node.class} ${node.label}`}
              aria-pressed={chosen}
              className="node"
              key={keyOf(node)}
              onClick={() => onSelect(node)}
              onDoubleClick={() => onExpand?.(node)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  onSelect(node);
                }
              }}
              role="button"
              tabIndex={0}
              transform={`translate(${point.x} ${point.y})`}
            >
              {labels ? (
                <>
                  <rect className={chosen ? "chip chosen" : "chip"} height={size.h} rx="10" width={size.w} x={-size.w / 2} y={-size.h / 2} />
                  <rect fill={colorOf(node.class)} height="10" rx="3" width="10" x={-size.w / 2 + 11} y="-5" />
                  <text x={-size.w / 2 + 27} y="4">{shorten(node.label)}<title>{node.label}</title></text>
                </>
              ) : (
                <>
                  <rect rx="5" fill={colorOf(node.class)} height="18" width="18" x="-9" y="-9" />
                  {chosen ? <rect rx="9" className="ring" height="28" width="28" x="-14" y="-14" /> : null}
                  {chosen || near.has(index) ? <text className="below" y="27">{node.label}</text> : null}
                </>
              )}
            </g>
          );
        })}
      </svg>
      <div className="graph-tools">
        {([
          ["Zoom in", "plus", () => zoom(1 / 1.3)],
          ["Zoom out", "minus", () => zoom(1.3)],
          ["Fit", "corners-out", showAll],
        ] as const).map(([label, icon, act]) => (
          <button aria-label={label} className="icon-button" key={label} onClick={act} title={label} type="button">
            <Icon name={icon} />
          </button>
        ))}
      </div>
    </div>
  );
}
