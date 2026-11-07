use super::shared::*;
use super::Outcome;
use chrono::{Datelike, Duration, NaiveDate, Timelike, Utc};
use serde_json::{json, Value};
pub fn available(s: &Value, date: &str, service_id: i64) -> Outcome {
    let service = find(s, "services", service_id)?;
    if service["active"] != true {
        return Err(fail("Servicio no disponible"));
    }
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| fail("Fecha no válida"))?;
    if d.format("%Y-%m-%d").to_string() != date {
        return Err(fail("Fecha no válida"));
    }
    let now = Utc::now().with_timezone(&chrono_tz::Europe::Madrid);
    if d < now.date_naive() || d > now.date_naive() + Duration::days(90) {
        return Err(fail(
            "Selecciona una fecha entre hoy y los próximos 90 días",
        ));
    }
    if d.weekday().number_from_monday() > 5 {
        return Ok(json!([]));
    }
    let duration = service["duration"].as_i64().unwrap_or(60);
    let mut slots = vec![];
    for start in (540..1080).step_by(30) {
        if start + duration > 1080
            || (d == now.date_naive() && start <= now.hour() as i64 * 60 + now.minute() as i64)
        {
            continue;
        }
        let full = (start..start + duration).step_by(30).any(|m| {
            rows(s, "appointments")
                .iter()
                .filter(|a| {
                    if a["date"] != date || a["status"] == "cancelada" {
                        return false;
                    }
                    let a_start = minute(a["time"].as_str().unwrap_or("")).unwrap_or(0);
                    let a_duration = a["duration"].as_i64().unwrap_or(60);
                    a_start <= m && m < a_start + a_duration
                })
                .count()
                >= 2
        });
        if !full {
            slots.push(format!("{:02}:{:02}", start / 60, start % 60));
        }
    }
    Ok(json!(slots))
}
fn appointment(
    s: &mut Value,
    v: &Value,
    customer_id: i64,
    vehicle_id: i64,
    source: &str,
) -> Outcome {
    let service_id = number(v, "service_id", 1, i64::MAX)?;
    let date = text(v, "date", 10, 10)?;
    let time = text(v, "time", 5, 5)?;
    let memo = notes(v)?;
    let slots = available(s, &date, service_id)?;
    if !slots
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x.as_str() == Some(time.as_str()))
    {
        return Err((409, "Ese horario ya no está disponible. Elige otro.".into()));
    }
    let vehicle = find(s, "vehicles", vehicle_id)?;
    if vehicle["customer_id"] != customer_id {
        return Err(fail("El vehículo no pertenece al cliente seleccionado"));
    }
    if rows(s, "appointments")
        .iter()
        .any(|a| a["vehicle_id"] == vehicle_id && a["date"] == date && a["status"] != "cancelada")
    {
        return Err((409, "El vehículo ya tiene una cita ese día".into()));
    }
    let service = find(s, "services", service_id)?;
    let reference = format!("NX-{}", uuid::Uuid::new_v4().simple());
    Ok(add(
        s,
        "appointments",
        json!({"customer_id":customer_id,"vehicle_id":vehicle_id,"service_id":service_id,"date":date,"time":time,"status":"confirmada","notes":memo,"reference":reference,"source":source,"duration":service["duration"],"service_name":service["name"],"quoted_price_cents":service["price_cents"]}),
    ))
}
pub fn booking(s: &mut Value, v: &Value) -> Outcome {
    if v["consent"] != true {
        return Err(fail(
            "Debes aceptar el uso de tus datos para gestionar la cita",
        ));
    }
    let name = text(v, "name", 2, 100)?;
    let p = phone(v)?;
    let e = email(v)?;
    let registration = plate(v)?;
    let make = text(v, "make", 1, 60)?;
    let model = text(v, "model", 1, 60)?;
    let customer = rows(s, "customers")
        .iter()
        .find(|c| c["phone"] == p)
        .cloned();
    let vehicle = rows(s, "vehicles")
        .iter()
        .find(|c| c["plate"].as_str().unwrap_or("").replace(' ', "") == registration)
        .cloned();
    if let Some(ref car) = vehicle {
        if customer.as_ref().map(|c| c["id"].clone()) != Some(car["customer_id"].clone()) {
            return Err((
                409,
                "No se puede registrar esa matrícula. Contacta con el taller.".into(),
            ));
        }
    }
    let c = customer.unwrap_or_else(|| {
        add(
            s,
            "customers",
            json!({"name":name,"phone":p,"email":e,"notes":"Reserva online"}),
        )
    });
    let car = vehicle.unwrap_or_else(|| add(s,"vehicles",json!({"customer_id":c["id"],"make":make,"model":model,"plate":registration,"year":0,"mileage":0})));
    let a = appointment(
        s,
        v,
        c["id"].as_i64().unwrap(),
        car["id"].as_i64().unwrap(),
        "online",
    )?;
    Ok(json!({"reference":a["reference"],"date":a["date"],"time":a["time"],"status":a["status"]}))
}
pub fn lookup(s: &Value, v: &Value) -> Outcome {
    let reference = text(v, "reference", 4, 80)?;
    let p = phone(v)?;
    let a = rows(s, "appointments")
        .iter()
        .find(|a| {
            a["reference"] == reference
                && rows(s, "customers")
                    .iter()
                    .any(|c| c["id"] == a["customer_id"] && c["phone"] == p)
        })
        .ok_or_else(|| (404, "No encontramos una cita con esos datos".into()))?;
    Ok(
        json!({"reference":a["reference"],"date":a["date"],"time":a["time"],"status":a["status"],"service":a["service_name"]}),
    )
}
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    Ok(match kind {
        "create_appointment" => appointment(
            s,
            v,
            number(v, "customer_id", 1, i64::MAX)?,
            number(v, "vehicle_id", 1, i64::MAX)?,
            "admin",
        )?,
        "set_appointment_status" => {
            let id = number(v, "id", 1, i64::MAX)?;
            let mut a = find(s, "appointments", id)?;
            let status = text(v, "status", 1, 30)?;
            let allowed = matches!(
                (a["status"].as_str().unwrap_or(""), status.as_str()),
                ("confirmada", "en_taller")
                    | ("confirmada", "cancelada")
                    | ("en_taller", "completada")
            );
            if !allowed {
                return Err((409, "Transición de cita no permitida".into()));
            }
            a["status"] = json!(status);
            change(s, "appointments", id, a.clone());
            a
        }
        _ => return Err(fail("Acción no reconocida")),
    })
}
