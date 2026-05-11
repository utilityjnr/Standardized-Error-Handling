# Standardized Error Handling — StellarInsights

A Rust backend demonstrating how to replace scattered `Box<dyn Error>` and ad-hoc string errors with a single, centralized `StellarInsightsError` enum. Every API handler returns a typed `Result`, and every error is automatically serialized into a consistent JSON response that the frontend can act on by error code.

---

## Table of Contents

- [Problem Statement](#problem-statement)
- [Solution Overview](#solution-overview)
- [Architecture](#architecture)
- [Project Structure](#project-structure)
- [Dependencies](#dependencies)
- [Error Enum Reference](#error-enum-reference)
- [HTTP Response Contract](#http-response-contract)
- [Code Walkthrough](#code-walkthrough)
  - [error.rs — The Unified Error Type](#errorrs--the-unified-error-type)
  - [main.rs — Axum Router and Handlers](#mainrs--axum-router-and-handlers)
- [Adding New Error Variants](#adding-new-error-variants)
- [Extending with sqlx](#extending-with-sqlx)
- [Running the Project](#running-the-project)
- [Example Requests](#example-requests)
- [Design Decisions](#design-decisions)

---

## Problem Statement

Before this refactor, error handling across the API looked like this:

```rust
// ❌ Before — inconsistent, opaque, frontend-unfriendly
pub async fn get_vault(id: i32) -> Result<Vault, Box<dyn Error>> {
    let vault = db::fetch_vault(id).await?;
    Ok(vault)
}

// Handler returning a plain 500 with no useful body
async fn handler() -> impl IntoResponse {
    match get_vault(99).await {
        Ok(v) => (StatusCode::OK, v.name).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(), // ❌ no detail
    }
}
```

Problems with this approach:
- `Box<dyn Error>` erases the error type — you cannot match on it downstream.
- Every handler duplicates status-code mapping logic.
- The frontend receives a bare `500` with no machine-readable code, forcing it to show a generic message.
- String errors like `"vault not found"` are not enforced — any typo silently ships to production.

---

## Solution Overview

This project introduces a single `StellarInsightsError` enum that:

1. **Names every failure mode explicitly** — `NotFound(i32)`, `Unauthorized`, `Internal(String)`.
2. **Derives human-readable messages** via `thiserror::Error`.
3. **Implements `axum::response::IntoResponse`** so handlers never touch `StatusCode` directly.
4. **Serializes to a stable JSON shape** the frontend can switch on by `error` code.

```
Handler returns Err(StellarInsightsError::NotFound(42))
        │
        ▼
Axum calls StellarInsightsError::into_response()
        │
        ▼
HTTP 404  {"error": "VAULT_NOT_FOUND", "message": "Vault with ID 42 not found"}
```

---

## Architecture

```
┌─────────────────────────────────────────────────────────┐
│                        Client                           │
│              GET /vault/42  →  JSON response            │
└───────────────────────┬─────────────────────────────────┘
                        │ HTTP
┌───────────────────────▼─────────────────────────────────┐
│                    Axum Router                          │
│         route("/vault/:id", get(get_vault))             │
└───────────────────────┬─────────────────────────────────┘
                        │ calls
┌───────────────────────▼─────────────────────────────────┐
│                  API Handler                            │
│   get_vault(id) -> Result<String, StellarInsightsError> │
│                                                         │
│   • Happy path  → Ok(payload)  → 200 response           │
│   • Error path  → Err(variant) → into_response()        │
└───────────────────────┬─────────────────────────────────┘
                        │ Err(_)
┌───────────────────────▼─────────────────────────────────┐
│             StellarInsightsError::into_response()       │
│                                                         │
│   NotFound(id)  → 404  VAULT_NOT_FOUND                  │
│   Unauthorized  → 401  UNAUTHORIZED                     │
│   Internal(_)   → 500  INTERNAL_ERROR                   │
└───────────────────────┬─────────────────────────────────┘
                        │
┌───────────────────────▼─────────────────────────────────┐
│              JSON Error Body (stable contract)          │
│   { "error": "VAULT_NOT_FOUND",                         │
│     "message": "Vault with ID 42 not found" }           │
└─────────────────────────────────────────────────────────┘
```

The key insight: **error-to-HTTP mapping lives in exactly one place** (`impl IntoResponse`). Handlers are pure business logic.

---

## Project Structure

```
stellar-insights/
├── Cargo.toml
└── src/
    ├── error.rs      # StellarInsightsError enum + IntoResponse impl
    └── main.rs       # Axum router, handlers, entry point
```

As the project grows, handlers move into their own modules (`src/api/vault.rs`, etc.) but they all import from the single `error` module — the structure stays flat.

---

## Dependencies

| Crate | Version | Purpose |
|---|---|---|
| `thiserror` | 1.0 | Derive `std::error::Error` + format strings on enum variants |
| `axum` | 0.7 | HTTP framework; `IntoResponse` trait |
| `tokio` | 1 (full) | Async runtime |
| `serde` | 1 | Serialization derive macros |
| `serde_json` | 1 | Build JSON error bodies with `json!()` macro |
| `sqlx` *(optional)* | 0.7 | Database driver; enable with `--features db` |

```toml
[dependencies]
thiserror  = "1.0"
axum       = "0.7"
tokio      = { version = "1", features = ["full"] }
serde      = { version = "1", features = ["derive"] }
serde_json = "1"
sqlx       = { version = "0.7", features = ["runtime-tokio", "postgres"], optional = true }

[features]
default = []
db      = ["sqlx"]
```

---

## Error Enum Reference

```rust
#[derive(Error, Debug)]
pub enum StellarInsightsError {
    #[error("Vault with ID {0} not found")]
    NotFound(i32),          // carries the vault ID that was looked up

    #[error("Unauthorized access to vault")]
    Unauthorized,           // no payload needed

    #[error("Internal server error")]
    Internal(String),       // carries an internal detail string (not sent to client)
}
```

| Variant | Payload | HTTP Status | `error` code |
|---|---|---|---|
| `NotFound(id)` | vault ID | `404 Not Found` | `VAULT_NOT_FOUND` |
| `Unauthorized` | — | `401 Unauthorized` | `UNAUTHORIZED` |
| `Internal(msg)` | internal detail | `500 Internal Server Error` | `INTERNAL_ERROR` |

> The `Internal` variant's payload is intentionally kept server-side. The JSON body only says `"Internal server error"` — no stack traces or internal details leak to the client.

---

## HTTP Response Contract

Every error response follows this exact shape:

```json
{
  "error":   "<MACHINE_READABLE_CODE>",
  "message": "<Human readable description>"
}
```

**Examples:**

```
GET /vault/99
→ 404
{
  "error":   "VAULT_NOT_FOUND",
  "message": "Vault with ID 99 not found"
}
```

```
GET /vault/1  (valid vault, but caller lacks permission)
→ 401
{
  "error":   "UNAUTHORIZED",
  "message": "Unauthorized access to vault"
}
```

```
GET /vault/1  (database is down)
→ 500
{
  "error":   "INTERNAL_ERROR",
  "message": "Internal server error"
}
```

The frontend can now do:

```ts
if (err.error === "VAULT_NOT_FOUND") {
  showToast("That vault doesn't exist.");
} else if (err.error === "UNAUTHORIZED") {
  redirectToLogin();
}
```

---

## Code Walkthrough

### `error.rs` — The Unified Error Type

```rust
use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde_json::json;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum StellarInsightsError {
    #[error("Vault with ID {0} not found")]
    NotFound(i32),

    #[error("Unauthorized access to vault")]
    Unauthorized,

    #[error("Internal server error")]
    Internal(String),
}

impl IntoResponse for StellarInsightsError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            Self::NotFound(id) => (
                StatusCode::NOT_FOUND,
                "VAULT_NOT_FOUND",
                format!("Vault with ID {id} not found"),
            ),
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                self.to_string(),
            ),
            Self::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                self.to_string(),
            ),
        };

        (status, Json(json!({ "error": code, "message": message }))).into_response()
    }
}
```

**What each part does:**

- `#[derive(Error, Debug)]` — `thiserror` generates the `std::error::Error` impl and wires the `#[error("...")]` strings to `Display`.
- `{0}` in the format string — `thiserror` interpolates tuple fields by index, so `NotFound(42)` displays as `"Vault with ID 42 not found"`.
- `impl IntoResponse` — Axum calls this automatically when a handler returns `Err(e)`. No middleware or wrapper needed.
- `json!({ "error": code, "message": message })` — `serde_json`'s macro builds the response body inline without a dedicated struct.

---

### `main.rs` — Axum Router and Handlers

```rust
mod error;

use axum::{extract::Path, routing::get, Router};
use error::StellarInsightsError;

struct Vault {
    id: i32,
    name: String,
}

// Simulated DB fetch — swap this for a real sqlx query
async fn db_fetch_vault(id: i32) -> Option<Vault> {
    if id == 1 {
        Some(Vault { id, name: "Primary Vault".into() })
    } else {
        None
    }
}

// Handler: pure business logic, no StatusCode, no JSON construction
async fn get_vault(Path(id): Path<i32>) -> Result<String, StellarInsightsError> {
    let vault = db_fetch_vault(id)
        .await
        .ok_or(StellarInsightsError::NotFound(id))?;  // ← typed error, not a string

    Ok(format!("Vault {}: {}", vault.id, vault.name))
}

#[tokio::main]
async fn main() {
    let app = Router::new().route("/vault/:id", get(get_vault));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Listening on http://0.0.0.0:3000");
    axum::serve(listener, app).await.unwrap();
}
```

**Key points:**

- `get_vault` returns `Result<String, StellarInsightsError>` — the error type is explicit in the signature.
- `.ok_or(StellarInsightsError::NotFound(id))?` — converts `Option` to `Result` with a typed error, then propagates with `?`. No `match`, no `unwrap`.
- The handler has zero knowledge of HTTP status codes or JSON — that concern lives entirely in `error.rs`.

---

## Adding New Error Variants

1. Add the variant to the enum in `error.rs`:

```rust
#[error("Vault quota exceeded for user {0}")]
QuotaExceeded(i32),
```

2. Add the match arm in `into_response`:

```rust
Self::QuotaExceeded(user_id) => (
    StatusCode::TOO_MANY_REQUESTS,
    "QUOTA_EXCEEDED",
    format!("Vault quota exceeded for user {user_id}"),
),
```

3. Use it in any handler:

```rust
if vault_count >= MAX_VAULTS {
    return Err(StellarInsightsError::QuotaExceeded(user_id));
}
```

The compiler will warn you if you forget the match arm (`non-exhaustive patterns`), making it impossible to silently ship an unhandled error variant.

---

## Extending with sqlx

Enable the `db` feature in `Cargo.toml`:

```toml
[features]
db = ["sqlx"]
```

Add the `#[from]` variant to the enum:

```rust
#[cfg(feature = "db")]
#[error("Database error")]
DatabaseError(#[from] sqlx::Error),
```

Add the match arm:

```rust
#[cfg(feature = "db")]
Self::DatabaseError(_) => (
    StatusCode::INTERNAL_SERVER_ERROR,
    "DATABASE_ERROR",
    "A database error occurred".to_string(),
),
```

Now any `sqlx` error propagates automatically via `?` without a manual `.map_err()`:

```rust
let vault = sqlx::query_as!(Vault, "SELECT * FROM vaults WHERE id = $1", id)
    .fetch_one(&pool)
    .await?;  // sqlx::Error → StellarInsightsError::DatabaseError via #[from]
```

---

## Running the Project

```bash
# Clone / navigate to the project
cd "Standardized Error Handling"

# Run (default features, no sqlx)
cargo run

# Run with database support
cargo run --features db
```

The server starts on `http://0.0.0.0:3000`.

---

## Example Requests

```bash
# Vault exists (id = 1)
curl http://localhost:3000/vault/1
# → 200  "Vault 1: Primary Vault"

# Vault does not exist
curl http://localhost:3000/vault/99
# → 404
# { "error": "VAULT_NOT_FOUND", "message": "Vault with ID 99 not found" }
```

---

## Design Decisions

**Why `thiserror` and not `anyhow`?**
`anyhow` is great for application-level error aggregation where you just want to propagate and log. `thiserror` is the right tool for library/API boundaries where callers (including the HTTP layer) need to match on specific variants. This project is an API — every error variant maps to a distinct HTTP response, so the type information must be preserved.

**Why not a middleware/layer for error mapping?**
Axum's `IntoResponse` on the error type itself is simpler and more local. A middleware approach requires a separate extractor or `HandleError` layer and makes the mapping harder to find. Keeping it in `error.rs` means one file owns the entire error contract.

**Why is `Internal(String)` not exposed in the JSON body?**
Internal details (stack traces, query strings, internal IDs) are a security and information-leakage concern. The `String` payload is available for server-side logging but the client only sees `"Internal server error"`. When structured logging is added, log the full `Internal(msg)` there.

**Why a stable `error` code string instead of just the HTTP status?**
HTTP status codes are coarse. `404` could mean "vault not found", "user not found", or "route not found". A machine-readable code like `VAULT_NOT_FOUND` lets the frontend show the right message without parsing the human-readable `message` string, which may change.
