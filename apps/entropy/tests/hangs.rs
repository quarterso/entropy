//! A small bad file is answered. Each input here gets 10 seconds, and an answer that says "no" or names the fault is an
//! answer. What must not happen is that the window waits for ever, or that the program runs out of memory.

use std::time::Duration;

/// Runs `f` on another thread and fails when it has not answered within 10 seconds.
fn answered<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || _ = tx.send(f()));
    rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("{what}: no answer within 10 seconds"))
}

#[test]
fn a_csv_with_one_huge_line_is_answered() {
    answered("one line of 10 MB", || {
        let mut text = String::from("a,b\n1,2\n");
        text.push_str(&"x".repeat(10_000_000));
        text.push_str("\n3,4\n");
        let _ = entropy::sheet::Sheet::read(text.as_bytes());
        let _ = entropy::lists::read_any("big.csv", text.as_bytes());
    });
}

#[test]
fn a_csv_with_a_million_columns_is_answered() {
    answered("a million columns", || {
        let names: Vec<String> = (0..1_000_000).map(|i| format!("c{i}")).collect();
        let text = format!("{}\n{}\n{}\n", names.join(","), vec!["1"; 1_000_000].join(","), vec!["2"; 1_000_000].join(","));
        let e = entropy::sheet::Sheet::read(text.as_bytes()).unwrap_err();
        assert!(e.contains("1000000 columns"), "{e}");
        // The window opens a text file with this one, which falls back to the reader of lists.
        assert!(entropy::lists::read_any("wide.csv", text.as_bytes()).is_err());
    });
    // The same with every name alike: the names have to be told apart one by one.
    answered("a million columns of one name", || {
        let text = format!("{}\n{}\n", vec!["a"; 1_000_000].join(","), vec!["1"; 1_000_000].join(","));
        assert!(entropy::sheet::Sheet::read(text.as_bytes()).is_err());
    });
}

#[test]
fn a_notebook_with_a_giant_output_is_answered() {
    answered("an output of 22 MB", || {
        let big = "line of output\n".repeat(1_500_000);
        let nb = serde_json::json!({"cells": [{"cell_type": "code", "execution_count": 1, "id": "a", "metadata": {}, "source": "print()", "outputs": [{"output_type": "stream", "name": "stdout", "text": big}]}], "metadata": {}, "nbformat": 4, "nbformat_minor": 5});
        let n = entropy::notebook::Notebook::read(&nb.to_string()).unwrap();
        let _ = n.write();
    });
}

#[test]
fn json_nested_very_deep_is_answered() {
    answered("100000 levels of JSON", || {
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert!(entropy::notebook::Notebook::read(&deep).is_err());
        let objects = format!("{}1{}", "{\"a\":".repeat(100_000), "}".repeat(100_000));
        // Deeper than the parser reads is refused, with a word, and not run out of stack.
        assert!(entropy::runs::RunMetrics::from_json("deep.json", &objects).is_err());
        assert!(entropy::runs::RunMetrics::from_json("deep.json", &deep).is_err());
    });
}
