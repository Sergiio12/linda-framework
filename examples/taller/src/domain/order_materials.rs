//! Frozen sale-price breakdowns and explicit, one-time material consumption.
use super::inventory::{record_movement, MovementOrigin};
use super::shared::*;
use super::Outcome;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
const MAX: i64 = 100_000_000;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartInput {
    inventory_id: i64,
    quantity: i64,
    unit_price_cents: i64,
}
fn editable(s: &Value, order: &Value) -> Result<(), (u16, String)> {
    if !["pendiente", "en_curso"].contains(&order["status"].as_str().unwrap_or(""))
        || rows(s, "invoices")
            .iter()
            .any(|i| i["order_id"] == order["id"])
    {
        return Err((409, "La orden está cerrada o facturada".into()));
    }
    Ok(())
}
pub(super) fn ensure_consumed(order: &Value) -> Result<(), (u16, String)> {
    if order["parts"]
        .as_array()
        .is_some_and(|parts| !parts.is_empty())
        && order["materials_consumed"] != true
    {
        return Err((
            409,
            "Registra el consumo de materiales antes de terminar la orden".into(),
        ));
    }
    Ok(())
}
fn save(s: &mut Value, v: &Value) -> Outcome {
    let id = number(v, "id", 1, i64::MAX)?;
    let mut order = find(s, "orders", id)?;
    editable(s, &order)?;
    if order["materials_consumed"] == true {
        return Err((409, "El desglose está bloqueado después del consumo".into()));
    }
    let labor = number(v, "labor_cents", 0, MAX)?;
    let input: Vec<PartInput> =
        serde_json::from_value(v["parts"].clone()).map_err(|_| fail("Materiales no válidos"))?;
    if input.len() > 25 {
        return Err(fail("El desglose admite hasta 25 referencias"));
    }
    let mut parts = Vec::new();
    let mut ids = HashSet::new();
    let mut total = labor;
    for line in input {
        if line.inventory_id < 1
            || !ids.insert(line.inventory_id)
            || !(1..=100000).contains(&line.quantity)
            || !(0..=MAX).contains(&line.unit_price_cents)
        {
            return Err(fail(
                "Referencias repetidas, cantidades o precios no válidos",
            ));
        }
        let item = find(s, "inventory", line.inventory_id)?;
        total = total
            .checked_add(line.quantity * line.unit_price_cents)
            .filter(|t| *t <= MAX)
            .ok_or_else(|| fail("El importe del desglose es demasiado alto"))?;
        parts.push(json!({"inventory_id":line.inventory_id,"sku":item["sku"],"name":item["name"],"quantity":line.quantity,"unit_price_cents":line.unit_price_cents}));
    }
    order["pricing_mode"] = json!("detailed");
    order["labor_cents"] = json!(labor);
    order["parts"] = json!(parts);
    order["estimate_cents"] = json!(total);
    change(s, "orders", id, order.clone());
    Ok(order)
}
fn consume(s: &mut Value, v: &Value) -> Outcome {
    let id = number(v, "id", 1, i64::MAX)?;
    let mut order = find(s, "orders", id)?;
    editable(s, &order)?;
    if order["status"] != "en_curso"
        || order["materials_consumed"] == true
        || !order["parts"].as_array().is_some_and(|p| !p.is_empty())
    {
        return Err((
            409,
            "Solo se pueden consumir una vez los materiales de una orden en curso".into(),
        ));
    }
    active_technician(s, order["technician_id"].as_i64().unwrap())?;
    let mut changes = Vec::new();
    for line in order["parts"].as_array().unwrap() {
        let mut item = find(s, "inventory", line["inventory_id"].as_i64().unwrap())?;
        let quantity = line["quantity"].as_i64().unwrap();
        let current = item["quantity"].as_i64().unwrap();
        if current < quantity {
            return Err((
                409,
                format!(
                    "Stock insuficiente para {}",
                    line["sku"].as_str().unwrap_or("la referencia")
                ),
            ));
        }
        item["quantity"] = json!(current - quantity);
        changes.push((item, quantity));
    }
    for (item, quantity) in changes {
        change(s, "inventory", item["id"].as_i64().unwrap(), item.clone());
        record_movement(
            s,
            &item,
            -quantity,
            MovementOrigin::WorkOrder(id),
            &format!("Consumo OT-{id}"),
        );
    }
    order["materials_consumed"] = json!(true);
    order["consumed_date"] = json!(today());
    change(s, "orders", id, order.clone());
    Ok(order)
}
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    match kind {
        "save_order_breakdown" => save(s, v),
        "consume_order_materials" => consume(s, v),
        _ => Err(fail("Acción no reconocida")),
    }
}
/// Validate v4 fields and their links; never invent historical consumption.
pub(super) fn validate_state(s: &Value) -> Result<(), String> {
    for order in rows(s, "orders") {
        let parts = order["parts"]
            .as_array()
            .filter(|p| p.len() <= 25)
            .ok_or("Materiales persistidos no válidos")?;
        let consumed = order["materials_consumed"]
            .as_bool()
            .ok_or("Estado de consumo no válido")?;
        let labor = number(order, "labor_cents", 0, MAX).map_err(|(_, e)| e)?;
        let estimate = number(order, "estimate_cents", 0, MAX).map_err(|(_, e)| e)?;
        let mut ids = HashSet::new();
        let mut total = labor;
        for part in parts {
            let id = number(part, "inventory_id", 1, i64::MAX).map_err(|(_, e)| e)?;
            let quantity = number(part, "quantity", 1, 100000).map_err(|(_, e)| e)?;
            let price = number(part, "unit_price_cents", 0, MAX).map_err(|(_, e)| e)?;
            if !ids.insert(id)
                || !rows(s, "inventory").iter().any(|i| i["id"] == id)
                || part["sku"].as_str().is_none()
                || part["name"].as_str().is_none()
            {
                return Err("Referencia de orden no válida".into());
            }
            total = total
                .checked_add(quantity * price)
                .filter(|t| *t <= MAX)
                .ok_or("Importe de orden no válido")?;
        }
        match order["pricing_mode"].as_str() {
            Some("manual") if parts.is_empty() && labor == 0 && !consumed => (),
            Some("detailed") if estimate == total => (),
            _ => return Err("Desglose de orden inconsistente".into()),
        }
        let movements: Vec<&Value> = rows(s, "stock_movements")
            .iter()
            .filter(|m| m["work_order_id"] == order["id"] && m["source"] == "work_order")
            .collect();
        if consumed {
            let date = order["consumed_date"]
                .as_str()
                .ok_or("Fecha de consumo no válida")?;
            if parts.is_empty()
                || movements.len() != parts.len()
                || !["en_curso", "listo", "entregado"]
                    .contains(&order["status"].as_str().unwrap_or(""))
                || !chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                    .is_ok_and(|d| d.format("%Y-%m-%d").to_string() == date)
            {
                return Err("Consumo de orden inconsistente".into());
            }
            for part in parts {
                if movements
                    .iter()
                    .filter(|m| {
                        m["inventory_id"] == part["inventory_id"]
                            && m["delta"].as_i64() == part["quantity"].as_i64().map(|q| -q)
                    })
                    .count()
                    != 1
                {
                    return Err("Movimiento de consumo inconsistente".into());
                }
            }
        } else if !movements.is_empty() {
            return Err("Hay consumo sin confirmar en una orden".into());
        }
        if !consumed
            && !parts.is_empty()
            && ["listo", "entregado"].contains(&order["status"].as_str().unwrap_or(""))
        {
            return Err("Orden terminada con materiales sin consumir".into());
        }
    }
    for movement in rows(s, "stock_movements") {
        if movement["source"] == "work_order" {
            if !rows(s, "orders")
                .iter()
                .any(|o| o["id"] == movement["work_order_id"] && o["materials_consumed"] == true)
                || !movement["delta"].as_i64().is_some_and(|n| n < 0)
                || !movement["purchase_order_id"].is_null()
            {
                return Err("Movimiento sin orden de consumo".into());
            }
        } else if !movement["work_order_id"].is_null() {
            return Err("Enlace de orden en un movimiento incompatible".into());
        }
    }
    Ok(())
}
