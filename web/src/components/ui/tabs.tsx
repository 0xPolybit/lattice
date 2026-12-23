import { Tabs as Base } from "@base-ui/react/tabs";
import type { ReactNode } from "react";

export function Tabs({ label, items }: { label: string; items: { name: string; content: ReactNode }[] }) {
  return (
    <Base.Root defaultValue={items[0].name}>
      <Base.List aria-label={label} className="relative isolate mb-3 inline-flex gap-0.5 rounded-xl bg-secondary p-0.5">
        {items.map(({ name }) => (
          <Base.Tab
            className="press cursor-pointer rounded-[10px] border-0 bg-transparent px-3 py-1 text-sm font-semibold text-muted-foreground transition-[color,scale] data-[active]:text-foreground"
            key={name}
            value={name}
          >
            {name}
          </Base.Tab>
        ))}
        <Base.Indicator className="absolute inset-y-0.5 left-[var(--active-tab-left)] -z-10 w-[var(--active-tab-width)] rounded-[10px] bg-[light-dark(#fff,#353535)] transition-[left,width] duration-200 ease-[var(--motion-out)]" />
      </Base.List>
      {items.map(({ name, content }) => (
        <Base.Panel key={name} value={name}>
          {content}
        </Base.Panel>
      ))}
    </Base.Root>
  );
}
