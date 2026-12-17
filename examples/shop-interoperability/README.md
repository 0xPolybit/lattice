# Shop interoperability

This example uses the public Product and Offer class IRIs in a small shop schema. The local ontology adds the shop's SKU, price, and item rules. The [locked profile](ontology.lock.json) pins the exact bytes of the two imported term declarations.

The profile references the [Schema.org 30.1 release](https://schema.org/docs/releases.html), specifically [Product](https://schema.org/Product) and [Offer](https://schema.org/Offer). Schema.org publishes its vocabulary under [CC BY-SA 3.0](https://schema.org/docs/terms.html). The local profile contains the two identifiers and Lattice declarations. It does not bundle the upstream vocabulary or its definitions. The shop rules are application rules written for this example.

With Lattice installed, run these commands in this example directory:

```sh
lattice check
lattice import products.csv --as ShopProduct --id-column id
lattice import offers.json --as ShopOffer --id-column id
lattice check-data
lattice export owl
```

The commands validate the pinned import, load a product and its offer, and emit the resolved ontology as Turtle. Commit lock updates alongside imports. Use `lattice lock` to record an intentional change to the profile.

The automated check runs in a temporary copy and uses RDFLib 7.6.0 to read the Turtle. It checks that both imported IRIs are OWL classes and that the shop classes inherit from them. Adding an optional field passes the compatibility and record checks. Raising the minimum price above the existing offer fails both checks. The OWL export describes the schema rather than the imported record instances.

With RDFLib 7.6.0 installed, run from the repository root with the path to a built CLI:

```sh
python -B scripts/test_shop_interoperability.py --binary /path/to/lattice
```

The same script runs against the freshly installed CLI in Windows core CI. Independent developer walkthroughs are tracked in the [roadmap](../../docs/29-ontology-ecosystem-roadmap.md).

For JSON-LD record export and the expected graph, see the [shop JSON-LD prototype](../../docs/30-interoperability-contracts.md#json-ld-11-record-projection).
