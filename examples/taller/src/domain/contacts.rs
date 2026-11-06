use super::shared::*;
use super::Outcome;
use serde_json::{json, Value};
pub(super) fn execute(s: &mut Value, v: &Value, kind: &str) -> Outcome {
    Ok(match kind {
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
        _ => return Err(fail("Acción no reconocida")),
    })
}
