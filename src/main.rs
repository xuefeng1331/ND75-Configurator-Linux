mod device;
mod dump;
mod proto;
mod picture;
mod store;

const HELP: &str = "usage: nd75            open the app\n       nd75 --dump     print what the keyboard reports, change nothing";

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--dump") => match dump::dump() {
            Ok(text) => print!("{text}"),
            Err(e) => fail(&e.to_string()),
        },
        _ => println!("{HELP}"),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("nd75: {message}");
    std::process::exit(1);
}
