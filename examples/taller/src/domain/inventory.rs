use super::shared::*;
use super::Outcome;
use serde_json::{json, Value};
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    let previous = if kind == "save_inventory" {
        0
    } else {
        find(s, "inventory", number(v, "id", 1, i64::MAX)?)?["quantity"]
            .as_i64()
            .unwrap()
    };
    let (source, default_reason) = match kind {
        "save_inventory" => ("initial", "Stock inicial"),
        "update_inventory" => ("correction", "Corrección de existencias"),
        _ => ("manual", "Ajuste manual"),
    };
    let reason = if v.get("reason").is_some() {
        text(v, "reason", 2, 240)?
    } else {
        default_reason.into()
    };
    let item = match kind {
        "update_inventory" => {
            let id = number(v, "id", 1, i64::MAX)?;
            find(s, "inventory", id)?;
            let sku = text(v, "sku", 1, 40)?.to_uppercase();
            if rows(s, "inventory")
                .iter()
                .any(|i| i["id"] != id && i["sku"] == sku)
            {
                return Err((409, "La referencia ya existe".into()));
            }
            let value = json!({"id":id,"sku":sku,"name":text(v,"name",2,120)?,"quantity":number(v,"quantity",0,100000)?,"min_stock":number(v,"min_stock",0,100000)?,"price_cents":number(v,"price_cents",0,100000000)?});
            change(s, "inventory", id, value.clone());
            value
        }
        "save_inventory" => {
            let sku = text(v, "sku", 1, 40)?.to_uppercase();
            if rows(s, "inventory").iter().any(|i| i["sku"] == sku) {
                return Err((409, "La referencia ya existe".into()));
            }
            add(
                s,
                "inventory",
                json!({"sku":sku,"name":text(v,"name",2,120)?,"quantity":number(v,"quantity",0,100000)?,"min_stock":number(v,"min_stock",0,100000)?,"price_cents":number(v,"price_cents",0,100000000)?}),
            )
        }
        "adjust_stock" => {
            let id = number(v, "id", 1, i64::MAX)?;
            let mut i = find(s, "inventory", id)?;
            let qty = i["quantity"].as_i64().unwrap() + number(v, "delta", -100000, 100000)?;
            if !(0..=100000).contains(&qty) {
                return Err((409, "El stock resultante no es válido".into()));
            }
            i["quantity"] = json!(qty);
            change(s, "inventory", id, i.clone());
            i
        }
        _ => return Err(fail("Acción no reconocida")),
    };
    let delta = item["quantity"].as_i64().unwrap() - previous;
    if delta != 0 {
        record_movement(s, &item, delta, source, &reason, None);
    }
    Ok(item)
}

pub(super) fn record_movement(
    s: &mut Value,
    item: &Value,
    delta: i64,
    source: &str,
    reason: &str,
    purchase_order_id: Option<i64>,
) {
    add(
        s,
        "stock_movements",
        json!({"inventory_id":item["id"],"sku":item["sku"],"item_name":item["name"],"delta":delta,"balance":item["quantity"],"source":source,"reason":reason,"purchase_order_id":purchase_order_id,"created_at":chrono::Utc::now().to_rfc3339()}),
    );
}
