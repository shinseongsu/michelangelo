//! The time now and a per-process salt. In the browser (WebAssembly) `SystemTime` is not available, so the
//! page's clock is used there.

/// Milliseconds since 1970 (UTC).
#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// Milliseconds since 1970 (UTC).
#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// A number that differs between processes, so ids made at the same moment by two of them differ.
#[cfg(not(target_arch = "wasm32"))]
pub fn salt() -> u64 {
    u64::from(std::process::id())
}

/// A number that differs between pages, so ids made at the same moment by two of them differ.
#[cfg(target_arch = "wasm32")]
pub fn salt() -> u64 {
    (js_sys::Math::random() * 9_007_199_254_740_991.0) as u64
}
