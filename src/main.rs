mod error;

use axum::{extract::Path, routing::get, Router};
use error::StellarInsightsError;

// Simulated vault type
struct Vault {
    id: i32,
    name: String,
}

// Simulated DB fetch — returns None if vault doesn't exist
async fn db_fetch_vault(id: i32) -> Option<Vault> {
    if id == 1 {
        Some(Vault { id, name: "Primary Vault".into() })
    } else {
        None
    }
}

async fn get_vault(Path(id): Path<i32>) -> Result<String, StellarInsightsError> {
    let vault = db_fetch_vault(id)
        .await
        .ok_or(StellarInsightsError::NotFound(id))?;

    Ok(format!("Vault {}: {}", vault.id, vault.name))
}

#[tokio::main]
async fn main() {
    let app = Router::new().route("/vault/:id", get(get_vault));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Listening on http://0.0.0.0:3000");
    axum::serve(listener, app).await.unwrap();
}
