//! A Vela hangmotor ([`vela_engine`]) Dart-kötése. A Dart oldalt a `flutter_rust_bridge`
//! generálja az [`api`] modulból: `flutter_rust_bridge_codegen generate` a csomag mappájában.

#[cfg(target_os = "android")]
mod android;
pub mod api;
#[allow(unsafe_op_in_unsafe_fn, clippy::all)]
mod frb_generated;
mod system_imp;
