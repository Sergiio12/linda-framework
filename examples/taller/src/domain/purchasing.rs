//! Supplier and purchase-order lifecycle. All receipt lines are checked before stock changes.
use super::inventory::{record_movement, MovementOrigin};
use super::shared::*;
use super::Outcome;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX_TOTAL: i64 = 100_000_000;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LineInput {
    inventory_id: i64,
    quantity: i64,
    unit_cost_cents: i64,
}
fn lines(s: &Value, v: &Value) -> Result<(Value, i64), (u16, String)> {
    let inputs: Vec<LineInput> = serde_json::from_value(v["lines"].clone())
        .map_err(|_| fail("Líneas de pedido no válidas"))?;
    if inputs.is_empty() || inputs.len() > 25 {
        return Err(fail("El pedido debe tener entre 1 y 25 referencias"));
    }
    let mut ids = HashSet::new();
    let mut result = Vec::new();
    let mut total = 0_i64;
    for line in inputs {
        if line.inventory_id < 1
            || !ids.insert(line.inventory_id)
            || !(1..=100000).contains(&line.quantity)
            || !(0..=MAX_TOTAL).contains(&line.unit_cost_cents)
        {
            return Err(fail(
                "Referencias repetidas, cantidades o costes no válidos",
            ));
        }
        let item = find(s, "inventory", line.inventory_id)?;
        total = total
            .checked_add(
                line.quantity
                    .checked_mul(line.unit_cost_cents)
                    .ok_or_else(|| fail("Importe de pedido demasiado alto"))?,
            )
            .filter(|total| *total <= MAX_TOTAL)
            .ok_or_else(|| fail("Importe de pedido demasiado alto"))?;
        result.push(json!({"inventory_id":line.inventory_id,"sku":item["sku"],"name":item["name"],"quantity":line.quantity,"unit_cost_cents":line.unit_cost_cents}));
    }
    Ok((json!(result), total))
}
fn save_supplier(s: &mut Value, v: &Value) -> Outcome {
    let id = if v.get("id").is_some() {
        let id = number(v, "id", 1, i64::MAX)?;
        find(s, "suppliers", id)?;
        Some(id)
    } else {
        None
    };
    let active = v["active"]
        .as_bool()
        .ok_or_else(|| fail("Estado de proveedor no válido"))?;
    if !active
        && id.is_some_and(|id| {
            rows(s, "purchase_orders").iter().any(|p| {
                p["supplier_id"] == id
                    && ["borrador", "pedido"].contains(&p["status"].as_str().unwrap_or(""))
            })
        })
    {
        return Err((
            409,
            "Termina o cancela los pedidos abiertos antes de desactivar al proveedor".into(),
        ));
    }
    let mut supplier = json!({"name":text(v,"name",2,100)?,"phone":phone(v)?,"email":email(v)?,"address":text(v,"address",5,180)?,"notes":notes(v)?,"active":active});
    if let Some(id) = id {
        supplier["id"] = json!(id);
        change(s, "suppliers", id, supplier.clone());
        Ok(supplier)
    } else {
        Ok(add(s, "suppliers", supplier))
    }
}
fn save_order(s: &mut Value, v: &Value) -> Outcome {
    let old = if v.get("id").is_some() {
        Some(find(s, "purchase_orders", number(v, "id", 1, i64::MAX)?)?)
    } else {
        None
    };
    if old.as_ref().is_some_and(|p| p["status"] != "borrador") {
        return Err((409, "Solo se pueden editar pedidos en borrador".into()));
    }
    let supplier = find(s, "suppliers", number(v, "supplier_id", 1, i64::MAX)?)?;
    if supplier["active"] != true {
        return Err((409, "Selecciona un proveedor activo".into()));
    }
    let (lines, total) = lines(s, v)?;
    let mut order = json!({"supplier_id":supplier["id"],"supplier_name":supplier["name"],"lines":lines,"total_cents":total,"notes":notes(v)?,"status":"borrador","date":today()});
    if let Some(old) = old {
        order["id"] = old["id"].clone();
        order["number"] = old["number"].clone();
        order["date"] = old["date"].clone();
        change(
            s,
            "purchase_orders",
            old["id"].as_i64().unwrap(),
            order.clone(),
        );
        Ok(order)
    } else {
        order["number"] = json!(format!("PC-{}-{}", &today()[..4], s["next_id"]));
        Ok(add(s, "purchase_orders", order))
    }
}
fn set_status(s: &mut Value, v: &Value) -> Outcome {
    let id = number(v, "id", 1, i64::MAX)?;
    let mut order = find(s, "purchase_orders", id)?;
    let target = text(v, "status", 1, 20)?;
    if !matches!(
        (order["status"].as_str().unwrap_or(""), target.as_str()),
        ("borrador", "pedido" | "cancelado") | ("pedido", "recibido" | "cancelado")
    ) {
        return Err((409, "Transición de pedido no permitida".into()));
    }
    if target == "pedido"
        && find(s, "suppliers", order["supplier_id"].as_i64().unwrap())?["active"] != true
    {
        return Err((409, "Selecciona un proveedor activo".into()));
    }
    if target == "recibido" {
        let mut changes = Vec::new();
        for line in order["lines"].as_array().unwrap() {
            let mut item = find(s, "inventory", line["inventory_id"].as_i64().unwrap())?;
            let delta = line["quantity"].as_i64().unwrap();
            let balance = item["quantity"].as_i64().unwrap() + delta;
            if !(0..=100000).contains(&balance) {
                return Err((
                    409,
                    "La recepción supera el stock máximo de una referencia".into(),
                ));
            }
            item["quantity"] = json!(balance);
            changes.push((item, delta));
        }
        for (item, delta) in changes {
            change(s, "inventory", item["id"].as_i64().unwrap(), item.clone());
            record_movement(
                s,
                &item,
                delta,
                MovementOrigin::Purchase(id),
                &format!("Recepción {}", order["number"].as_str().unwrap_or("")),
            );
        }
        order["received_date"] = json!(today());
    }
    order["status"] = json!(target);
    change(s, "purchase_orders", id, order.clone());
    Ok(order)
}
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    match kind {
        "save_supplier" => save_supplier(s, v),
        "save_purchase_order" => save_order(s, v),
        "set_purchase_status" => set_status(s, v),
        _ => Err(fail("Acción no reconocida")),
    }
}

/// Validate only the new purchasing fields, not every historical workshop field.
pub(super) fn validate_state(s: &Value) -> Result<(), String> {
    for collection in ["suppliers", "purchase_orders", "stock_movements"] {
        let mut ids = HashSet::new();
        for row in s[collection]
            .as_array()
            .ok_or("Colección de compras no válida")?
        {
            let id = row["id"]
                .as_i64()
                .filter(|id| *id > 0)
                .ok_or("Identificador de compras no válido")?;
            if !row.is_object() || !ids.insert(id) {
                return Err("Identificadores de compras duplicados".into());
            }
        }
    }
    for supplier in rows(s, "suppliers") {
        for result in [
            text(supplier, "name", 2, 100),
            phone(supplier),
            email(supplier),
            text(supplier, "address", 5, 180),
            notes(supplier),
        ] {
            result.map_err(|(_, message)| message)?;
        }
        if supplier["active"].as_bool().is_none() {
            return Err("Proveedor persistido no válido".into());
        }
    }
    let valid_date = |v: &Value| {
        v.as_str().is_some_and(|date| {
            chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .is_ok_and(|d| d.format("%Y-%m-%d").to_string() == date)
        })
    };
    for order in rows(s, "purchase_orders") {
        if !rows(s, "suppliers")
            .iter()
            .any(|p| p["id"] == order["supplier_id"])
            || !["borrador", "pedido", "recibido", "cancelado"]
                .contains(&order["status"].as_str().unwrap_or(""))
            || order["number"].as_str().is_none()
            || order["supplier_name"].as_str().is_none()
            || !valid_date(&order["date"])
            || (order["status"] == "recibido" && !valid_date(&order["received_date"]))
        {
            return Err("Pedido persistido no válido".into());
        }
        let lines = order["lines"]
            .as_array()
            .filter(|l| !l.is_empty() && l.len() <= 25)
            .ok_or("Líneas persistidas no válidas")?;
        let mut ids = HashSet::new();
        let mut total = 0_i64;
        for line in lines {
            let id = number(line, "inventory_id", 1, i64::MAX).map_err(|(_, e)| e)?;
            let quantity = number(line, "quantity", 1, 100000).map_err(|(_, e)| e)?;
            let cost = number(line, "unit_cost_cents", 0, MAX_TOTAL).map_err(|(_, e)| e)?;
            if !ids.insert(id)
                || !rows(s, "inventory").iter().any(|i| i["id"] == id)
                || line["sku"].as_str().is_none()
                || line["name"].as_str().is_none()
            {
                return Err("Referencia de pedido no válida".into());
            }
            total = total
                .checked_add(quantity * cost)
                .filter(|t| *t <= MAX_TOTAL)
                .ok_or("Importe persistido no válido")?;
        }
        if order["total_cents"] != total {
            return Err("Total de pedido inconsistente".into());
        }
    }
    for movement in rows(s, "stock_movements") {
        if !rows(s, "inventory")
            .iter()
            .any(|i| i["id"] == movement["inventory_id"])
            || !movement["delta"]
                .as_i64()
                .is_some_and(|d| d != 0 && (-100000..=100000).contains(&d))
            || !movement["balance"]
                .as_i64()
                .is_some_and(|b| (0..=100000).contains(&b))
            || !["initial", "manual", "correction", "purchase", "work_order"]
                .contains(&movement["source"].as_str().unwrap_or(""))
            || !movement["created_at"]
                .as_str()
                .is_some_and(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).is_ok())
            || movement["sku"].as_str().is_none()
            || movement["item_name"].as_str().is_none()
            || movement["reason"].as_str().is_none()
        {
            return Err("Movimiento persistido no válido".into());
        }
        if movement["source"] == "purchase"
            && !rows(s, "purchase_orders")
                .iter()
                .any(|p| p["id"] == movement["purchase_order_id"] && p["status"] == "recibido")
        {
            return Err("Recepción sin pedido recibido".into());
        }
    }
    Ok(())
}
