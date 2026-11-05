export const modules = [
  {
    id: "core",
    icon: "boxes",
    name: "Core & IoC",
    category: "Fundamentos",
    tag: "Siempre incluido",
    description:
      "Cada dependencia, en su sitio. Un contexto de aplicación tipado y un ciclo de vida explícito.",
    details:
      "ApplicationContext registra beans singleton por tipo o nombre. Al llamar a start(), valida el grafo de dependencias, detecta ciclos y congela los registros. No hay escaneo automático ni reflexión.",
    feature: "linda::core",
    color: "orange",
  },
  {
    id: "web",
    icon: "globe",
    name: "Web & REST",
    category: "Desarrollo",
    tag: "Por defecto",
    description:
      "APIs asíncronas sobre Axum y Tokio, con controladores declarativos y OpenAPI.",
    details:
      "WebApplication compone rutas Axum y publica metadatos OpenAPI. #[rest_controller] genera handlers y linda_register_routes; el registro del controlador sigue siendo explícito. Incluye graceful shutdown.",
    feature: "web",
    color: "blue",
  },
  {
    id: "data",
    icon: "database",
    name: "Data & Repositories",
    category: "Desarrollo",
    tag: "Opcional",
    description:
      "Un contrato de repositorio. Adaptadores en memoria y motores SQL a tu elección.",
    details:
      "Repository<T, Id> define operaciones asíncronas CRUD y paginación. InMemoryRepository facilita prototipos; SQLx añade repositorios JSON con features por motor. El mapping relacional columnado incluido es SQLite. No es un ORM automático.",
    feature: "data · data-sqlx · data-postgres · data-mysql",
    color: "purple",
  },
  {
    id: "security",
    icon: "shield-check",
    name: "Security",
    category: "Operación",
    tag: "Opcional",
    description:
      "Identidad y autorización explícitas. JWT, hashing de contraseñas y políticas CORS.",
    details:
      "El starter ofrece primitivas y middleware de seguridad. Documentar bearerAuth en OpenAPI no instala autenticación: cada aplicación debe configurar políticas y proteger sus rutas. Nunca expongas los endpoints de gestión sin control.",
    feature: "security",
    color: "green",
  },
  {
    id: "actuator",
    icon: "activity",
    name: "Actuator",
    category: "Operación",
    tag: "Opcional",
    description:
      "Conoce tu aplicación por dentro: salud, métricas, beans, rutas y tareas.",
    details:
      "Actuator expone diagnósticos de la aplicación y permite instrumentar peticiones HTTP. La exposición se puede restringir con management.endpoints.web.exposure. Los historiales de arranque e intercambios requieren grabación explícita y viven en memoria.",
    feature: "actuator",
    color: "pink",
  },
  {
    id: "validation",
    icon: "circle-check",
    name: "Validation",
    category: "Desarrollo",
    tag: "Opcional",
    description:
      "Valida en la frontera HTTP. Reglas de campo y errores estructurados, sin ruido.",
    details:
      "#[derive(linda::Validate)] genera reglas de validación de campos. ValidatedJson<T> deserializa y valida el DTO antes de entrar en el controlador y responde con Problem Details si los datos no cumplen las reglas.",
    feature: "validation",
    color: "teal",
  },
  {
    id: "events",
    icon: "radio",
    name: "Eventos & tareas",
    category: "Fundamentos",
    tag: "En Core",
    description:
      "Conecta comportamientos con eventos tipados y programa trabajos periódicos.",
    details:
      "EventBus es síncrono y en proceso; conserva EventSubscription para mantener el listener activo. JobScheduler admite periodos y cron. No proporciona persistencia, reintentos de eventos ni exclusión distribuida de tareas.",
    feature: "linda::core",
    color: "purple",
  },
  {
    id: "test",
    icon: "flask-conical",
    name: "Testing",
    category: "Desarrollo",
    tag: "Opcional",
    description:
      "Prueba tu API sin abrir puertos, con cliente HTTP en proceso y repositorios de prueba.",
    details:
      "TestClient envía peticiones al Router en proceso. TestContext y MockRepository ayudan a aislar pruebas; #[linda_web_test] transforma tests async en tests Tokio. Activa test en dev-dependencies, no por necesidad en producción.",
    feature: "test",
    color: "blue",
  },
];
export const docs = [
  {
    id: "quickstart",
    title: "Tu primera aplicación",
    subtitle:
      "De cero a tu primer endpoint. Con Rust, Cargo y solo lo que necesitas.",
    label: "Primeros pasos",
    icon: "rocket",
    time: "5 min",
    sections: [
      {
        title: "01. Prepara el entorno",
        body: "Necesitas Rust 1.88 o posterior y Cargo. Linda es un framework Rust inspirado en las convenciones de Spring, no una implementación de Spring ni una capa sobre la JVM.",
        code: "rustc --version\ncargo --version\ncargo new hello-linda\ncd hello-linda",
        lang: "Terminal",
      },
      {
        title: "02. Añade Linda",
        body: "La feature web está habilitada por defecto. En este repositorio puedes apuntar al crate local; para usar un registro debes verificar primero que la versión esté publicada.",
        code: '[dependencies]\nlinda = { version = "0.1.0", path = "../../crates/linda" }',
        lang: "Cargo.toml",
      },
      {
        title: "03. Crea una ruta",
        body: "El web starter reexporta los tipos de Axum. La macro linda_application prepara el runtime Tokio para tu main asíncrono.",
        code: 'use linda::web::{get, Router};\n\n#[linda::linda_application]\nasync fn main() -> Result<(), Box<dyn std::error::Error>> {\n    let app = Router::new()\n        .route("/hello", get(|| async { "Hola, Linda!" }));\n    let listener = linda::tokio::net::TcpListener::bind(\n        "0.0.0.0:8080"\n    ).await?;\n    linda::web::serve(listener, app).await?;\n    Ok(())\n}',
        lang: "src/main.rs",
      },
      {
        title: "04. Ponla en marcha",
        body: "Arranca el servidor y consulta la ruta desde otra terminal. En aplicaciones de producción añade cierre ordenado, observabilidad y la política de seguridad adecuada.",
        code: "cargo run\n# En otra terminal:\ncurl http://localhost:8080/hello",
        lang: "Terminal",
      },
    ],
  },
  {
    id: "injection",
    title: "Inyección de dependencias",
    subtitle:
      "Menos magia, más claridad. Construye un grafo de dependencias verificable.",
    label: "Conceptos",
    icon: "boxes",
    time: "7 min",
    sections: [
      {
        title: "Un contexto explícito",
        body: "ApplicationContext mantiene beans singleton compartidos mediante Arc. Registras las instancias durante Configuring; start() valida dependencias y ciclos y pasa el contexto a Running.",
        code: 'use linda::core::{ApplicationContext, Environment};\n\nlet context = ApplicationContext::new(Environment::default());\ncontext.register(String::from("Linda Studio"))?;\ncontext.start()?;\nlet name = context.get::<String>()?;',
        lang: "Rust",
      },
      {
        title: "Inyección con macros",
        body: "#[component] genera from_context para los campos marcados con #[inject]. No busca componentes automáticamente: construye el consumidor y registra sus dependencias en el composition root.",
        code: "#[linda::component]\nstruct GreetingService {\n    #[inject]\n    name: std::sync::Arc<String>,\n}\n\nlet service = GreetingService::from_context(&context)?;",
        lang: "Rust",
      },
      {
        title: "Nombres y ambigüedad",
        body: "get::<T>() devuelve el registro por tipo; si solo hay uno nombrado de ese tipo, lo resuelve. Varios beans nombrados sin registro por tipo producen AmbiguousBean. get_optional devuelve None también ante ambigüedad: no lo uses para ocultar errores de wiring.",
        code: 'context.register_named("site_name", String::from("Studio"), vec![])?;\nlet name = context.get_named::<String>("site_name")?;',
        lang: "Antes de start()",
      },
    ],
  },
  {
    id: "controllers",
    title: "Controladores REST",
    subtitle:
      "Rutas declarativas, handlers tipados y un registro que puedes inspeccionar.",
    label: "Desarrollo",
    icon: "globe",
    time: "6 min",
    sections: [
      {
        title: "Define el controlador",
        body: "Las macros generan handlers Axum sin reflexión. El prefijo del impl se combina con la ruta de cada método. Usa extractores como Path y Json para entradas tipadas.",
        code: 'use linda::web::{Json, Router};\nuse std::sync::Arc;\n\nstruct HelloController;\n\n#[linda::rest_controller("/api")]\nimpl HelloController {\n    #[get("/hello")]\n    async fn hello(&self) -> Json<&\'static str> {\n        Json("Hola desde Linda")\n    }\n}\n\nlet router = HelloController::linda_register_routes(\n    Router::new(), Arc::new(HelloController)\n);',
        lang: "Rust",
      },
      {
        title: "Valida antes de ejecutar",
        body: "Combina Validate con ValidatedJson en el parámetro de entrada. El DTO es una frontera de transporte; mantén las invariantes de negocio también en tu dominio.",
        code: "#[derive(serde::Deserialize, linda::Validate)]\nstruct NewProject {\n    #[validate(required, length(min = 1, max = 80))]\n    name: String,\n}",
        lang: "Feature: validation",
      },
      {
        title: "Documenta el contrato",
        body: "WebApplication permite añadir metadatos de rutas y esquemas OpenAPI explícitos. La metadata describe el contrato, no instala validación ni autenticación por sí misma.",
        code: "let routes = HelloController::linda_route_descriptions();\n// /api/hello → GET",
        lang: "Metadatos",
      },
    ],
  },
  {
    id: "configuration",
    title: "Configuración & perfiles",
    subtitle:
      "TOML, variables de entorno y perfiles sin esconder las decisiones de arranque.",
    label: "Conceptos",
    icon: "sliders-horizontal",
    time: "5 min",
    sections: [
      {
        title: "Una instantánea del entorno",
        body: "Environment::from_directory combina la configuración base, los perfiles activos y las variables de entorno. El contexto conserva un entorno inmutable; la recarga se solicita explícitamente.",
        code: 'let environment = linda::core::Environment::from_directory(\n    ".", ["dev"]\n)?;\nlet address = environment.get_or("server.address", "0.0.0.0:8081");',
        lang: "Rust",
      },
      {
        title: "Configuración de la aplicación",
        body: "Separa la configuración del código. No guardes secretos en el repositorio. El archivo de este ejemplo define el nombre de aplicación y la dirección de escucha.",
        code: '[application]\nname = "linda-studio"\n\n[server]\naddress = "0.0.0.0:8081"',
        lang: "application.toml",
      },
      {
        title: "Autoconfiguración no es autoescaneo",
        body: "Las condiciones runtime se evalúan contra el contexto al aplicar explícitamente cada autoconfiguración. Las macros conditional_on_* operan durante la compilación: no cambian por petición ni leen el TOML en runtime.",
        code: "// Runtime: aplicar una autoconfiguración elegida\n// linda::autoconfigure::apply(&configuration, &context)?;\n// Compile time: gates conditional_on_*",
        lang: "Dos momentos diferentes",
      },
    ],
  },
];
export const snippets: Record<string, string> = {
  controller:
    'use linda::{component, rest_controller};\nuse linda::web::Json;\n\n#[component]\npub struct HelloController;\n\n#[rest_controller("/api")]\nimpl HelloController {\n    #[get("/hello")]\n    async fn hello(&self) -> Json<&\'static str> {\n        Json("Hola, mundo. Hola, Linda.")\n    }\n}',
  context:
    'use linda::core::{ApplicationContext, Environment};\nuse std::sync::Arc;\n\nlet context = ApplicationContext::new(\n    Environment::default()\n);\ncontext.register(String::from("Linda"))?;\ncontext.start()?;\n\nlet controller = Arc::new(HelloController);\nlet router = HelloController::linda_register_routes(\n    linda::web::Router::new(), controller\n);',
  cargo:
    '[package]\nname = "hello-linda"\nversion = "0.1.0"\nedition = "2021"\nrust-version = "1.88"\n\n[dependencies]\nlinda = { version = "0.1.0", path = "../../crates/linda",\n          features = ["web", "validation", "actuator"] }\nserde = { version = "1", features = ["derive"] }',
};
