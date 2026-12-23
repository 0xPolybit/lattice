import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import { useEffect, useMemo, useRef, useState } from "react";
import { keyOf, type Edge, type Node } from "./api";

type Point = { x: number; y: number };
type Box = Point & { w: number; h: number };

/** Places every node at once, without animation. Nodes that were already placed stay close to where
 * they were, so that expanding a node does not rearrange the picture. */
function layout(nodes: Node[], edges: Edge[], previous: Map<string, Point>) {
  const points = nodes.map((node, index) => {
    const old = previous.get(keyOf(node));
    const angle = index * 2.4;
    const radius = 30 * Math.sqrt(index + 1);
    return { x: old?.x ?? radius * Math.cos(angle), y: old?.y ?? radius * Math.sin(angle) };
  });
  const links = edges.map((edge) => ({ source: edge.from, target: edge.to }));
  forceSimulation(points)
    .force("link", forceLink(links).distance(110))
    .force("charge", forceManyBody().strength(-320))
    .force("collide", forceCollide(38))
    .force("x", forceX(0).strength(0.05))
    .force("y", forceY(0).strength(0.07))
    .stop()
    .tick(previous.size ? 80 : 300);
  return points;
}

function fit(points: Point[]): Box {
  if (points.length === 0) return { x: -300, y: -200, w: 600, h: 400 };
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  const w = Math.max(Math.max(...xs) - Math.min(...xs) + 200, 500);
  const h = Math.max(Math.max(...ys) - Math.min(...ys) + 140, 340);
  return { x: (Math.min(...xs) + Math.max(...xs) - w) / 2, y: (Math.min(...ys) + Math.max(...ys) - h) / 2, w, h };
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
  const placed = useRef(new Map<string, Point>());
  const points = useMemo(() => {
    const next = layout(nodes, edges, placed.current);
    placed.current = new Map(nodes.map((node, index) => [keyOf(node), next[index]]));
    return next;
  }, [nodes, edges]);
  const [box, setBox] = useState<Box>(() => fit(points));
  useEffect(() => setBox(fit(points)), [points]);

  const svg = useRef<SVGSVGElement>(null);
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
  const labels = nodes.length <= 150;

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
          <marker id="arrow" markerHeight="7" markerUnits="userSpaceOnUse" markerWidth="7" orient="auto-start-reverse" refX="17" refY="3.5">
            <path className="arrow" d="M0 0 7 3.5 0 7z" />
          </marker>
        </defs>
        {edges.map((edge, index) => {
          const from = points[edge.from];
          const to = points[edge.to];
          const lit = keyOf(nodes[edge.from]) === selected || keyOf(nodes[edge.to]) === selected;
          return (
            <g className={lit ? "edge lit" : "edge"} key={index}>
              <line markerEnd="url(#arrow)" x1={from.x} x2={to.x} y1={from.y} y2={to.y} />
              {lit || edges.length <= 12 ? (
                <text x={(from.x + to.x) / 2} y={(from.y + to.y) / 2 - 3}>
                  {edge.relation}
                </text>
              ) : null}
            </g>
          );
        })}
        {nodes.map((node, index) => {
          const point = points[index];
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
              <rect rx="5" fill={colorOf(node.class)} height="18" width="18" x="-9" y="-9" />
              {chosen ? <rect rx="9" className="ring" height="28" width="28" x="-14" y="-14" /> : null}
              {labels || chosen || near.has(index) ? <text y="27">{node.label}</text> : null}
            </g>
          );
        })}
      </svg>
      <div className="graph-tools">
        <button aria-label="Zoom in" onClick={() => zoom(1 / 1.3)} type="button">
          +
        </button>
        <button aria-label="Zoom out" onClick={() => zoom(1.3)} type="button">
          −
        </button>
        <button onClick={() => setBox(fit(points))} type="button">
          Fit
        </button>
        {onExpand ? <span className="muted hint">Double-click a record to show its links</span> : null}
      </div>
    </div>
  );
}
