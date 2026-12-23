import { useId, useRef, type ReactNode } from "react";
import Icon from "./icons";

/** The less used actions of an item, behind one button. The browser closes it on Escape or a click elsewhere. */
export default function Menu({ label, children }: { label: string; children: ReactNode }) {
  const id = useId();
  const panel = useRef<HTMLDivElement>(null);
  return (
    <>
      <button aria-label={label} className="icon-button" popoverTarget={id} title={label} type="button" onClick={(event) => {
        const at = event.currentTarget.getBoundingClientRect();
        const style = panel.current!.style;
        const above = at.bottom > window.innerHeight * 0.7;
        style.right = `${document.documentElement.clientWidth - at.right}px`;
        style.top = above ? "auto" : `${at.bottom + 4}px`;
        style.bottom = above ? `${window.innerHeight - at.top + 4}px` : "auto";
      }}>
        <Icon name="dots-three" />
      </button>
      <div className="menu" id={id} onClick={() => panel.current?.hidePopover()} popover="auto" ref={panel}>
        {children}
      </div>
    </>
  );
}
