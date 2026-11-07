use super::shared::*;
use super::Outcome;
use serde_json::{json, Value};
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    Ok(match kind {
        "save_service" => {
            let id = if v.get("id").is_some() {
                let id = number(v, "id", 1, i64::MAX)?;
                find(s, "services", id)?;
                Some(id)
            } else {
                None
            };
            let duration = number(v, "duration", 30, 90)?;
            if ![30, 60, 90].contains(&duration) {
                return Err(fail("Duración no válida: elige 30, 60 o 90 minutos"));
            }
            let active = v["active"]
                .as_bool()
                .ok_or_else(|| fail("Estado de servicio no válido"))?;
            let icon = text(v, "icon", 1, 30)?;
            if !["wrench", "circle-dot", "scan-line", "shield-check"].contains(&icon.as_str()) {
                return Err(fail("Icono de servicio no válido"));
            }
            let mut value = json!({"name":text(v,"name",2,100)?,"description":text(v,"description",5,240)?,"duration":duration,"price_cents":number(v,"price_cents",0,100000000)?,"icon":icon,"active":active});
            if let Some(id) = id {
                value["id"] = json!(id);
                change(s, "services", id, value.clone());
                value
            } else {
                add(s, "services", value)
            }
        }
        "save_technician" => {
            let id = if v.get("id").is_some() {
                let id = number(v, "id", 1, i64::MAX)?;
                find(s, "technicians", id)?;
                Some(id)
            } else {
                None
            };
            let active = v["active"]
                .as_bool()
                .ok_or_else(|| fail("Estado de técnico no válido"))?;
            if !active
                && id.is_some_and(|id| {
                    rows(s, "orders").iter().any(|o| {
                        o["technician_id"] == id
                            && ["pendiente", "en_curso"]
                                .contains(&o["status"].as_str().unwrap_or(""))
                    })
                })
            {
                return Err((409,"Reasigna o termina las órdenes pendientes y en curso antes de desactivar al técnico".into()));
            }
            let color = text(v, "color", 1, 20)?;
            if !["orange", "purple", "blue", "green"].contains(&color.as_str()) {
                return Err(fail("Color de técnico no válido"));
            }
            let mut value = json!({"name":text(v,"name",2,100)?,"role":text(v,"role",2,80)?,"color":color,"active":active});
            if let Some(id) = id {
                value["id"] = json!(id);
                change(s, "technicians", id, value.clone());
                value
            } else {
                add(s, "technicians", value)
            }
        }
        _ => return Err(fail("Acción no reconocida")),
    })
}
