fn main() {
    let words: Vec<String> = std::env::args_os().skip(1).map(|w| w.to_string_lossy().into_owned()).collect();
    std::process::exit(match words.first().map(String::as_str) {
        Some("--login") => infotransfer::login::run(words.get(1).map_or("ask", String::as_str)),
        Some(first) if !first.starts_with('-') => infotransfer::line::command_line(&words),
        _ => infotransfer::app::run(),
    });
}
