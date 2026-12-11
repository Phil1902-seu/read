mod api;
mod db;
mod scanner;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use tracing_subscriber::EnvFilter;

use crate::api::{build_router, AppState, ScanState};
use crate::db::Database;
use crate::scanner::scan_libraries;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let listen = std::env::var("READ_LISTEN").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let books_dir = PathBuf::from(std::env::var("READ_BOOKS_DIR").unwrap_or_else(|_| "/books".into()));
    let data_dir = PathBuf::from(std::env::var("READ_DATA_DIR").unwrap_or_else(|_| "/data".into()));
    let auth_token = std::env::var("READ_AUTH_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let db_path = data_dir.join("read.db");
    let covers_dir = data_dir.join("covers");
    let uploads_dir = data_dir.join("uploads");
    let _ = std::fs::create_dir_all(&uploads_dir);
    let _ = std::fs::create_dir_all(&covers_dir);
    let db = Database::open(&db_path).expect("failed to open SQLite database");

    if std::env::var("READ_SCAN_ON_START").as_deref() != Ok("false") {
        let report = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
        tracing::info!(?report, "initial book scan completed");
    }

    let state = Arc::new(AppState {
        db,
        books_dir,
        uploads_dir,
        covers_dir,
        auth_token,
        scan: Arc::new(ScanState::default()),
    });

    let app = build_router(state);
    let addr: SocketAddr = listen.parse().expect("invalid READ_LISTEN address");
    tracing::info!(%addr, "read-server listening");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down read-server");
}
