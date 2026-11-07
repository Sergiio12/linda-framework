import { add } from "./shared.mjs";
export function recordMovement(
  s,
  item,
  delta,
  source,
  reason,
  purchase_order_id,
  now,
  work_order_id = null,
) {
  return add(s, "stock_movements", {
    work_order_id,
    inventory_id: item.id,
    sku: item.sku,
    item_name: item.name,
    delta,
    balance: item.quantity,
    source,
    reason,
    purchase_order_id,
    created_at: now.toISOString(),
  });
}
