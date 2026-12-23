import type { ReactNode } from "react";

/** Quiet drawings for the feature cards. Their colours are classes in index.css. */
function Art({ children }: { children: ReactNode }) {
  return <svg aria-hidden="true" className="art" viewBox="0 0 360 200">{children}</svg>;
}

const Chip = ({ x, y, on = false }: { x: number; y: number; on?: boolean }) => (
  <g transform={`translate(${x} ${y})`}>
    <g className={on ? undefined : "pop second"}>
      <rect className={on ? "sheet on" : "sheet"} height="32" rx="10" width="92" x="-46" y="-16" />
      <rect className={on ? "accent" : "line"} height="10" rx="3" width="10" x="-34" y="-5" />
      <rect className="line" height="6" rx="3" width="42" x="-16" y="-3" />
    </g>
  </g>
);

export const GraphArt = () => (
  <Art>
    <path className="link" d="M180 100 78 48M180 100 282 48M180 100 78 152M180 100 282 152" pathLength="4" />
    <Chip x={78} y={48} /><Chip x={282} y={48} /><Chip x={78} y={152} /><Chip x={282} y={152} />
    <Chip on x={180} y={100} />
  </Art>
);

export const ReviewArt = () => (
  <Art>
    <rect className="sheet" height="136" rx="14" width="200" x="80" y="32" />
    <rect className="line" height="6" rx="3" width="92" x="100" y="54" />
    <rect className="line" height="6" rx="3" width="126" x="100" y="74" />
    <rect className="wash grow" height="20" width="200" x="80" y="88" />
    <rect className="accent grow second" height="6" rx="3" width="110" x="100" y="95" />
    <rect className="line" height="6" rx="3" width="74" x="100" y="116" />
    <rect className="line" height="18" rx="6" width="44" x="164" y="136" />
    <rect className="accent pop third" height="18" rx="6" width="50" x="214" y="136" />
  </Art>
);

export const AskArt = () => (
  <Art>
    <rect className="sheet" height="100" rx="18" width="248" x="56" y="50" />
    {[72, 148].map((x) => (
      <g className={x === 72 ? "pop" : "pop second"} key={x}>
        <rect className="wash" height="24" rx="8" width="68" x={x} y="66" />
        <rect className="accent" height="8" rx="2.5" width="8" x={x + 9} y="74" />
        <rect className="line" height="6" rx="3" width="34" x={x + 24} y="75" />
      </g>
    ))}
    <rect className="line grow second" height="6" rx="3" width="120" x="76" y="106" />
    <g className="pop third">
      <rect className="accent" height="26" rx="9" width="26" x="264" y="110" />
      <path className="arrow" d="m272 122 5-5 5 5m-5-5v12" />
    </g>
  </Art>
);
