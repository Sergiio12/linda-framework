use linda::core::Environment;
use linda_studio::build_application;
use std::net::SocketAddr;
use std::path::PathBuf;
use tower_http::services::ServeDir;

#[linda::linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let environment = Environment::from_directory(&root, std::iter::empty::<String>())?;
    let address: SocketAddr = environment.get_or("server.address", "0.0.0.0:8081").parse()?;
    let application = build_application(environment).await?;
    let assets = root.join("frontend/dist");
    if !assets.join("index.html").exists() {
        eprintln!("Frontend sin compilar: ejecuta `cd frontend && npm ci && npm run build`. La API sigue disponible.");
    }
    // Hash navigation keeps every frontend route at /. ServeDir handles MIME
    // types and traversal checks and returns 404 (not the SPA) for unknown paths.
    let router = application.router.fallback_service(ServeDir::new(assets));
    let server = linda::web::WebApplication::from_router(router);
    println!("Linda Studio: http://{address} · backend Rust");
    server.serve_with_shutdown(address, async {
        let _ = linda::tokio::signal::ctrl_c().await;
    }).await?;
    application.context.close();
    Ok(())
}
