import { Tabs as Base } from "@base-ui/react/tabs";
import type { ReactNode } from "react";

export function Tabs({ label, items }: { label: string; items: { name: string; content: ReactNode }[] }) {
  return (
    <Base.Root defaultValue={items[0].name}>
      <Base.List aria-label={label} className="mb-3 inline-flex gap-1 rounded-full border border-border bg-card p-1">
        {items.map(({ name }) => (
          <Base.Tab
            className="press cursor-pointer rounded-full border-0 bg-transparent px-4 py-1.5 text-sm font-semibold text-muted-foreground data-[active]:bg-secondary data-[active]:text-foreground"
            key={name}
            value={name}
          >
            {name}
          </Base.Tab>
        ))}
      </Base.List>
      {items.map(({ name, content }) => (
        <Base.Panel key={name} value={name}>
          {content}
        </Base.Panel>
      ))}
    </Base.Root>
  );
}
