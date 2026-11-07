//! Workshop domain facade: business modules never depend on HTTP or persistence.
mod billing;
mod catalogue;
mod contacts;
mod inventory;
mod migration;
mod order_materials;
mod orders;
mod purchasing;
mod scheduling;
mod shared;

pub use migration::upgrade_state;
pub use scheduling::{available, booking, lookup};
use serde_json::{json, Value};
use shared::*;
pub use shared::{text, today};
pub type Outcome = Result<Value, (u16, String)>;

pub fn act(s: &mut Value, v: &Value) -> Outcome {
    let kind = text(v, "kind", 1, 50)?;
    let result = match kind.as_str() {
        "save_service" | "save_technician" => catalogue::execute(s, v, &kind)?,
        "update_customer" | "update_vehicle" | "create_customer" | "create_vehicle" => {
            contacts::execute(s, v, &kind)?
        }
        "update_order" | "create_order" | "set_order_status" => orders::execute(s, v, &kind)?,
        "save_order_breakdown" | "consume_order_materials" => {
            order_materials::execute(s, v, &kind)?
        }
        "update_inventory" | "save_inventory" | "adjust_stock" => inventory::execute(s, v, &kind)?,
        "create_invoice" | "pay_invoice" => billing::execute(s, v, &kind)?,
        "create_appointment" | "set_appointment_status" => scheduling::execute(s, v, &kind)?,
        "save_supplier" | "save_purchase_order" | "set_purchase_status" => {
            purchasing::execute(s, v, &kind)?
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
