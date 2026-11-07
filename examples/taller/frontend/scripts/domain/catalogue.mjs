import { problem, find, num, text, add } from "./shared.mjs";
export function catalogue(s, v) {
  let result;
  switch (v.kind) {
    case "save_service": {
      const old = "id" in v ? find(s, "services", num(v, "id")) : null;
      const duration = num(v, "duration", 30, 90);
      if (![30, 60, 90].includes(duration))
        problem(422, "Duración no válida: elige 30, 60 o 90 minutos");
      if (typeof v.active !== "boolean")
        problem(422, "Estado de servicio no válido");
      const icon = text(v, "icon", 1, 30);
      if (!["wrench", "circle-dot", "scan-line", "shield-check"].includes(icon))
        problem(422, "Icono de servicio no válido");
      const value = {
        name: text(v, "name", 2),
        description: text(v, "description", 5, 240),
        duration,
        price_cents: num(v, "price_cents", 0, 100000000),
        icon,
        active: v.active,
      };
      result = old ? Object.assign(old, value) : add(s, "services", value);
      break;
    }
    case "save_technician": {
      const old = "id" in v ? find(s, "technicians", num(v, "id")) : null;
      if (typeof v.active !== "boolean")
        problem(422, "Estado de técnico no válido");
      if (
        old &&
        !v.active &&
        s.orders.some(
          (o) =>
            o.technician_id === old.id &&
            ["pendiente", "en_curso"].includes(o.status),
        )
      )
        problem(
          409,
          "Reasigna o termina las órdenes pendientes y en curso antes de desactivar al técnico",
        );
      const color = text(v, "color", 1, 20);
      if (!["orange", "purple", "blue", "green"].includes(color))
        problem(422, "Color de técnico no válido");
      const value = {
        name: text(v, "name", 2),
        role: text(v, "role", 2, 80),
        color,
        active: v.active,
      };
      result = old ? Object.assign(old, value) : add(s, "technicians", value);
      break;
    }
  }
  return result;
}
