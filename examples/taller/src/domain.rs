//! Domain operations. Mutations run on a cloned document and are committed once.
use chrono::{Datelike, Duration, NaiveDate, Timelike, Utc};
use serde_json::{json, Value};

pub type Outcome = Result<Value, (u16, String)>;
/// Upgrade v1 persisted documents before enabling editable catalogues.
/// Work on a copy: a rejected/unsupported state is never partially upgraded.
pub fn upgrade_state(state: &mut Value) -> Result<bool, String> {
    let mut s = state.clone();
    let version = match s.get("schema_version") {
        None => 1,
        Some(value) => value.as_u64().ok_or("Versión de datos no válida")?,
    };
    if ![1, 2].contains(&version) {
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
    s["schema_version"] = json!(2);
    let changed = s != *state;
    *state = s;
    Ok(changed)
}
fn active_technician(s: &Value, id: i64) -> Result<(), (u16, String)> {
    let technician = find(s, "technicians", id)?;
    if technician["active"] != true {
        return Err((409, "Selecciona un técnico activo".into()));
    }
    Ok(())
}

fn fail(message: &str) -> (u16, String) {
    (422, message.into())
}
pub fn today() -> String {
    Utc::now()
        .with_timezone(&chrono_tz::Europe::Madrid)
        .format("%Y-%m-%d")
        .to_string()
}
pub fn text(v: &Value, key: &str, min: usize, max: usize) -> Result<String, (u16, String)> {
    let s = v[key].as_str().unwrap_or("").trim();
    if s.chars().count() < min || s.chars().count() > max {
        return Err(fail(&format!(
            "El campo {key} debe tener entre {min} y {max} caracteres"
        )));
    }
    Ok(s.into())
}
fn number(v: &Value, key: &str, min: i64, max: i64) -> Result<i64, (u16, String)> {
    v[key]
        .as_i64()
        .filter(|n| *n >= min && *n <= max)
        .ok_or_else(|| fail(&format!("El campo {key} no es válido")))
}
fn rows<'a>(s: &'a Value, collection: &str) -> &'a Vec<Value> {
    s[collection].as_array().expect("validated internal state")
}
fn find(s: &Value, collection: &str, id: i64) -> Result<Value, (u16, String)> {
    rows(s, collection)
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .ok_or_else(|| (404, "No se encuentra el registro".into()))
}
fn add(s: &mut Value, collection: &str, mut value: Value) -> Value {
    let id = s["next_id"].as_i64().unwrap_or(100);
    s["next_id"] = json!(id + 1);
    value["id"] = json!(id);
    s[collection].as_array_mut().unwrap().push(value.clone());
    value
}
fn change(s: &mut Value, collection: &str, id: i64, value: Value) {
    let row = s[collection]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|v| v["id"] == id)
        .unwrap();
    *row = value;
}
fn phone(v: &Value) -> Result<String, (u16, String)> {
    let raw = text(v, "phone", 9, 24)?;
    let p: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if !(9..=15).contains(&p.len())
        || raw
            .chars()
            .any(|c| !c.is_ascii_digit() && !" +()-".contains(c))
    {
        return Err(fail("Introduce un teléfono válido"));
    }
    Ok(p)
}
fn plate(v: &Value) -> Result<String, (u16, String)> {
    let raw = text(v, "plate", 4, 12)?
        .replace([' ', '-'], "")
        .to_uppercase();
    if !(4..=12).contains(&raw.len()) || !raw.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(fail("Matrícula no válida"));
    }
    Ok(raw)
}
fn notes(v: &Value) -> Result<String, (u16, String)> {
    if v.get("notes").is_none() {
        Ok(String::new())
    } else {
        text(v, "notes", 0, 500)
    }
}
fn email(v: &Value) -> Result<String, (u16, String)> {
    let e = text(v, "email", 3, 120)?;
    let valid = e
        .split_once('@')
        .map(|(local, domain)| {
            !local.is_empty()
                && !domain.contains('@')
                && domain
                    .split_once('.')
                    .is_some_and(|(left, right)| !left.is_empty() && !right.is_empty())
        })
        .unwrap_or(false);
    if !valid || e.contains(char::is_whitespace) {
        return Err(fail("Correo electrónico no válido"));
    }
    Ok(e)
}
fn minute(time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    let h = h.parse::<i64>().ok()?;
    let m = m.parse::<i64>().ok()?;
    if !(0..24).contains(&h) || ![0, 30].contains(&m) {
        return None;
    }
    Some(h * 60 + m)
}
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
pub fn act(s: &mut Value, v: &Value) -> Outcome {
    let kind = text(v, "kind", 1, 50)?;
    let result = match kind.as_str() {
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
        "update_customer" => {
            let id = number(v, "id", 1, i64::MAX)?;
            find(s, "customers", id)?;
            let p = phone(v)?;
            if rows(s, "customers")
                .iter()
                .any(|c| c["id"] != id && c["phone"] == p)
            {
                return Err((409, "Ya existe un cliente con ese teléfono".into()));
            }
            let value = json!({"id":id,"name":text(v,"name",2,100)?,"phone":p,"email":email(v)?,"notes":notes(v)?});
            change(s, "customers", id, value.clone());
            value
        }
        "update_vehicle" => {
            let id = number(v, "id", 1, i64::MAX)?;
            let old = find(s, "vehicles", id)?;
            let reg = plate(v)?;
            if rows(s, "vehicles")
                .iter()
                .any(|c| c["id"] != id && c["plate"].as_str().unwrap_or("").replace(' ', "") == reg)
            {
                return Err((409, "Esa matrícula ya está registrada".into()));
            }
            let year = number(v, "year", 0, 2100)?;
            if year != 0 && year < 1950 {
                return Err(fail("Año no válido"));
            }
            let value = json!({"id":id,"customer_id":old["customer_id"],"make":text(v,"make",1,60)?,"model":text(v,"model",1,60)?,"plate":reg,"year":year,"mileage":number(v,"mileage",0,2000000)?});
            change(s, "vehicles", id, value.clone());
            value
        }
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
            old["vehicle_id"] = json!(vid);
            old["technician_id"] = json!(tech);
            old["title"] = json!(text(v, "title", 2, 120)?);
            old["estimate_cents"] = json!(number(v, "estimate_cents", 0, 100000000)?);
            old["notes"] = json!(notes(v)?);
            change(s, "orders", id, old.clone());
            old
        }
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
        "create_customer" => {
            let name = text(v, "name", 2, 100)?;
            let p = phone(v)?;
            let e = email(v)?;
            if rows(s, "customers").iter().any(|c| c["phone"] == p) {
                return Err((409, "Ya existe un cliente con ese teléfono".into()));
            }
            add(
                s,
                "customers",
                json!({"name":name,"phone":p,"email":e,"notes":notes(v)?}),
            )
        }
        "create_vehicle" => {
            let cid = number(v, "customer_id", 1, i64::MAX)?;
            find(s, "customers", cid)?;
            let reg = plate(v)?;
            if rows(s, "vehicles")
                .iter()
                .any(|c| c["plate"].as_str().unwrap_or("").replace(' ', "") == reg)
            {
                return Err((409, "Esa matrícula ya está registrada".into()));
            }
            add(
                s,
                "vehicles",
                json!({"customer_id":cid,"make":text(v,"make",1,60)?,"model":text(v,"model",1,60)?,"plate":reg,"year":number(v,"year",1950,2100)?,"mileage":number(v,"mileage",0,2000000)?}),
            )
        }
        "create_order" => {
            let vid = number(v, "vehicle_id", 1, i64::MAX)?;
            find(s, "vehicles", vid)?;
            let tech = number(v, "technician_id", 1, i64::MAX)?;
            active_technician(s, tech)?;
            add(
                s,
                "orders",
                json!({"vehicle_id":vid,"title":text(v,"title",2,120)?,"technician_id":tech,"estimate_cents":number(v,"estimate_cents",0,100000000)?,"status":"pendiente","date":today(),"notes":notes(v)?}),
            )
        }
        "create_appointment" => appointment(
            s,
            v,
            number(v, "customer_id", 1, i64::MAX)?,
            number(v, "vehicle_id", 1, i64::MAX)?,
            "admin",
        )?,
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
            o["status"] = json!(status);
            change(s, "orders", id, o.clone());
            o
        }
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
        "create_invoice" => {
            let oid = number(v, "order_id", 1, i64::MAX)?;
            let o = find(s, "orders", oid)?;
            if !["listo", "entregado"].contains(&o["status"].as_str().unwrap_or("")) {
                return Err((409, "La orden aún no está lista".into()));
            }
            if rows(s, "invoices").iter().any(|i| i["order_id"] == oid) {
                return Err((409, "Esta orden ya tiene un documento de cobro".into()));
            }
            let car = find(s, "vehicles", o["vehicle_id"].as_i64().unwrap())?;
            let subtotal = o["estimate_cents"].as_i64().unwrap();
            let tax = (subtotal * 21 + 50) / 100;
            let document_number = format!("NX-{}-{}", &today()[..4], s["next_id"]);
            add(
                s,
                "invoices",
                json!({"order_id":oid,"customer_id":car["customer_id"],"number":document_number,"subtotal_cents":subtotal,"tax_cents":tax,"total_cents":subtotal+tax,"paid":false,"date":today()}),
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
        "save_settings" => {
            let setting = json!({"name":text(v,"name",2,100)?,"phone":phone(v)?,"address":text(v,"address",5,180)?,"email":email(v)?});
            s["settings"] = setting.clone();
            setting
        }
        _ => return Err(fail("Acción no reconocida")),
    };
    let log = json!({"id":s["next_id"],"date":today(),"message":format!("{} · registro {}",kind,result["id"]),"kind":kind});
    let log_rows = s["activity"].as_array_mut().unwrap();
    log_rows.insert(0, log);
    log_rows.truncate(30);
    Ok(result)
}
