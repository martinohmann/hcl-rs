//! Large inputs for testing that the parser's run time grows linearly with the input size.

use std::sync::mpsc;
use std::time::Duration;

/// Objects with `n` items for every kind of object key.
pub fn object_inputs(n: usize) -> Vec<(&'static str, String)> {
    let object = |key: fn(usize) -> String| {
        let items: String = (0..n).map(|i| format!("  {} = 1\n", key(i))).collect();
        format!("x = {{\n{items}}}\n")
    };

    vec![
        ("identifier keys", object(|i| format!("k{i}"))),
        ("string keys", object(|i| format!("\"k{i}\""))),
        ("number keys", object(|i| format!("{i}"))),
        ("parenthesized keys", object(|i| format!("(k{i})"))),
        ("template keys", object(|i| format!("\"${{k}}{i}\""))),
        ("traversal keys", object(|i| format!("(k.a{i})"))),
    ]
}

/// Runs `f` on a separate thread and panics if it does not finish within `timeout`.
pub fn with_timeout(timeout: Duration, f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();

    let handle = std::thread::spawn(move || {
        f();
        let _ = tx.send(());
    });

    match rx.recv_timeout(timeout) {
        Ok(()) => handle.join().unwrap(),
        // The thread panicked, propagate the panic.
        Err(mpsc::RecvTimeoutError::Disconnected) => handle.join().unwrap(),
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("did not finish within {timeout:?}"),
    }
}
