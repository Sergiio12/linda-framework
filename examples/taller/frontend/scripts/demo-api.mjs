// Explicit substitute for environments without Rust. Never used by the Rust binary.
import { createServer } from "node:http";
import { pathToFileURL } from "node:url";
import { timingSafeEqual } from "node:crypto";
import { seed, today, slots, book, lookup, act, problem } from "./domain.mjs";
export const DEMO_TOKEN = "demo-workshop-only-not-production";
export function createWorkshopServer({
  clock = () => new Date(),
  secret = DEMO_TOKEN,
} = {}) {
  let state = seed(clock());
  return createServer(async (req, res) => {
    const url = new URL(req.url || "/", "http://workshop.invalid");
    const path = url.pathname;
    const send = (status, body) => {
      res.writeHead(status, {
        "Content-Type":
          status >= 400 ? "application/problem+json" : "application/json",
        "Cache-Control": "no-store",
        "X-Content-Type-Options": "nosniff",
        "X-Nexo-Mode": "demo",
      });
      res.end(JSON.stringify(body));
    };
    try {
      if (path.startsWith("/api/admin/")) {
        const authorization = req.headers.authorization || "";
        const t = Buffer.from(
            authorization.startsWith("Bearer ") ? authorization.slice(7) : "",
          ),
          s = Buffer.from(secret);
        if (t.length !== s.length || !timingSafeEqual(t, s))
          problem(401, "Acceso no autorizado");
      }
      let body = {};
      if (req.method === "POST") {
        let size = 0,
          chunks = [];
        for await (const chunk of req) {
          size += chunk.length;
          if (size <= 65536) chunks.push(chunk);
        }
        if (size > 65536)
          problem(413, "La solicitud supera el límite permitido");
        if (!(req.headers["content-type"] || "").startsWith("application/json"))
          problem(415, "Se requiere application/json");
        try {
          body = JSON.parse(Buffer.concat(chunks).toString("utf8"));
        } catch {
          problem(400, "JSON no válido");
        }
        if (!body || typeof body !== "object" || Array.isArray(body))
          problem(422, "Se requiere un objeto JSON");
      }
      if (req.method === "GET" && path === "/api/hello")
        return send(200, {
          application: "nexo-taller",
          framework: "linda",
          mode: "demo",
          today: today(clock()),
        });
      if (req.method === "GET" && path === "/api/public/meta")
        return send(200, {
          settings: state.settings,
          services: state.services.filter((x) => x.active),
          today: today(clock()),
        });
      if (req.method === "GET" && path === "/api/public/slots")
        return send(
          200,
          slots(
            state,
            url.searchParams.get("date") || "",
            Number(url.searchParams.get("service_id")),
            clock(),
          ),
        );
      if (req.method === "GET" && path === "/api/admin/state")
        return send(200, state);
      if (
        req.method === "POST" &&
        ["/api/public/bookings", "/api/admin/actions"].includes(path)
      ) {
        const candidate = structuredClone(state);
        const result =
          path === "/api/public/bookings"
            ? book(candidate, body, clock())
            : act(candidate, body, clock());
        state = candidate;
        return send(200, result);
      }
      if (req.method === "POST" && path === "/api/public/lookup")
        return send(200, lookup(state, body));
      if (req.method === "GET" && path === "/actuator/health")
        return send(200, { status: "UP", mode: "demo" });
      if (req.method === "GET" && path === "/actuator/info")
        return send(200, { application: "nexo-taller", mode: "demo" });
      problem(404, "Ruta no encontrada");
    } catch (error) {
      send(error.status || 500, {
        type: "about:blank",
        status: error.status || 500,
        detail: error.status ? error.message : "Error interno del servidor",
      });
    }
  });
}
if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  const server = createWorkshopServer();
  server.listen(Number(process.env.PORT || 8082), "0.0.0.0", () =>
    console.log("Nexo Taller · DEMO Node (no ejecuta Rust) · 8082"),
  );
  for (const signal of ["SIGTERM", "SIGINT"])
    process.on(signal, () => server.close());
}
