//! Colors for what is printed after the app has ended. Inside of the app, use `<Text color>`.

pub fn dim(text: &str) -> String {
    format!("\x1b[2m{text}\x1b[22m")
}

pub fn green(text: &str) -> String {
    format!("\x1b[32m{text}\x1b[39m")
}

pub fn yellow(text: &str) -> String {
    format!("\x1b[33m{text}\x1b[39m")
}
