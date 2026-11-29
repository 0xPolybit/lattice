# shop

A small online shop.

Version `0.1.0`. Namespace `https://example.org/shop#`.

## Enums

### OrderStatus

Values: `pending`, `paid`, `shipped`, `cancelled`.

## Classes

### Customer

A person or company that buys from the shop.

- Also called client, buyer.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `name` | string | yes | no |  |  |
| `email` | string | yes | no | pattern `^[^@]+@[^@]+$`; unique |  |

### Product

Something the shop sells.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `sku` | string | yes | no | unique |  |
| `price` | decimal | yes | no | min `0`; unit EUR |  |

### Order

A purchase made by one customer.

| Attribute | Type | Required | Many | Constraints | Description |
|---|---|---|---|---|---|
| `placed_at` | datetime | yes | no |  |  |
| `status` | OrderStatus | yes | no |  |  |

| Relation | Target | Required | Many | Inverse | Description |
|---|---|---|---|---|---|
| `customer` | Customer | yes | no |  |  |
| `items` | Product | no | yes |  |  |
