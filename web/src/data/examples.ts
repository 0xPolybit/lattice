import markdown from "../../../crates/lattice-ontology/tests/golden/export/shop.md?raw";
import owl from "../../../crates/lattice-ontology/tests/golden/export/shop.owl.ttl?raw";
import python from "../../../crates/lattice-ontology/tests/golden/export/shop.python.py?raw";
import shacl from "../../../crates/lattice-ontology/tests/golden/export/shop.shacl.ttl?raw";
import jsonSchema from "../../../crates/lattice-ontology/tests/golden/export/shop.schema.json?raw";
import typescript from "../../../crates/lattice-ontology/tests/golden/export/shop.typescript.ts?raw";
import yaml from "../../../examples/shop/ontology.yaml?raw";

export const examples = [
  { id: "yaml", name: "YAML", file: "examples/shop/ontology.yaml", language: "yaml", code: yaml },
  { id: "owl", name: "OWL", file: "shop.owl.ttl", language: "turtle", code: owl },
  { id: "shacl", name: "SHACL", file: "shop.shacl.ttl", language: "turtle", code: shacl },
  { id: "jsonschema", name: "JSON Schema", file: "shop.schema.json", language: "json", code: jsonSchema },
  { id: "python", name: "Python", file: "shop.python.py", language: "python", code: python },
  { id: "typescript", name: "TypeScript", file: "shop.typescript.ts", language: "typescript", code: typescript },
  { id: "markdown", name: "Markdown", file: "shop.md", language: "markdown", code: markdown },
] as const;
