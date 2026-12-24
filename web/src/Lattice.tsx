import type { PointerEvent } from "react";

/** Moves the orange light on the lattice to the pointer. The lattice itself is `.lattice` in index.css. */
export function light({ clientX, clientY, currentTarget }: PointerEvent<HTMLElement>) {
  const box = currentTarget.getBoundingClientRect();
  currentTarget.style.setProperty("--x", `${clientX - box.left}px`);
  currentTarget.style.setProperty("--y", `${clientY - box.top}px`);
}

/** Two links on the lattice, in the margins of the first screen. x = 0 is the middle, and a cell is 60 wide. */
export const LatticeLinks = () => (
  <svg aria-hidden="true" className="lattice-links">
    <path className="cell" d="M-720 240h60v60h-60zM-780 360h60v60h-60zM660 120h60v60h-60zM720 360h60v60h-60z" />
    <path className="link" d="M-660 180V300H-720V480" pathLength="1" />
    <path className="link" d="M720 120V240H660V420" pathLength="1" />
    <path className="node" d="M-660 180h0M-720 480h0M660 420h0M720 120h0" />
  </svg>
);
