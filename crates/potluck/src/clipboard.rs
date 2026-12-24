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
    #[cfg(target_os = "android")]
    return String::new();
    #[cfg(not(target_os = "android"))]
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Ok(s) => tidy(&s),
        Err(_) => String::new(),
    }
}

/// Puts text on the clipboard; false where there's none.
pub fn copy(s: &str) -> bool {
    #[cfg(test)]
    if test::FAKE.with(|f| f.borrow().is_some()) {
        test::FAKE.with(|f| *f.borrow_mut() = Some(s.to_string()));
        return true;
    }
    // Android's is reached through Java, which nothing here does yet
    #[cfg(target_os = "android")]
    {
        let _ = s;
        false
    }
    #[cfg(not(target_os = "android"))]
    {
        // on Linux what's copied goes when the one that copied it does, so it's kept
        static HELD: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
        let Ok(mut held) = HELD.lock() else { return false };
        if held.is_none() {
            *held = arboard::Clipboard::new().ok();
        }
        held.as_mut().is_some_and(|c| c.set_text(s.to_string()).is_ok())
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
