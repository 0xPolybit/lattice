/** Models for the shop design, version 0.1.0, written by lattice export typescript. */

export type OrderStatus =
  | "pending"
  | "paid"
  | "shipped"
  | "cancelled";

/** A person or company that buys from the shop. */
export interface Customer {
  name: string;
  /** Unique: no two records may share a value. */
  email: string;
}

/** Something the shop sells. */
export interface Product {
  /** Unique: no two records may share a value. */
  sku: string;
  price: number;
}

/** A purchase made by one customer. */
export interface Order {
  placed_at: string;
  status: OrderStatus;
  /** The identifier of a Customer record. */
  customer: string;
  /** The identifier of a Product record. */
  items?: string[];
}
