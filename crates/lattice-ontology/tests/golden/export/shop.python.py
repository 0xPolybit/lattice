"Models for the shop design, version 0.1.0, written by lattice export python."

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime
from decimal import Decimal
from enum import Enum


class OrderStatus(str, Enum):
    pending = "pending"
    paid = "paid"
    shipped = "shipped"
    cancelled = "cancelled"


@dataclass(kw_only=True)
class Customer:
    "A person or company that buys from the shop."

    name: str
    # Unique: no two records may share a value.
    email: str


@dataclass(kw_only=True)
class Product:
    "Something the shop sells."

    # Unique: no two records may share a value.
    sku: str
    price: Decimal


@dataclass(kw_only=True)
class Order:
    "A purchase made by one customer."

    placed_at: datetime
    status: OrderStatus
    # The identifier of a Customer record.
    customer: str
    # The identifier of a Product record.
    items: list[str] = field(default_factory=list)
