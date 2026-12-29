//! A `.json` file that holds one array of records, as most programs and web APIs write it. The engine reads one record on
//! each line, so the array is written again that way into a file of its own, which is removed when it has been read.
//! The bytes of each record are kept as they are, so no number is rounded on the way; only line ends become spaces.

use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Whether the first thing in the file, after a byte order mark and spaces, begins an array.
pub fn is_array(path: &Path) -> bool {
    let Ok(f) = std::fs::File::open(path) else { return false };
    let mut f = BufReader::new(f);
    if f.fill_buf().is_ok_and(|b| b.starts_with(&[0xef, 0xbb, 0xbf])) {
        f.consume(3);
    }
    f.bytes().map_while(Result::ok).find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r')) == Some(b'[')
}

enum At {
    Start,
    First,
    Record,
    After,
    Next,
    End,
}

/// Writes each record of the array on a line of its own. Says how many there are. Anything that is not one whole array of
/// objects is refused, so that a file that was cut is never read as a shorter table.
pub fn lines(from: impl BufRead, to: &mut impl Write) -> Result<usize, String> {
    let (mut at, mut n, mut string, mut escaped) = (At::Start, 0usize, false, false);
    // What closes each bracket that is open in the record.
    let mut open: Vec<u8> = vec![];
    let broken = |n: usize| format!("record {} of the array is not valid JSON", n + 1);
    let object = |n: usize| format!("record {} of the array is not an object such as {{\"name\": value}}, so it is no row of a table", n + 1);
    for (k, b) in from.bytes().enumerate() {
        let b = b.map_err(|e| e.to_string())?;
        if let At::Record = at {
            let mut out = b;
            if string {
                if matches!(b, b'\n' | b'\r') {
                    return Err(broken(n));
                }
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    string = false;
                }
            } else {
                match b {
                    b'"' => string = true,
                    b'{' => open.push(b'}'),
                    b'[' => open.push(b']'),
                    b'}' | b']' if open.pop() != Some(b) => return Err(broken(n)),
                    b'\n' | b'\r' => out = b' ',
                    _ => {}
                }
            }
            to.write_all(&[out]).map_err(|e| e.to_string())?;
            if open.is_empty() {
                to.write_all(b"\n").map_err(|e| e.to_string())?;
                (at, n) = (At::After, n + 1);
            }
            continue;
        }
        if matches!(b, b' ' | b'\t' | b'\n' | b'\r') || (matches!(at, At::Start) && k < 3 && matches!(b, 0xef | 0xbb | 0xbf)) {
            continue;
        }
        at = match (at, b) {
            (At::Start, b'[') => At::First,
            (At::First | At::Next, b'{') => {
                open.push(b'}');
                to.write_all(b"{").map_err(|e| e.to_string())?;
                At::Record
            }
            (At::First | At::After, b']') => At::End,
            (At::After, b',') => At::Next,
            (At::First | At::Next, _) => return Err(object(n)),
            (At::End, _) => return Err("there is more after the end of the array".into()),
            _ => return Err(broken(n)),
        };
    }
    match at {
        At::End => Ok(n),
        _ => Err("the file ends before its array does. It may be cut or damaged".into()),
    }
}

/// The records of the file at `path`, one on each line, in a new file that only this user can read. The caller removes it.
pub fn copy(path: &Path) -> Result<PathBuf, String> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let to = std::env::temp_dir().join(format!("quarter-query-{}-{now}-{}.json", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let from = BufReader::new(std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = BufWriter::new(options.open(&to).map_err(|e| format!("{}: {e}", to.display()))?);
    let done = lines(from, &mut out).and_then(|n| out.flush().map(|()| n).map_err(|e| e.to_string()));
    drop(out);
    match done {
        Ok(n) if n > 0 => Ok(to),
        other => {
            let _ = std::fs::remove_file(&to);
            Err(format!("{}: {}", path.display(), other.err().unwrap_or_else(|| "its array holds no records".into())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::lines;

    fn run(text: &str) -> Result<(usize, String), String> {
        let mut out = vec![];
        lines(text.as_bytes(), &mut out).map(|n| (n, String::from_utf8(out).unwrap()))
    }

    #[test]
    fn each_record_of_an_array_gets_a_line_of_its_own_with_its_bytes_as_they_were() {
        // Brackets and quotes inside words are letters, and the digits of a number stay as they were written.
        let (n, out) = run("\u{feff} [\n  {\"a\": 0.1000000000000000055,\n   \"b\": \"]}, \\\"x\"},\r\n  {\"a\": 2, \"c\": [1, {\"d\": null}]}\n]\n").unwrap();
        assert_eq!(n, 2);
        assert_eq!(out, "{\"a\": 0.1000000000000000055,    \"b\": \"]}, \\\"x\"}\n{\"a\": 2, \"c\": [1, {\"d\": null}]}\n");
        assert_eq!(run("[]").unwrap().0, 0);
    }

    #[test]
    fn what_is_not_one_whole_array_of_objects_is_refused() {
        for text in ["[{\"a\":1}", "[{\"a\":1},", "[{\"a\":1},]", "[{\"a\":1}{\"a\":2}]", "[1,2]", "[{\"a\":1}] x", "[{\"a\":[1}]", "[{\"a\":\"x\ny\"}]", "{\"a\":1}", ""] {
            assert!(run(text).is_err(), "{text:?}");
        }
    }
}
