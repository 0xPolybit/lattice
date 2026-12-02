export default function SchemaGraph() {
  return (
    <div className="schema-figure" data-ui="schema-example">
      <svg
        aria-labelledby="schema-title schema-description"
        className="schema-graph schema-graph-desktop"
        role="img"
        viewBox="0 0 760 500"
      >
        <title id="schema-title">The shop example ontology</title>
        <desc id="schema-description">
          Order connects to Customer and Product. Its status uses the OrderStatus enum.
        </desc>
        <defs>
          <marker
            id="arrow"
            markerHeight="8"
            markerWidth="8"
            orient="auto"
            refX="6"
            refY="4"
            viewBox="0 0 8 8"
          >
            <path d="M1 1l5 3-5 3" fill="none" stroke="currentColor" strokeWidth="1.4" />
          </marker>
        </defs>
        <g className="schema-edges">
          <path className="schema-edge" d="M300 216H174" markerEnd="url(#arrow)" />
          <path className="schema-edge" d="M460 216h126" markerEnd="url(#arrow)" />
          <path className="schema-edge" d="M380 300v93" markerEnd="url(#arrow)" />
        </g>
        <g className="schema-edge-labels">
          <text x="222" y="199">customer</text>
          <text textAnchor="middle" x="517" y="191">
            <tspan x="517">items</tspan>
            <tspan dy="14" x="517">(many)</tspan>
          </text>
          <text x="397" y="352">status</text>
        </g>
        <g className="schema-node schema-node-customer">
          <rect height="126" rx="2" width="190" x="16" y="154" />
          <text className="schema-node-name" x="38" y="192">Customer</text>
          <text className="schema-node-type" x="38" y="228">name, email</text>
        </g>
        <g className="schema-node schema-node-order">
          <rect height="146" rx="2" width="200" x="280" y="154" />
          <text className="schema-node-name" x="305" y="195">Order</text>
          <text className="schema-node-type" x="305" y="231">placed_at, status</text>
          <text className="schema-node-type" x="305" y="260">customer, items</text>
        </g>
        <g className="schema-node schema-node-product">
          <rect height="126" rx="2" width="190" x="554" y="154" />
          <text className="schema-node-name" x="576" y="192">Product</text>
          <text className="schema-node-type" x="576" y="228">sku, price</text>
        </g>
        <g className="schema-node schema-node-enum">
          <rect height="70" rx="2" width="190" x="285" y="390" />
          <text className="schema-node-name schema-node-name-small" x="305" y="421">OrderStatus</text>
          <text className="schema-node-type" x="305" y="444">pending, paid, shipped</text>
        </g>
      </svg>
      <svg
        aria-labelledby="mobile-schema-title mobile-schema-description"
        className="schema-graph schema-graph-mobile"
        role="img"
        viewBox="0 0 390 650"
      >
        <title id="mobile-schema-title">The shop example ontology</title>
        <desc id="mobile-schema-description">
          Order connects to Customer and Product. Its status uses the OrderStatus enum.
        </desc>
        <defs>
          <marker
            id="mobile-arrow"
            markerHeight="8"
            markerWidth="8"
            orient="auto"
            refX="6"
            refY="4"
            viewBox="0 0 8 8"
          >
            <path d="M1 1l5 3-5 3" fill="none" stroke="currentColor" strokeWidth="1.4" />
          </marker>
        </defs>
        <g className="schema-edges">
          <path className="schema-edge" d="M195 240v-108" markerEnd="url(#mobile-arrow)" />
          <path className="schema-edge" d="M195 370v140" markerEnd="url(#mobile-arrow)" />
        </g>
        <g className="schema-edge-labels">
          <text x="207" y="198">customer</text>
          <text x="207" y="458">items (many)</text>
        </g>
        <g className="schema-node schema-node-customer">
          <rect height="100" rx="2" width="330" x="30" y="25" />
          <text className="schema-node-name" x="54" y="66">Customer</text>
          <text className="schema-node-type" x="54" y="96">name, email</text>
        </g>
        <g className="schema-node schema-node-order">
          <rect height="130" rx="2" width="330" x="30" y="240" />
          <text className="schema-node-name" x="54" y="279">Order</text>
          <text className="schema-node-type" x="54" y="316">placed_at, status: OrderStatus</text>
          <text className="schema-node-type" x="54" y="346">customer, items</text>
        </g>
        <g className="schema-node schema-node-product">
          <rect height="100" rx="2" width="330" x="30" y="520" />
          <text className="schema-node-name" x="54" y="561">Product</text>
          <text className="schema-node-type" x="54" y="591">sku, price</text>
        </g>
      </svg>
      <p className="schema-caption">
        From the checked-in shop model. Select an export to inspect the generated file.
      </p>
    </div>
  );
}
