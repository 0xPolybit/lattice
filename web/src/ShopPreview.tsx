import { useState } from "react";

const records = [
  { kind: "Customer", id: "cust-ada", field: "Name", value: "Ada Lovelace" },
  { kind: "Order", id: "ord-100", field: "Status", value: "Pending" },
  { kind: "Product", id: "book-001", field: "SKU", value: "BOOK-001" },
] as const;

export default function ShopPreview() {
  const [selected, setSelected] = useState(1);
  const record = records[selected];

  return (
    <figure className="shop-preview">
      <figcaption><strong>Shop ontology</strong><code>examples/shop</code></figcaption>
      <div className="shop-preview-canvas">
        <div className="shop-relations" aria-hidden="true">
          <span><code>customer</code></span><span><code>items</code></span>
        </div>
        <div className="shop-nodes" role="group" aria-label="Inspect a shop record">
          {records.map(({ kind, id }, index) => (
            <button key={id} type="button" aria-pressed={selected === index} onClick={() => setSelected(index)}>
              <strong>{kind}</strong><code>{id}</code>
            </button>
          ))}
        </div>
        <p className="sr-only">An order links to a customer and to product items.</p>
      </div>
      <div className="shop-record" aria-live="polite">
        <span><strong>{record.kind}</strong> <code>{record.id}</code></span>
        <span>{record.field} <strong>{record.value}</strong></span>
      </div>
    </figure>
  );
}
