//! Potluck's share service and web market, as a library so the tests can
//! run it whole: see main.rs for the binary.

pub mod api;
pub mod arcade;
pub mod arcade_web;
pub mod avatar;
pub mod boards;
pub mod checks;
pub mod codes;
pub mod config;
pub mod console;
pub mod db;
pub mod devices;
pub mod discover;
pub mod fleet;
pub mod follows;
pub mod games;
pub mod forgejo;
pub mod friends;
pub mod groups;
pub mod highlight;
pub mod identity;
pub mod jams;
pub mod limits;
pub mod live;
pub mod makers;
pub mod makers_web;
pub mod market;
pub mod pieces;
pub mod playtest;
pub mod playtest_guide;
pub mod playtest_web;
pub mod privacy;
pub mod public;
pub mod review;
pub mod schedule;
pub mod servers;
pub mod sql;
pub mod store;
pub mod tags;
pub mod testmode;
pub mod testpg;
pub mod saves;
pub mod saves_web;
pub mod shop;
pub mod shop_web;
pub mod video;
pub mod video_web;
pub mod web;
pub mod web_discover;
pub mod worlds;

#[cfg(test)]
mod playtest_tests;
#[cfg(test)]
mod tests;

/// Every route: the game's API, files by hash, and the web pages.
/// With `console_listen` set the console isn't among them: it has a
/// listener of its own (`console_router`).
pub fn router(app: std::sync::Arc<market::App>) -> axum::Router {
    let mut r = api::routes().merge(public::routes()).merge(fleet::routes());
    if app.cfg.console_listen.is_empty() {
        r = r.merge(console::routes()).merge(console::signin_routes());
    }
    r.merge(web::routes())
        .merge(web_discover::routes())
        .layer(axum::extract::DefaultBodyLimit::max(2 * 1024 * 1024))
        // apart from the rest: a screenshot is bigger than anything else sent
        .merge(playtest_web::routes())
        .merge(saves_web::routes())
        .merge(arcade_web::routes())
        .merge(video_web::routes())
        .merge(makers_web::routes())
        .merge(shop_web::routes())
        .with_state(app)
}

/// The fleet's console alone, for its own listener (a Tailscale address).
pub fn console_router(app: std::sync::Arc<market::App>) -> axum::Router {
    console::routes()
        .merge(console::signin_routes())
        .merge(web::assets())
        .route("/", axum::routing::get(|| async { axum::response::Redirect::to("/fleet") }))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .with_state(app)
}

/// Serves the market on a listener until the process stops (the game's
/// tests run one this way).
pub async fn serve(listener: tokio::net::TcpListener, app: std::sync::Arc<market::App>) -> std::io::Result<()> {
    axum::serve(listener, router(app)).await
}
