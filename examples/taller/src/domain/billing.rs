use super::shared::*;
use super::Outcome;
use serde_json::{json, Value};
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    Ok(match kind {
        "create_invoice" => {
            let oid = number(v, "order_id", 1, i64::MAX)?;
            let o = find(s, "orders", oid)?;
            if !["listo", "entregado"].contains(&o["status"].as_str().unwrap_or("")) {
                return Err((409, "La orden aún no está lista".into()));
            }
            if rows(s, "invoices").iter().any(|i| i["order_id"] == oid) {
                return Err((409, "Esta orden ya tiene un documento de cobro".into()));
            }
            super::order_materials::ensure_consumed(&o)?;
            let car = find(s, "vehicles", o["vehicle_id"].as_i64().unwrap())?;
            let subtotal = o["estimate_cents"].as_i64().unwrap();
            let tax = (subtotal * 21 + 50) / 100;
            let document_number = format!("NX-{}-{}", &today()[..4], s["next_id"]);
            add(
                s,
                "invoices",
                json!({"order_id":oid,"customer_id":car["customer_id"],"number":document_number,"subtotal_cents":subtotal,"tax_cents":tax,"total_cents":subtotal+tax,"paid":false,"date":today(),"pricing_mode":o["pricing_mode"],"labor_cents":o["labor_cents"],"parts":o["parts"],"order_title":o["title"]}),
            )
        }
        "pay_invoice" => {
            let id = number(v, "id", 1, i64::MAX)?;
            let mut i = find(s, "invoices", id)?;
            if i["paid"] == true {
                return Err((409, "El cobro ya está registrado".into()));
            }
            i["paid"] = json!(true);
            i["paid_date"] = json!(today());
            change(s, "invoices", id, i.clone());
            i
        }
        _ => return Err(fail("Acción no reconocida")),
    })
}
