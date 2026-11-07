// Explicit preview substitute. This process does NOT run Linda or Rust.
// It is never started automatically by Vite and never used by the Rust binary.
import { createServer } from "node:http";
import { pathToFileURL } from "node:url";

export function createDemoServer() {
  let nextId = 3;
  let requests = 0;
  const projects = new Map([
    [1, { id: 1, name: "Mi primera API" }],
    [2, { id: 2, name: "Un backend con buenas ideas" }],
  ]);
  const routes = [
    { path: "/api/hello", method: "get" },
    { path: "/api/projects", method: "get" },
    { path: "/api/projects", method: "post" },
    { path: "/api/projects/{id}", method: "put" },
    { path: "/api/projects/{id}", method: "delete" },
  ];
  const server = createServer(async (req, res) => {
    requests++;
    const path = new URL(req.url || "/", "http://demo.invalid").pathname;
    const send = (status, body, type = "application/json") => {
      res.writeHead(status, {
        "Content-Type": type,
        "X-Linda-Mode": "demo",
        "Cache-Control": "no-store",
        "X-Content-Type-Options": "nosniff",
      });
      res.end(body === undefined ? undefined : JSON.stringify(body));
    };
    const problem = (status, detail) =>
      send(
        status,
        {
          type: "about:blank",
          title: {
            400: "Bad Request",
            404: "Not Found",
            413: "Payload Too Large",
            415: "Unsupported Media Type",
            422: "Unprocessable Content",
          }[status],
          status,
          detail,
        },
        "application/problem+json",
      );
    if (req.method === "GET" && path === "/api/hello")
      return send(200, {
        message: "Hola, mundo. Hola, Linda.",
        framework: "linda",
        version: "0.1.0",
        mode: "demo",
      });
    if (req.method === "GET" && path === "/api/projects")
      return send(
        200,
        [...projects.values()].sort((a, b) => a.id - b.id),
      );
    const updating =
      req.method === "PUT" && /^\/api\/projects\/[^/]+$/.test(path);
    if ((req.method === "POST" && path === "/api/projects") || updating) {
      const idText = path.split("/").at(-1);
      if (
        updating &&
        (!/^\d+$/.test(idText) || !Number.isSafeInteger(Number(idText)))
      )
        return problem(400, "ID inválido");
      let bytes = 0;
      const chunks = [];
      try {
        for await (const chunk of req) {
          bytes += chunk.length;
          // Drain the stream without keeping unbounded user data in memory.
          if (bytes <= 16384) chunks.push(chunk);
        }
        if (bytes > 16384) return problem(413, "El cuerpo supera los 16 KiB");
        if (
          !/^application\/(?:[\w.-]+\+)?json(?:;|$)/i.test(
            req.headers["content-type"] || "",
          )
        )
          return problem(415, "Se requiere application/json");
        let body;
        try {
          body = JSON.parse(Buffer.concat(chunks).toString("utf8"));
        } catch {
          return problem(
            400,
            "No se pudo interpretar el cuerpo de la solicitud como JSON",
          );
        }
        if (!body || typeof body.name !== "string")
          return problem(422, "El campo name debe ser una cadena");
        if (!body.name.trim() || [...body.name].length > 80)
          return problem(
            422,
            "El nombre debe tener entre 1 y 80 caracteres y no estar vacío",
          );
        // Existence is checked immediately before saving, after the body has
        // finished arriving: a concurrent DELETE must not be undone by a PUT.
        if (updating && !projects.has(Number(idText)))
          return problem(404, "El proyecto no existe");
        const project = {
          id: updating ? Number(idText) : nextId++,
          name: body.name.trim(),
        };
        projects.set(project.id, project);
        return send(updating ? 200 : 201, project);
      } catch {
        if (!res.destroyed) return problem(400, "No se pudo leer la solicitud");
      }
    }
    if (req.method === "DELETE" && path.startsWith("/api/projects/")) {
      const id = path.slice("/api/projects/".length);
      if (!/^\d+$/.test(id) || !Number.isSafeInteger(Number(id)))
        return problem(400, "ID inválido");
      return projects.delete(Number(id))
        ? send(204)
        : problem(404, "El proyecto no existe");
    }
    if (req.method === "GET" && path === "/actuator/health")
      return send(200, {
        status: "UP",
        mode: "demo",
        components: {
          demo: {
            status: "UP",
            details: {
              note: "API de demostración Node. No ejecuta Rust ni Actuator.",
            },
          },
        },
      });
    if (req.method === "GET" && path === "/actuator/info")
      return send(200, { application: "linda-studio", mode: "demo" });
    if (req.method === "GET" && path === "/actuator/metrics")
      return send(200, { mode: "demo", requests });
    if (req.method === "GET" && path === "/actuator/mappings")
      return send(200, { mode: "demo", routes });
    if (req.method === "GET" && path === "/openapi.json")
      return send(200, {
        openapi: "3.0.3",
        info: {
          title: "Linda Studio API · DEMO Node",
          version: "0.1.0",
          description:
            "Preview subset; the Rust backend generates its own complete document.",
        },
        paths: {
          "/api/hello": {
            get: {
              responses: {
                200: { description: "Saludo e identificación del modo" },
              },
            },
          },
          "/api/projects": {
            get: { responses: { 200: { description: "Lista de proyectos" } } },
            post: {
              requestBody: {
                required: true,
                content: {
                  "application/json": {
                    schema: {
                      type: "object",
                      required: ["name"],
                      properties: {
                        name: { type: "string", minLength: 1, maxLength: 80 },
                      },
                    },
                  },
                },
              },
              responses: {
                201: { description: "Proyecto creado" },
                422: { description: "Entrada inválida" },
              },
            },
          },
          "/api/projects/{id}": {
            put: {
              parameters: [
                {
                  name: "id",
                  in: "path",
                  required: true,
                  schema: { type: "integer" },
                },
              ],
              requestBody: {
                required: true,
                content: {
                  "application/json": {
                    schema: {
                      type: "object",
                      required: ["name"],
                      properties: {
                        name: { type: "string", minLength: 1, maxLength: 80 },
                      },
                    },
                  },
                },
              },
              responses: {
                200: { description: "Proyecto actualizado" },
                404: { description: "No existe" },
                422: { description: "Entrada inválida" },
              },
            },
            delete: {
              parameters: [
                {
                  name: "id",
                  in: "path",
                  required: true,
                  schema: { type: "integer" },
                },
              ],
              responses: {
                204: { description: "Eliminado" },
                404: { description: "No existe" },
              },
            },
          },
        },
      });
    problem(404, "Ruta no disponible en el modo de demostración");
  });
  server.requestTimeout = 10000;
  server.headersTimeout = 10000;
  return server;
}
if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  const server = createDemoServer();
  server.listen(Number(process.env.DEMO_API_PORT || 8081), "0.0.0.0", () =>
    console.log(
      `Linda Studio DEMO · Node, NO Rust · port ${server.address().port}`,
    ),
  );
  for (const signal of ["SIGTERM", "SIGINT"])
    process.on(signal, () => server.close());
}
