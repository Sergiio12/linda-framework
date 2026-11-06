use super::purchasing;
use serde_json::{json, Value};
pub fn upgrade_state(state: &mut Value) -> Result<bool, String> {
    let mut s = state.clone();
    let version = match s.get("schema_version") {
        None => 1,
        Some(value) => value.as_u64().ok_or("Versión de datos no válida")?,
    };
    if ![1, 2, 3].contains(&version) {
        return Err("Versión de datos no compatible; no se ha modificado la base".into());
    }
    for collection in [
        "customers",
        "vehicles",
        "services",
        "technicians",
        "orders",
        "appointments",
        "invoices",
        "inventory",
        "activity",
    ] {
        if !s[collection]
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_object))
        {
            return Err(format!("Colección no válida: {collection}"));
        }
    }
    let services = s["services"]
        .as_array()
        .ok_or("Catálogo no válido")?
        .clone();
    for service in &services {
        if !service["duration"]
            .as_i64()
            .is_some_and(|d| [30, 60, 90].contains(&d))
            || !service["price_cents"].as_i64().is_some_and(|p| p >= 0)
            || service["name"].as_str().is_none()
            || service["active"].as_bool().is_none()
        {
            return Err("Servicio persistido no válido".into());
        }
    }
    for technician in s["technicians"].as_array_mut().ok_or("Equipo no válido")? {
        if version == 1 {
            if technician.get("active").is_none() {
                technician["active"] = json!(true);
            }
            technician
                .as_object_mut()
                .ok_or("Técnico no válido")?
                .remove("initials");
        }
        if technician["active"].as_bool().is_none() {
            return Err("Estado de técnico no válido".into());
        }
    }
    for appointment in s["appointments"].as_array_mut().ok_or("Agenda no válida")? {
        let service = services
            .iter()
            .find(|service| service["id"] == appointment["service_id"])
            .ok_or("La cita referencia un servicio inexistente")?;
        if version == 1 {
            for (target, source) in [
                ("duration", "duration"),
                ("service_name", "name"),
                ("quoted_price_cents", "price_cents"),
            ] {
                if appointment.get(target).is_none() {
                    appointment[target] = service[source].clone();
                }
            }
        }
        if !appointment["duration"]
            .as_i64()
            .is_some_and(|d| [30, 60, 90].contains(&d))
            || appointment["service_name"].as_str().is_none()
            || !appointment["quoted_price_cents"]
                .as_i64()
                .is_some_and(|p| p >= 0)
        {
            return Err("Condiciones de cita persistidas no válidas".into());
        }
    }
    for collection in ["suppliers", "purchase_orders", "stock_movements"] {
        if version < 3 && s.get(collection).is_none() {
            s[collection] = json!([]);
        }
        if !s[collection]
            .as_array()
            .is_some_and(|rows| rows.iter().all(Value::is_object))
        {
            return Err(format!("Colección de compras no válida: {collection}"));
        }
    }
    purchasing::validate_state(&s)?;
    s["schema_version"] = json!(3);
    let changed = s != *state;
    *state = s;
    Ok(changed)
}
