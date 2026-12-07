//! The system clipboard, for pasting into text fields: Ctrl+V, Shift+Insert
//! (Cmd+V on a Mac) and the keyboard on the screen's Paste key all use it.

/// What's on the clipboard as one line of plain text, or nothing.
pub fn paste() -> String {
    #[cfg(test)]
    if let Some(s) = test::FAKE.with(|f| f.borrow().clone()) {
        return tidy(&s);
    }
    // the browser only hands over the clipboard from a paste event, so
    // pasting there waits for the page to send those on
    #[cfg(target_arch = "wasm32")]
    return String::new();
    #[cfg(not(target_arch = "wasm32"))]
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Ok(s) => tidy(&s),
        Err(_) => String::new(),
    }
}

/// One line, no control characters, no space at either end: a pasted code or
/// address often brings a newline or a space along.
pub fn tidy(s: &str) -> String {
    let line: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.trim().to_string()
}

#[cfg(test)]
pub mod test {
    use std::cell::RefCell;
    thread_local! {
        /// What the clipboard holds in a test, so none needs a desktop.
        pub static FAKE: RefCell<Option<String>> = const { RefCell::new(None) };
    }
}
