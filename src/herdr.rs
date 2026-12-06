//! What shaun knows about running inside herdr.

/// Set by herdr in each of its terminals to that terminal's ID, e.g. `t2q`.
const TERMINAL_ENV: &str = "HC_TERMINAL_ID";

/// The herdr terminal shaun is running in, from `$HC_TERMINAL_ID`, if it is
/// set and not empty. `None` outside herdr.
pub fn terminal_from_env() -> Option<String> {
    std::env::var(TERMINAL_ENV)
        .ok()
        .filter(|terminal| !terminal.is_empty())
}
