use linda::core::Environment;
use linda::data::SqliteDatabase;
#[linda::linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let environment = Environment::from_directory(&root, std::iter::empty::<String>())?;
    let secret = environment.get_or("workshop.admin.token", "");
    if secret.len() < 32 {
        return Err(
            "Define LINDA_WORKSHOP__ADMIN_TOKEN con al menos 32 bytes antes de iniciar".into(),
        );
    }
    let address = environment
        .get_or("server.address", "0.0.0.0:8082")
        .parse()?;
    let url = environment.get_or(
        "database.url",
        &format!(
            "sqlite://{}?mode=rwc",
            root.join("data/taller.db").display()
        ),
    );
    let database = SqliteDatabase::connect(&url, 1).await?;
    let app = nexo_taller::build_application(environment, database, secret).await?;
    if !root.join("frontend/dist/index.html").exists() {
        eprintln!("Frontend sin compilar: ejecuta npm ci y npm run build en examples/taller/frontend. La API sigue disponible.");
    }
    let router = app
        .router
        .fallback_service(tower_http::services::ServeDir::new(
            root.join("frontend/dist"),
        ));
    println!("Nexo Taller · Linda/Rust · http://{address}");
    linda::web::WebApplication::from_router(router)
        .serve(address)
        .await?;
    app.context.close();
    Ok(())
}
