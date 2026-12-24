import { type PointerEvent, useEffect, useRef } from "react";

/** Moves the orange light on the lattice to the pointer. The lattice itself is `.lattice` in index.css. */
export function light({ clientX, clientY, currentTarget }: PointerEvent<HTMLElement>) {
  const box = currentTarget.getBoundingClientRect();
  currentTarget.style.setProperty("--x", `${clientX - box.left}px`);
  currentTarget.style.setProperty("--y", `${clientY - box.top}px`);
}

const cell = 60;
const pick = <T,>(items: T[]) => items[Math.floor(Math.random() * items.length)];
const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, index) => from + index);

/** Every few seconds, a streak runs along the lattice between two random points. */
export function LatticeStreaks() {
  const ref = useRef<SVGSVGElement>(null);

  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const svg = ref.current!;
    const [link, streak, points] = svg.querySelectorAll("path");
    let timer = window.setTimeout(run, 1000);

    function run() {
      const box = svg.getBoundingClientRect();
      // The grid has a line in the middle, and has mostly faded out below 60% of the height.
      const side = Math.floor((box.width / 2 - 10) / cell);
      const columns = range(-side, side).map((index) => box.width / 2 + index * cell);
      const rows = range(1, Math.max(3, Math.floor((box.height * 0.6) / cell))).map((index) => index * cell + 0.5);
      // A route goes down or up, across, and down or up. It stays clear of the demo, small text, and buttons.
      const covers = [...svg.parentElement!.querySelectorAll(".hero-demo, .exchange, .hero-copy :is(p, .actions)")].map(
        (element) => element.getBoundingClientRect(),
      );
      const clear = (x1: number, y1: number, x2: number, y2: number) =>
        covers.every(
          ({ left, right, top, bottom }) =>
            Math.max(x1, x2) < left - box.left ||
            Math.min(x1, x2) > right - box.left ||
            Math.max(y1, y2) < top - box.top ||
            Math.min(y1, y2) > bottom - box.top,
        );

      const open = columns.flatMap((x) => rows.filter((y) => clear(x, y, x, y)).map((y) => [x, y]));
      const [x1, y1] = pick(open) ?? [0, 0];
      const routes = open
        .filter(([x, y]) => Math.abs(x - x1) + Math.abs(y - y1) >= 3 * cell)
        .flatMap(([x2, y2]) =>
          rows
            // In one column, a detour would run back over itself.
            .filter((y) => (x1 !== x2 || y === y1) && clear(x1, y1, x1, y) && clear(x1, y, x2, y) && clear(x2, y, x2, y2))
            .map((y) => ({ x2, y2, y })),
        );
      if (!routes.length) {
        timer = window.setTimeout(run, 1000);
        return;
      }
      const { x2, y2, y } = pick(routes);

      const route = `M${x1} ${y1}V${y}H${x2}V${y2}`;
      link.setAttribute("d", route);
      streak.setAttribute("d", route);
      points.setAttribute("d", `M${x1} ${y1}h0M${x2} ${y2}h0`);

      // Four times the distance takes twice as long, so a longer streak is faster.
      const length = streak.getTotalLength();
      const duration = 55 * Math.sqrt(length);
      const tail = Math.min(160, length / 2);
      const [fadeIn, fadeOut] = [300, 400];
      const total = fadeIn + duration + fadeOut;
      streak.style.strokeDasharray = `${tail} ${length + tail}`;
      streak.animate([{ strokeDashoffset: tail }, { strokeDashoffset: -length }], {
        delay: fadeIn,
        duration,
        easing: "ease-in-out",
        fill: "both",
      });
      svg.animate(
        [{ opacity: 0 }, { opacity: 1, offset: fadeIn / total }, { opacity: 1, offset: 1 - fadeOut / total }, { opacity: 0 }],
        total,
      ).onfinish = () => {
        timer = window.setTimeout(run, 1500 + Math.random() * 2000);
      };
    }

    return () => {
      window.clearTimeout(timer);
      svg.getAnimations({ subtree: true }).forEach((animation) => animation.cancel());
    };
  }, []);

  return (
    <svg aria-hidden="true" className="lattice-streaks" ref={ref}>
      <path className="link" />
      <path />
      <path className="node" />
    </svg>
  );
}
