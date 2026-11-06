export function problem(status, detail) {
  throw Object.assign(new Error(detail), { status });
}
export const today = (now = new Date()) =>
  new Intl.DateTimeFormat("en-CA", {
    timeZone: "Europe/Madrid",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(now);
export const text = (v, k, min = 1, max = 100) => {
  const s = typeof v[k] === "string" ? v[k].trim() : "";
  if ([...s].length < min || [...s].length > max)
    problem(422, `El campo ${k} debe tener entre ${min} y ${max} caracteres`);
  return s;
};
export const num = (v, k, min = 1, max = Number.MAX_SAFE_INTEGER) => {
  const n = v[k];
  if (!Number.isSafeInteger(n) || n < min || n > max)
    problem(422, `El campo ${k} no es válido`);
  return n;
};
export const find = (s, c, id) =>
  s[c].find((x) => x.id === id) || problem(404, "No se encuentra el registro");
export const add = (s, c, v) => {
  const row = { ...v, id: s.next_id++ };
  s[c].push(row);
  return row;
};
export const phone = (v) => {
  const p = text(v, "phone", 9, 24);
  if (!/^[\d +()-]+$/.test(p)) problem(422, "Introduce un teléfono válido");
  const digits = p.replace(/\D/g, "");
  if (digits.length < 9 || digits.length > 15)
    problem(422, "Introduce un teléfono válido");
  return digits;
};
export const email = (v) => {
  const e = text(v, "email", 3, 120);
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e))
    problem(422, "Correo electrónico no válido");
  return e;
};
export const plate = (v) => {
  const p = text(v, "plate", 4, 12).replace(/[ -]/g, "").toUpperCase();
  if (!/^[A-Z0-9]{4,12}$/.test(p)) problem(422, "Matrícula no válida");
  return p;
};
export const notes = (v) =>
  v.notes === undefined ? "" : text(v, "notes", 0, 500);
