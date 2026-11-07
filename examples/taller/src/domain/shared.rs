use chrono::Utc;
use serde_json::{json, Value};
pub(super) fn active_technician(s: &Value, id: i64) -> Result<(), (u16, String)> {
    let technician = find(s, "technicians", id)?;
    if technician["active"] != true {
        return Err((409, "Selecciona un técnico activo".into()));
    }
    Ok(())
}

pub(super) fn fail(message: &str) -> (u16, String) {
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
pub(super) fn number(v: &Value, key: &str, min: i64, max: i64) -> Result<i64, (u16, String)> {
    v[key]
        .as_i64()
        .filter(|n| *n >= min && *n <= max)
        .ok_or_else(|| fail(&format!("El campo {key} no es válido")))
}
pub(super) fn rows<'a>(s: &'a Value, collection: &str) -> &'a Vec<Value> {
    s[collection].as_array().expect("validated internal state")
}
pub(super) fn find(s: &Value, collection: &str, id: i64) -> Result<Value, (u16, String)> {
    rows(s, collection)
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .ok_or_else(|| (404, "No se encuentra el registro".into()))
}
pub(super) fn add(s: &mut Value, collection: &str, mut value: Value) -> Value {
    let id = s["next_id"].as_i64().unwrap_or(100);
    s["next_id"] = json!(id + 1);
    value["id"] = json!(id);
    s[collection].as_array_mut().unwrap().push(value.clone());
    value
}
pub(super) fn change(s: &mut Value, collection: &str, id: i64, value: Value) {
    let row = s[collection]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|v| v["id"] == id)
        .unwrap();
    *row = value;
}
pub(super) fn phone(v: &Value) -> Result<String, (u16, String)> {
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
pub(super) fn plate(v: &Value) -> Result<String, (u16, String)> {
    let raw = text(v, "plate", 4, 12)?
        .replace([' ', '-'], "")
        .to_uppercase();
    if !(4..=12).contains(&raw.len()) || !raw.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(fail("Matrícula no válida"));
    }
    Ok(raw)
}
pub(super) fn notes(v: &Value) -> Result<String, (u16, String)> {
    if v.get("notes").is_none() {
        Ok(String::new())
    } else {
        text(v, "notes", 0, 500)
    }
}
pub(super) fn email(v: &Value) -> Result<String, (u16, String)> {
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
pub(super) fn minute(time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    let h = h.parse::<i64>().ok()?;
    let m = m.parse::<i64>().ok()?;
    if !(0..24).contains(&h) || ![0, 30].contains(&m) {
        return None;
    }
    Some(h * 60 + m)
}
