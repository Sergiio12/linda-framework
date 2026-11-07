use super::shared::*;
use super::Outcome;
use serde_json::{json, Value};
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    Ok(match kind {
        "update_order" => {
            let id = number(v, "id", 1, i64::MAX)?;
            let mut old = find(s, "orders", id)?;
            if !["pendiente", "en_curso"].contains(&old["status"].as_str().unwrap_or(""))
                || rows(s, "invoices").iter().any(|i| i["order_id"] == id)
            {
                return Err((
                    409,
                    "No se puede editar una orden lista, entregada o facturada".into(),
                ));
            }
            let vid = number(v, "vehicle_id", 1, i64::MAX)?;
            find(s, "vehicles", vid)?;
            let tech = number(v, "technician_id", 1, i64::MAX)?;
            active_technician(s, tech)?;
            let estimate = number(v, "estimate_cents", 0, 100000000)?;
            if old["pricing_mode"] == "detailed" && old["estimate_cents"] != estimate {
                return Err((
                    409,
                    "El importe se calcula desde el desglose de la orden".into(),
                ));
            }
            if old["materials_consumed"] == true && old["vehicle_id"] != vid {
                return Err((
                    409,
                    "No se puede cambiar el vehículo después de consumir materiales".into(),
                ));
            }
            old["vehicle_id"] = json!(vid);
            old["technician_id"] = json!(tech);
            old["title"] = json!(text(v, "title", 2, 120)?);
            old["estimate_cents"] = json!(estimate);
            old["notes"] = json!(notes(v)?);
            change(s, "orders", id, old.clone());
            old
        }
        "create_order" => {
            let vid = number(v, "vehicle_id", 1, i64::MAX)?;
            find(s, "vehicles", vid)?;
            let tech = number(v, "technician_id", 1, i64::MAX)?;
            active_technician(s, tech)?;
            add(
                s,
                "orders",
                json!({"vehicle_id":vid,"title":text(v,"title",2,120)?,"technician_id":tech,"estimate_cents":number(v,"estimate_cents",0,100000000)?,"status":"pendiente","date":today(),"notes":notes(v)?,"pricing_mode":"manual","labor_cents":0,"parts":[],"materials_consumed":false}),
            )
        }
        "set_order_status" => {
            let id = number(v, "id", 1, i64::MAX)?;
            let mut o = find(s, "orders", id)?;
            let status = text(v, "status", 1, 30)?;
            let allowed = matches!(
                (o["status"].as_str().unwrap_or(""), status.as_str()),
                ("pendiente", "en_curso") | ("en_curso", "listo") | ("listo", "entregado")
            );
            if !allowed {
                return Err((409, "Transición de estado no permitida".into()));
            }
            if status == "en_curso" {
                active_technician(s, o["technician_id"].as_i64().unwrap())?;
            }
            if status == "listo" {
                super::order_materials::ensure_consumed(&o)?;
            }
            o["status"] = json!(status);
            change(s, "orders", id, o.clone());
            o
        }
        _ => return Err(fail("Acción no reconocida")),
    })
}
