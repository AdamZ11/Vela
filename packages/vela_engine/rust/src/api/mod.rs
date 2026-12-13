//! A Dartból hívható felület. Csak egyszerű adattípusok mennek át (a motor belső típusai
//! nem), így a Dart oldal stabil marad, ha a motor belül változik.

pub mod discovery;
pub mod library;
pub mod player;
pub mod system;

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}
