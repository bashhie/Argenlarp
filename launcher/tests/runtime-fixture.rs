//! Synthetic runtime for desktop integration tests. Never loads a game or edits input files.
use std::{env, thread, time::Duration};
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version") { println!("larp 0.0.0-test-fixture"); return }
    match args.first().map(String::as_str) {
        Some("config") => { println!("Runtime configuration inspection (synthetic fixture)"); eprintln!("Diagnostic standard error captured"); }
        Some("translate") => { println!("PROGRESS 1/2"); thread::sleep(Duration::from_millis(300)); println!("PROGRESS 2/2"); }
        Some("run") => {
            println!("ARGV {}", serde_free_json(&args));
            println!("Synthetic runtime process started; no game loaded.");
            eprintln!("Synthetic stderr capture");
            if args.iter().any(|a|a=="fixture-fail") { std::process::exit(7) }
            thread::sleep(Duration::from_secs(30));
        }
        _ => std::process::exit(2),
    }
}
fn serde_free_json(args: &[String]) -> String { format!("{:?}",args) }
