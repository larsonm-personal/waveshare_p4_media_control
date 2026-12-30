fn main() {
    match std::env::args().nth(1).as_deref() {
        None => puck_probes::ir::check(),
        #[cfg(feature = "ir-home")]
        Some("--home") => puck_probes::ir::home_taps(),
        _ => panic!("expected no arguments or --home"),
    }
    println!("IR pack checks passed");
}
#[test]
fn compiled_pack() {
    puck_probes::ir::check();
}
#[test]
#[cfg(feature = "ir-home")]
fn home() {
    puck_probes::ir::home_taps();
}
