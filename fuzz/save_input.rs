use std::panic;

/// Rust's own abort skips libFuzzer's handler on Windows, so the input wouldn't be saved. C's abort reaches it.
pub fn save_input_on_panic() {
    unsafe extern "C" {
        safe fn abort() -> !;
    }
    panic::set_hook(Box::new(|info| {
        eprintln!("{info}");
        abort();
    }));
}
