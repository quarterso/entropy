//! The last round of jobs. Each test starts at a file and runs the command a person runs. The expected numbers
//! were worked out by hand where the comment shows how, and else apart from Entropy with python3.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

fn read(d: &std::path::Path, name: &str) -> String {
    std::fs::read_to_string(d.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Two orders with an object in each and a list of lines: 2 + 1 lines are 3 rows, and an order without lines stays as a row.
#[test]
fn row_4_nested_json_and_xml_become_a_flat_table() {
    let d = folder("r4flat");
    let f = put(&d, "orders.json", r#"[{"id":7,"who":{"name":"Ada, B.","city":"Bonn"},"lines":[{"part":"007","qty":1.10},{"part":"b","qty":12345678901234567890}]},
 {"id":8,"who":{"name":"Cy"},"lines":[{"part":"c","qty":3,"note":null}]},{"id":9,"who":{"name":"Di"},"lines":[]}]"#);
    let (code, o, e) = entropy(&d, &["flatten", &f, "--to", "o.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    // The digits of the file stay: 1.10 and the long number are not changed.
    assert_eq!(read(&d, "o.csv"), "id,who.name,who.city,lines.part,lines.qty,lines.note\n7,\"Ada, B.\",Bonn,007,1.10,\n7,\"Ada, B.\",Bonn,b,12345678901234567890,\n8,Cy,,c,3,null\n9,Di,,,,\n");
    assert!(o.contains("4 rows and 6 columns") && o.contains("each entry of lines is a row"), "{o}");
    // The same orders as XML.
    let x = put(&d, "orders.xml", "<?xml version=\"1.0\"?>\n<orders made=\"today\">\n<order id=\"7\"><who><name>Ada &amp; B</name></who><line><part>007</part><qty>1.10</qty></line><line><part>b</part><qty>2</qty></line></order>\n<order id=\"8\"><who><name>Cy</name></who><line><part>c</part><qty>3</qty></line></order>\n</orders>\n");
    let (code, o, e) = entropy(&d, &["flatten", &x, "--rows", "order", "--to", "x.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "x.csv"), "@id,who.name,line.part,line.qty\n7,Ada & B,007,1.10\n7,Ada & B,b,2\n8,Cy,c,3\n");
    assert!(o.contains("outside of the rows: @made"), "{o}");
    // The flat table answers: 1.10 + 2 + 3.
    let (code, o, e) = entropy(&d, &["sql", "select sum(\"line.qty\") as s from x", "x.csv"]);
    assert!(code == 0 && o.contains("6.1"), "{code} {o}{e}");
    // Lines of JSON, and a list of plain values in one cell.
    let l = put(&d, "log.jsonl", "{\"t\":1,\"tags\":[\"a\",\"b\"],\"v\":[1,2]}\n{\"t\":2,\"tags\":[],\"v\":[3]}\n");
    let (code, _, e) = entropy(&d, &["flatten", &l, "--to", "l.csv"]);
    assert!(code == 2 && e.contains("two lists beside each other") && !d.join("l.csv").exists(), "{code} {e}");
    let (code, o, e) = entropy(&d, &["flatten", &l, "--join", "tags", "--to", "l.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "l.csv"), "t,tags,v\n1,a; b,1\n1,a; b,2\n2,,3\n");
    // A file that was cut, a name that stands twice and no JSON at all are refused, and nothing is written.
    for (name, text) in [("cut.json", "[{\"a\":1},{\"a\":"), ("twice.json", "{\"a\":1,\"a\":2}"), ("odd.json", "{\"a\":01}"), ("lists.json", "[[1,\"a\"],[2,\"b\"]]"), ("cut.xml", "<a><b>1</b>"), ("two.xml", "<a><b>1</b></a><a/>")] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["flatten", &f, "--to", "no.csv"]);
        assert!(code == 2 && !d.join("no.csv").exists() && !e.contains("panicked"), "{name}: {code} {o}{e}");
    }
}

/// A server on this computer that answers each path with what is given, and nothing else.
fn server(pages: Vec<(&'static str, &'static str, &'static str, String)>) -> String {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok);
            let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or("").to_string();
            let head: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
            let key = head.iter().any(|h| h.eq_ignore_ascii_case("authorization: Bearer s3cret"));
            let page = pages.iter().find(|p| p.0 == path).filter(|p| p.0 != "/locked" || key);
            let (status, more, body) = page.map_or(("404 Not Found", "", ""), |p| (p.1, p.2, p.3.as_str()));
            let _ = write!(&s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{more}\r\n{body}", body.len());
        }
    });
    at
}

#[test]
fn row_7_a_public_api_and_a_table_of_a_web_page_become_tables() {
    let d = folder("r7");
    let page = "<!DOCTYPE html><html><body><script>var a = '<table><tr><td>no</td></tr></table>';</script><table><tr><th>x</th></tr><tr><td>1</td></tr></table>\
        <TABLE class=\"a>b\"><thead><tr><th>Alloy</th><th>Yield<br>(MPa)</th><th>Note</th></tr></thead><tbody><tr><td rowspan=2>6061 &amp; 6082</td><td>276</td><td>T6 &lt; T651</td></tr>\
        <tr><td><b>2</b>60</td><td></td></tr><!-- <tr><td>old</td></tr> --><tr><td>7075<td>503<td>&#8722;</tr></tbody></TABLE></body></html>";
    let at = server(vec![
        ("/api?q=1", "200 OK", "Content-Type: application/json; charset=utf-8\r\n", r#"{"count":2,"items":[{"id":1,"at":{"lat":50.10}},{"id":2,"at":{"lat":-3}}]}"#.into()),
        ("/more", "200 OK", "Content-Type: application/json\r\n", r#"{"next":"/more?page=2","items":[{"id":1}]}"#.into()),
        ("/first", "200 OK", "Content-Type: application/json\r\n", r#"{"page":1,"total_pages":3,"items":[{"id":1}]}"#.into()),
        ("/csv", "200 OK", "Content-Type: text/csv\r\n", "a,b\n1,2\n".into()),
        ("/cut", "200 OK", "Content-Type: text/csv\r\n", "a,b\n1,2".into()),
        ("/page", "200 OK", "Content-Type: text/html\r\n", page.into()),
        ("/locked", "200 OK", "Content-Type: text/csv\r\n", "a,b\n3,4\n".into()),
        ("/bad", "500 Server Error", "", "a,b\n1,2\n".into()),
    ]);
    let go = |path: &str, more: &[&str]| entropy(&d, &[&["fetch", &format!("{at}{path}")][..], more].concat());
    let (code, o, e) = go("/api?q=1", &["--rows", "items", "--to", "a.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "a.csv"), "id,at.lat\n1,50.10\n2,-3\n");
    // Where it came from is said, without what stands behind the question mark.
    assert!(o.contains("SHA-256") && o.contains("/api,") && !o.contains("q=1") && o.contains("outside of the rows: count"), "{o}");
    // One page of several is not the whole answer.
    let (code, o, e) = go("/more", &["--rows", "items", "--to", "m.csv"]);
    assert!(code == 5 && o.contains("there are more pages"), "{code} {o}{e}");
    let (code, o, e) = go("/first", &["--rows", "items", "--to", "f.csv"]);
    assert!(code == 5 && o.contains("the field total_pages"), "{code} {o}{e}");
    let (code, o, e) = go("/csv", &["--to", "c.csv"]);
    assert!(code == 0 && read(&d, "c.csv") == "a,b\n1,2\n", "{code} {o}{e}");
    assert_eq!(go("/cut", &["--to", "cut.csv"]).0, 5);
    // A page with two tables asks which. The second has a cell over two rows, signs with names, and cells that nobody closed.
    let (code, _, e) = go("/page", &["--to", "p.csv"]);
    assert!(code == 2 && e.contains("the page has 2 tables"), "{code} {e}");
    let (code, o, e) = go("/page", &["--table", "2", "--to", "p.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "p.csv"), "Alloy,Yield (MPa),Note\n6061 & 6082,276,T6 < T651\n6061 & 6082,260,\n7075,503,\u{2212}\n");
    // An error of the server is no table, although it has the form of one.
    for path in ["/bad", "/nothing", "/locked"] {
        let (code, o, e) = go(path, &["--to", "no.csv"]);
        assert!(code == 2 && !d.join("no.csv").exists(), "{path}: {code} {o}{e}");
    }
    // A key comes from the environment and is not printed.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(["fetch", &format!("{at}/locked"), "--token-env", "MY_KEY", "--to", "k.csv"]).current_dir(&d).env("HOME", me()).env("MY_KEY", "s3cret").output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.code() == Some(0) && !said.contains("s3cret"), "{said}");
    assert_eq!(read(&d, "k.csv"), "a,b\n3,4\n");
    // An address that only looks like this computer gets no key: its host stands behind the @. Nothing is asked, and no password is shown.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(["fetch", "http://localhost:pw@far.invalid/x", "--token-env", "MY_KEY", "--to", "far.csv"]).current_dir(&d).env("HOME", me()).env("MY_KEY", "s3cret").output().unwrap();
    assert!(out.status.code() == Some(2) && String::from_utf8_lossy(&out.stderr).contains("only sent over https"), "{out:?}");
    let (code, o, e) = entropy(&d, &["fetch", &format!("{}/nothing", at.replace("http://", "http://me:pw@")), "--to", "no.csv"]);
    assert!(code == 2 && !format!("{o}{e}").contains("pw"), "{code} {o}{e}");
}

/// A segment of TDMS: the mask, the metadata and the values, with the numbers of its beginning in the small order.
fn segment(mask: u32, meta: &[u8], raw: &[u8]) -> Vec<u8> {
    let mut s = b"TDSm".to_vec();
    s.extend(mask.to_le_bytes());
    s.extend(4713u32.to_le_bytes());
    s.extend(((meta.len() + raw.len()) as u64).to_le_bytes());
    s.extend((meta.len() as u64).to_le_bytes());
    s.extend(meta);
    s.extend(raw);
    s
}

fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace().map(|x| u8::from_str_radix(x, 16).unwrap()).collect()
}

fn long(s: &str) -> Vec<u8> {
    [&(s.len() as u32).to_le_bytes()[..], s.as_bytes()].concat()
}

/// A record of STDF in the order of a PC: the length, the two numbers of its kind, and its fields.
fn record(kind: u8, sub: u8, fields: &[&[u8]]) -> Vec<u8> {
    let body = fields.concat();
    [&(body.len() as u16).to_le_bytes()[..], &[kind, sub], &body].concat()
}

fn short(s: &str) -> Vec<u8> {
    [&[s.len() as u8][..], s.as_bytes()].concat()
}

/// The metadata of the first file are the bytes that NI prints in "TDMS File Format Internal Structure": /'Group' with prop = value and
/// num = 10, and Channel1 with two numbers of four bytes. The values and the other files are laid out by the tables of the two formats.
#[test]
fn row_6_tdms_and_stdf_files_become_tables() {
    let d = folder("r6");
    let bin = |name: &str, b: &[u8]| { std::fs::write(d.join(name), b).unwrap(); name.to_string() };
    let ni = hex("02 00 00 00 08 00 00 00 2F 27 47 72 6F 75 70 27 FF FF FF FF 02 00 00 00 04 00 00 00 70 72 6F 70 20 00 00 00 05 00 00 00 76 61 6C 75 65 \
        03 00 00 00 6E 75 6D 03 00 00 00 0A 00 00 00 13 00 00 00 2F 27 47 72 6F 75 70 27 2F 27 43 68 61 6E 6E 65 6C 31 27 14 00 00 00 03 00 00 00 01 00 00 00 02 00 00 00 00 00 00 00 00 00 00 00");
    // Two chunks of two values, and then a segment that has values alone.
    let whole = [segment(0x0e, &ni, &hex("01 00 00 00 02 00 00 00 03 00 00 00 FC FF FF FF")), segment(0x08, &[], &hex("05 00 00 00 06 00 00 00"))].concat();
    let f = bin("ni.tdms", &whole);
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "ni.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "ni.csv"), "Channel1\n1\n2\n3\n-4\n5\n6\n");
    // Cut inside the last segment: refused, never a short table.
    let f = bin("cut.tdms", &whole[..whole.len() - 3]);
    let (code, _, e) = entropy(&d, &["testfile", &f, "--to", "no.csv"]);
    assert!(code == 2 && e.contains("the file is cut") && !d.join("no.csv").exists(), "{code} {e}");

    // Two interleaved channels of eight bytes with a unit and a step of time, in the group "It's".
    let number = |x: f64| x.to_le_bytes().to_vec();
    let channel = |name: &str, kind: u32, n: u64, size: Option<u64>, props: Vec<Vec<u8>>| {
        let index = [kind.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), n.to_le_bytes().to_vec(), size.map_or(vec![], |s| s.to_le_bytes().to_vec())].concat();
        [long(&format!("/'It''s'/'{name}'")), (index.len() as u32 + 4).to_le_bytes().to_vec(), index, (props.len() as u32).to_le_bytes().to_vec(), props.concat()].concat()
    };
    let text = |k: &str, v: &str| [long(k), 0x20u32.to_le_bytes().to_vec(), long(v)].concat();
    let real = |k: &str, v: f64| [long(k), 10u32.to_le_bytes().to_vec(), number(v)].concat();
    let wave = |unit: &str| vec![text("unit_string", unit), real("wf_increment", 0.5), real("wf_start_offset", 1.)];
    let meta = [2u32.to_le_bytes().to_vec(), channel("U", 10, 3, None, wave("V")), channel("I", 10, 3, None, wave("A"))].concat();
    let raw: Vec<u8> = [1.5, 0.1, 2.5, 0.2, -3.5, 0.3].into_iter().flat_map(number).collect();
    let f = bin("mixed.tdms", &segment(0x2e, &meta, &raw));
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "mixed.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "mixed.csv"), "Time (s),U (V),I (A)\n1,1.5,0.1\n1.5,2.5,0.2\n2,-3.5,0.3\n");
    // Text and times. 2082844800 s lie between 1904 and 1970, and the half of 2^64 is half a second.
    let meta = [2u32.to_le_bytes().to_vec(), channel("Name", 0x20, 2, Some(8 + 5), vec![]), channel("At", 0x44, 2, None, vec![])].concat();
    let time = |s: i64, half: bool| [(if half { 1u64 << 63 } else { 0 }).to_le_bytes(), (s + 2_082_844_800).to_le_bytes()].concat();
    let raw = [2u32.to_le_bytes().to_vec(), 5u32.to_le_bytes().to_vec(), b"abcde".to_vec(), time(0, true), time(86_400, false)].concat();
    let f = bin("text.tdms", &segment(0x0e, &meta, &raw));
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "text.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "text.csv"), "Name,At\nab,1970-01-01T00:00:00.500000Z\ncde,1970-01-02T00:00:00.000000Z\n");
    // The steps of a spectrum are no seconds.
    let meta_hz = [1u32.to_le_bytes().to_vec(), channel("S", 10, 2, None, vec![real("wf_increment", 0.5), text("wf_xunit_string", "Hz")])].concat();
    let two: Vec<u8> = [1., 2.].into_iter().flat_map(number).collect();
    let f = bin("hz.tdms", &segment(0x0e, &meta_hz, &two));
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "hz.csv"]);
    assert!(code == 0 && read(&d, "hz.csv") == "S\n1\n2\n" && o.contains("are in Hz"), "{code} {o}{e}");
    // Scales that stand at the group hold for its channel: these are counts and no volts.
    let count = [long("NI_Number_Of_Scales"), 7u32.to_le_bytes().to_vec(), 2u32.to_le_bytes().to_vec()].concat();
    let group = [long("/'It''s'"), u32::MAX.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), count].concat();
    let scaled = [2u32.to_le_bytes().to_vec(), group, channel("U", 10, 2, None, vec![])].concat();
    let f = bin("scales.tdms", &segment(0x0e, &scaled, &two));
    let (code, _, e) = entropy(&d, &["testfile", &f, "--to", "no.csv"]);
    assert!(code == 2 && e.contains("unscaled values"), "{code} {e}");
    // Raw counts of a card are not given out as volts.
    let f = bin("card.tdms", &segment(0x8e, &meta, &raw));
    assert_eq!(entropy(&d, &["testfile", &f, "--to", "no.csv"]).0, 2);

    // Two parts on two sites whose records come between one another. The second record of test 100 leaves out its limits.
    let far = hex("02 00 00 0A 02 04");
    let mir = record(1, 10, &[&[0; 8], &[1], b"P  ", &[0, 0], b" ", &short("LOT1"), &short("REG33"), &short("n"), &short("T5"), &short("job7")]);
    let ptr = |test: u32, site: u8, flag: u8, value: f32, more: &[u8]| record(15, 10, &[&test.to_le_bytes(), &[1, site, flag, 0], &value.to_le_bytes(), &short("Vout"), &short(""), more]);
    let limits = [&[0x0e, 0, 0, 0][..], &3.2f32.to_le_bytes(), &3.4f32.to_le_bytes(), &short("V")].concat();
    let prr = |site: u8, flag: u8, bin: u16, id: &str| record(5, 20, &[&[1, site, flag], &1u16.to_le_bytes(), &bin.to_le_bytes(), &[0xff, 0xff], &(-32768i16).to_le_bytes(), &(-32768i16).to_le_bytes(), &[0; 4], &short(id)]);
    let body = [mir, record(5, 10, &[&[1, 0]]), record(5, 10, &[&[1, 1]]), ptr(100, 0, 0, 3.25, &limits), ptr(100, 1, 0x80, 3.5, &[]), ptr(101, 1, 0x02, 9., &[]), prr(1, 0x08, 5, "B"), prr(0, 0, 1, "A")].concat();
    let f = bin("lot.stdf", &[far.clone(), body.clone(), record(1, 20, &[&[0; 4]])].concat());
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "lot.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    // The result of test 101 is invalid (bit 1 of its flag). Its cell was empty here, and a few empty cells do not end a verdict now. So it has
    // the word null, which needs a reason.
    assert_eq!(read(&d, "lot.csv"), "part,head,site,test,name,value,unit,low,high,result,part_result,hard_bin,soft_bin\nB,1,1,100,Vout,3.5,V,3.2,3.4,FAIL,FAIL,5,\nB,1,1,101,Vout,null,,,,not checked,FAIL,5,\nA,1,0,100,Vout,3.25,V,3.2,3.4,PASS,PASS,1,\n");
    assert!(o.contains("lot LOT1, part type REG33, tester T5, program job7") && o.contains("2 parts"), "{o}");
    // A drift error (bit 1 of PARM_FLG) makes the value no result, and so does an alarm in a functional test. Bit 1 of the flag of a functional
    // test says nothing. The second part replaces an earlier one, and that is said.
    let drift = record(15, 10, &[&7u32.to_le_bytes(), &[1, 0, 0, 2], &1f32.to_le_bytes(), &short("Iq")]);
    let gate = |flag: u8| record(15, 20, &[&8u32.to_le_bytes(), &[1, 0, flag]]);
    let retest = [far.clone(), record(5, 10, &[&[1, 0]]), drift, gate(0x01), gate(0x02), prr(0, 0x01, 1, "A"), record(1, 20, &[&[0; 4]])].concat();
    let f = bin("flags.stdf", &retest);
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "flags.csv"]);
    assert!(code == 5 && o.contains("1 parts were tested again"), "{code} {o}{e}");
    assert_eq!(read(&d, "flags.csv").lines().skip(1).map(|l| l.split(',').nth(9).unwrap().to_string()).collect::<Vec<_>>(), ["not checked", "not checked", "PASS"]);
    // 5.5 V is beyond the limits of 3.2 to 3.4 V, and the tester calls it a pass.
    let past = [far.clone(), record(5, 10, &[&[1, 0]]), ptr(100, 0, 0, 5.5, &limits), prr(0, 0, 1, "A"), record(1, 20, &[&[0; 4]])].concat();
    let f = bin("past.stdf", &past);
    let (code, o, e) = entropy(&d, &["testfile", &f, "--to", "past.csv"]);
    assert!(code == 5 && o.contains("lie beyond the limits") && read(&d, "past.csv").contains("Vout,5.5,V,3.2,3.4,not checked,"), "{code} {o}{e}");
    // Without its last record the file may be cut, and inside a record it is.
    let f = bin("short.stdf", &[far.clone(), body.clone()].concat());
    let (code, o, _) = entropy(&d, &["testfile", &f, "--to", "short.csv"]);
    assert!(code == 5 && o.contains("may be cut"), "{code} {o}");
    let f = bin("torn.stdf", &[far, body[..body.len() - 2].to_vec()].concat());
    assert_eq!(entropy(&d, &["testfile", &f, "--to", "no.csv"]).0, 2);
}

/// Forty readings 9, 10, 11 again and again against 4 and 16. By python3 the mean is 10 and the mean moving range 52 / 39, so Cpk is
/// 6 / (3 x 1.3333 / 1.128) = 1.692, which passes. One of them went wrong: a flag of STDF, or NaN or an infinite number in TDMS. Its cell was
/// empty, 1 of 40 empty cells needs no reason, and the capability was PASS.
#[test]
fn a_reading_that_went_wrong_is_written_as_null_and_gets_no_pass() {
    let d = folder("r6wrong");
    let value = |i: u32| f64::from(9 + i % 3);
    let made = |name: &str, bytes: Vec<u8>| {
        std::fs::write(d.join(name), bytes).unwrap();
        let to = format!("{name}.csv");
        let (code, o, e) = entropy(&d, &["testfile", name, "--to", &to]);
        assert_eq!(code, 0, "{name}: {o}{e}");
        (to, o)
    };
    let judged = |table: &str, column: &str, more: &[&str]| {
        let (code, o, e) = entropy(&d, &[&["capability", table, column, "--least", "4", "--most", "16"][..], more].concat());
        (code, o + &e)
    };
    let lot = |flag: u8| {
        let mut f = hex("02 00 00 0A 02 04");
        for i in 1..=40u32 {
            let bad = if i == 8 { flag } else { 0 };
            f.extend(record(5, 10, &[&[1, 0]]));
            f.extend(record(15, 10, &[&100u32.to_le_bytes(), &[1, 0, bad, 0], &(value(i) as f32).to_le_bytes(), &short("Vout"), &short("")]));
            f.extend(record(5, 20, &[&[1, 0, 0], &1u16.to_le_bytes(), &1u16.to_le_bytes(), &[0xff, 0xff], &(-32768i16).to_le_bytes(), &(-32768i16).to_le_bytes(), &[0; 4], &short(&format!("P{i}"))]));
        }
        f.extend(record(1, 20, &[&[0; 4]]));
        f
    };
    let (csv, o) = made("good.stdf", lot(0));
    let (code, out) = judged(&csv, "value", &[]);
    assert!(code == 0 && !o.contains("null"), "{code} {o}{out}");
    // Alarm, invalid, unreliable, timeout, aborted.
    for flag in [0x01, 0x02, 0x04, 0x08, 0x20] {
        let (csv, o) = made(&format!("flag{flag}.stdf"), lot(flag));
        assert!(read(&d, &csv).contains("\nP8,1,0,100,Vout,null,,,,not checked,") && o.contains("1 reading has no valid value and is written as null"), "{flag}: {o}");
        let (code, out) = judged(&csv, "value", &[]);
        assert!(code == 5 && out.contains("row 8 (\"null\")") && !out.contains("PASS."), "{flag}: {code} {out}");
        assert_eq!(judged(&csv, "value", &["--leave-out", "the tester timed out"]).0, 0, "{flag}");
    }

    let channel = |name: &str, kind: u32| [long(&format!("/'g'/'{name}'")), 20u32.to_le_bytes().to_vec(), kind.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), 40u64.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), long("unit_string"), 0x20u32.to_le_bytes().to_vec(), long("A")].concat();
    let tdms = |kind: u32, raw: &[u8]| segment(0x0e, &[1u32.to_le_bytes().to_vec(), channel("amps", kind)].concat(), raw);
    // The forty readings and `more`, with `x` in the row `at`.
    let reals = |more: f64, at: u32, x: f64| (1..=40).map(|i| if i == at { x } else { value(i) + more }).collect::<Vec<f64>>();
    let eight = |v: Vec<f64>| v.into_iter().flat_map(f64::to_le_bytes).collect::<Vec<u8>>();
    let four = |v: Vec<f64>| v.into_iter().flat_map(|x| (x as f32).to_le_bytes()).collect::<Vec<u8>>();
    let (csv, _) = made("good.tdms", tdms(10, &eight(reals(0., 0, 0.))));
    let (code, out) = judged(&csv, "amps", &[]);
    assert_eq!(code, 0, "{out}");
    for (name, at, bytes) in [
        ("nan.tdms", 8, tdms(10, &eight(reals(0., 8, f64::NAN)))),
        ("infinite.tdms", 8, tdms(10, &eight(reals(0., 8, f64::INFINITY)))),
        ("small.tdms", 8, tdms(9, &four(reals(0., 8, f64::NAN)))),
        ("first.tdms", 1, tdms(10, &eight(reals(0., 1, f64::NAN)))),
        ("last.tdms", 40, tdms(10, &eight(reals(0., 40, f64::NAN)))),
    ] {
        let (csv, o) = made(name, bytes);
        assert!(o.contains("1 reading has no valid value"), "{name}: {o}");
        let (code, out) = judged(&csv, "amps", &[]);
        assert!(code == 5 && out.contains(&format!("row {at} (\"null\")")) && !out.contains("PASS."), "{name}: {code} {out}");
    }

    // The same runs in a folder. A last reading of NaN was taken for the end of a short channel, and the run was inside of its limits.
    std::fs::create_dir(d.join("runs")).unwrap();
    for (k, more) in [0., 0.1, 0.05, 0.12, 0.02].into_iter().enumerate() {
        std::fs::write(d.join(format!("runs/run{}.tdms", k + 1)), tdms(10, &eight(reals(more, 0, 0.)))).unwrap();
    }
    let go = |to: &str| { let (code, o, e) = entropy(&d, &["testruns", "runs", "--least", "4", "--most", "16", "--to", to]); (code, o + &e) };
    let (code, out) = go("good.html");
    assert_eq!(code, 0, "{out}");
    std::fs::write(d.join("runs/run3.tdms"), tdms(10, &eight(reals(0.05, 40, f64::NAN)))).unwrap();
    let (code, out) = go("last.html");
    assert!(code == 5 && out.contains("Not checked: run3.tdms: 1 of 40 cells of amps (A) have no number"), "{code} {out}");
    // A channel without one good reading is said too.
    std::fs::create_dir(d.join("two")).unwrap();
    let both = [2u32.to_le_bytes().to_vec(), channel("amps", 10), channel("spare", 10)].concat();
    std::fs::write(d.join("two/both.tdms"), segment(0x0e, &both, &eight([reals(0., 0, 0.), vec![f64::NAN; 40]].concat()))).unwrap();
    let (code, o, e) = entropy(&d, &["testruns", "two", "--to", "two.html"]);
    assert!(code == 5 && o.contains("both.tdms: no reading of spare (A) has a number"), "{code} {o}{e}");
}

/// Two million rows, and a table of 15000 columns. Each question is answered with the right number before its time is over, and the time is
/// printed (--nocapture). The numbers 0 to n - 1 have the median (n - 1) / 2 and the sum n (n - 1) / 2.
#[test]
fn row_9_a_big_and_a_very_wide_file_are_answered_without_a_hang() {
    use std::io::Write;
    let d = folder("r9");
    let n = 2_000_000u64;
    let mut f = std::io::BufWriter::new(std::fs::File::create(d.join("big.csv")).unwrap());
    writeln!(f, "id,volts (V),station,flag").unwrap();
    for i in 0..n {
        // 7 has no part in common with n, so every number comes once, in a mixed order.
        writeln!(f, "{i},{},s{},{}", i * 7 % n, i % 5, i % 2).unwrap();
    }
    f.into_inner().unwrap().sync_all().unwrap();
    let wide = 15_000;
    let mut text = (0..wide).map(|c| format!("c{c}")).collect::<Vec<_>>().join(",") + "\n";
    for r in 0..201 {
        text += &((0..wide).map(|c| (c + r).to_string()).collect::<Vec<_>>().join(",") + "\n");
    }
    put(&d, "wide.csv", &text);
    let timed = |args: &[&str]| {
        let began = std::time::Instant::now();
        let mut p = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(&d).env("HOME", me()).env("XDG_CONFIG_HOME", me()).env("APPDATA", me()).stdout(std::fs::File::create(d.join("said")).unwrap()).spawn().unwrap();
        let code = loop {
            if let Some(s) = p.try_wait().unwrap() {
                break s.code();
            }
            if began.elapsed().as_secs() > 300 {
                let _ = p.kill();
                panic!("{args:?}: no answer within 300 seconds");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        println!("{args:?}: {:.1} s", began.elapsed().as_secs_f64());
        (code, read(&d, "said"))
    };
    let (code, o) = timed(&["percentile", "big.csv", "volts", "--p", "50"]);
    assert_eq!(code, Some(0), "{o}");
    near(after(&o, "P50"), 999_999.5, 0.11, "median");
    let (code, o) = timed(&["sql", "select count(*) as n, sum(id) as s from big", "big.csv"]);
    assert!(code == Some(0) && o.contains("2000000") && o.contains("1999999000000"), "{code:?} {o}");
    let (code, o) = timed(&["percentile", "wide.csv", "c14999", "--p", "50"]);
    assert_eq!(code, Some(0), "{o}");
    near(after(&o, "P50"), 15_099., 1e-9, "median of the last column");
    let (code, o) = timed(&["sql", "select max(c14999) as m from wide", "wide.csv"]);
    assert!(code == Some(0) && o.contains("15199"), "{code:?} {o}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// Values that are made out of the 199 places of a normal curve by a known Johnson curve, one of each family. The transformation has to find
/// that curve again and give the places back. The parameters and the largest miss were also worked out apart in python (0.00004, 0.00004, 0.0011).
#[test]
fn row_32_johnson_finds_the_curve_that_made_the_values() {
    let d = folder("r32");
    let z: Vec<f64> = (1..=199).map(|i| entropy::dist::norm_q((f64::from(i) - 0.5) / 199.)).collect();
    let made: [(&str, &str, Vec<f64>, [f64; 2], f64); 3] = [
        ("su", "SU (no ends)", z.iter().map(|z| 10. + 2. * ((z + 1.) / 1.5).sinh()).collect(), [-1., 1.5], 1e-3),
        ("sb", "SB (ends at ", z.iter().map(|z| 1. + 5. / (1. + (-(z - 0.8) / 0.9).exp())).collect(), [0.8, 0.9], 1e-3),
        ("sl", "SL (one end at ", z.iter().map(|z| 3. + ((z - 1.) / 2.).exp()).collect(), [1., 2.], 1e-2),
    ];
    for (name, family, x, [gamma, eta], miss) in made {
        // Out of order, and with a blank that stays blank.
        let cells: Vec<String> = (0..199).map(|i| format!("{i},{}\n", x[i * 50 % 199])).collect();
        let f = put(&d, &format!("{name}.csv"), &format!("id,x (mm)\n{}200,\n", cells.concat()));
        let to = format!("{name}-new.csv");
        let (code, o, e) = entropy(&d, &["transform", &f, "x", "--johnson", "--to", &to]);
        assert_eq!(code, 0, "{name}: {o}{e}");
        assert!(o.contains(family), "{name}: {o}");
        near(after(&o, "y = "), gamma, 5e-3, "gamma");
        near(after(&o, " + "), eta, 5e-3, "eta");
        let new = read(&d, &to);
        let rows: Vec<Vec<&str>> = new.lines().filter(|l| !l.starts_with('#')).skip(1).map(|l| l.split(',').collect()).collect();
        assert_eq!((rows.len(), rows[199][2]), (200, ""), "{new}");
        for (i, r) in rows[..199].iter().enumerate() {
            near(r[2].parse().unwrap(), z[i * 50 % 199], miss, name);
        }
    }
    // Two groups far apart are no one curve.
    let two: String = (0..100).map(|i| format!("{},{}\n", i, if i % 2 == 0 { 1. } else { 9. } + 0.001 * f64::from(i))).collect();
    let f = put(&d, "two.csv", &format!("id,x\n{two}"));
    let (code, o, _) = entropy(&d, &["transform", &f, "x", "--johnson", "--to", "no.csv"]);
    assert!(code == 5 && o.contains("still not normal") && !d.join("no.csv").exists(), "{code} {o}");
}

/// Three runs of 1.5, 2.5 and 4 A: over 2 A there are 2. After a row more in the file the same question says 3.
#[test]
fn row_14_a_question_is_kept_and_asked_again() {
    let d = folder("r14");
    put(&d, "runs.csv", "id,amps\n1,1.5\n2,2.5\n3,4\n");
    let q = "select count(*) as n from runs where amps > 2";
    let (code, o, e) = entropy(&d, &["ask", "--save", "strong", q, "runs.csv", "--about", "Runs over 2 A"]);
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = entropy(&d, &["ask", "strong"]);
    assert!(code == 0 && o == "n\n2\n" && e.contains(q), "{code} {o:?}{e}");
    put(&d, "runs.csv", "id,amps\n1,1.5\n2,2.5\n3,4\n4,9\n");
    let (code, o, _) = entropy(&d, &["ask", "Strong", "--to", "n.csv"]);
    assert!(code == 0 && read(&d, "n.csv") == "n\n3\n", "{code} {o}");
    // The list names it, a folder that moved still answers, and a name is not taken twice.
    let (_, o, _) = entropy(&d, &["ask", "--list"]);
    assert!(o.contains("1 questions") && o.contains("strong: Runs over 2 A") && o.contains("of runs.csv, saved 20"), "{o}");
    let moved = d.with_extension("moved");
    let _ = std::fs::remove_dir_all(&moved);
    std::fs::rename(&d, &moved).unwrap();
    let book = moved.join("questions.toml").to_string_lossy().into_owned();
    let other = folder("r14-else");
    let (code, o, e) = entropy(&other, &["ask", "strong", "--book", &book]);
    assert!(code == 0 && o == "n\n3\n", "{code} {o}{e}");
    assert_eq!(entropy(&moved, &["ask", "--save", "strong", q, "runs.csv"]).0, 2);
    // A question that cannot be asked is not kept, and one in the book may not write a file.
    let kept = read(&moved, "questions.toml");
    assert_eq!(entropy(&moved, &["ask", "--save", "odd", "select volts from runs", "runs.csv"]).0, 2);
    assert_eq!(read(&moved, "questions.toml"), kept);
    put(&moved, "questions.toml", &format!("{kept}\n[[question]]\nname = \"bad\"\nsql = \"copy (select 1) to 'x.csv'\"\nfiles = [\"runs.csv\"]\n"));
    assert_eq!(entropy(&moved, &["ask", "bad"]).0, 2);
    assert!(!moved.join("x.csv").exists());
    let (code, _, e) = entropy(&moved, &["ask", "weak"]);
    assert!(code == 2 && e.contains("The questions are strong, bad"), "{code} {e}");
    assert_eq!(entropy(&moved, &["ask", "--drop", "bad"]).0, 0);
    assert_eq!(entropy(&moved, &["ask", "bad"]).0, 2);
}

/// The sums of 1.5 + 2.5 for M1 and 4 for M2 go into a new table, a second answer behind them, and nothing goes in by halves.
#[test]
fn row_15_an_answer_goes_back_into_a_database_table() {
    let d = folder("r15");
    put(&d, "runs.csv", "motor,amps,day\nM1,1.5,2026-12-01\nM1,2.5,2026-12-02\nM2,4,2026-12-02\n");
    let sums = "select motor, sum(amps) as amps, count(*) as n, max(day) as last from runs group by motor order by motor";
    let go = |q: &str, more: &[&str]| entropy(&d, &[&["put", q, "runs.csv", "--into", "lab.sqlite", "--table", "sums"][..], more].concat());
    let (code, o, e) = go(sums, &[]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("2 rows written to the table sums in lab.sqlite, which has 2 rows now and is new."), "{o}");
    let back = |q: &str| { let (code, o, e) = entropy(&d, &["sql", q, "lab.sqlite", "--to", "back.csv"]); assert_eq!(code, 0, "{o}{e}"); let t = read(&d, "back.csv"); std::fs::remove_file(d.join("back.csv")).unwrap(); t };
    let all = "select motor, amps * 2 as twice, n, substr(last, 1, 10) as last from sums order by motor, n";
    assert_eq!(back(all), "motor,twice,n,last\nM1,8.0,2,2026-12-02\nM2,8.0,1,2026-12-02\n");
    // The table is there now, so it is not written over without a word.
    let (code, _, e) = go(sums, &[]);
    assert!(code == 2 && e.contains("is there already, with 2 rows"), "{code} {e}");
    let (code, o, e) = go("select 'M3' as motor, 7 as n, 0.5 as amps, '2026-12-03' as last", &["--append"]);
    assert!(code == 0 && o.contains("3 rows now and had 2 before"), "{code} {o}{e}");
    assert_eq!(back("select count(*) as n, sum(n) as s from sums"), "n,s\n3,10\n");
    // Other columns, words in a column of numbers: nothing changes.
    for q in ["select motor from runs", "select motor, 'many' as amps, 1 as n, day as last from runs"] {
        let (code, _, e) = go(q, &["--append"]);
        assert!(code == 2 && e.contains("Nothing was changed"), "{q}: {code} {e}");
    }
    assert_eq!(back("select count(*) as n from sums"), "n\n3\n");
    let (code, o, e) = go(sums, &["--replace"]);
    assert!(code == 0 && o.contains("The 3 rows that it had are gone"), "{code} {o}{e}");
    assert_eq!(back("select count(*) as n from sums"), "n\n2\n");
    // Nothing to add to: no empty file is left behind.
    let (code, _, e) = entropy(&d, &["put", "select 1 as a", "runs.csv", "--into", "none.sqlite", "--table", "t", "--append"]);
    assert!(code == 2 && e.contains("no table t to add to") && !d.join("none.sqlite").exists(), "{code} {e}");
    // A file that is no database is not touched.
    put(&d, "notes.txt", "my notes\n");
    assert_eq!(entropy(&d, &["put", "select 1 as a", "runs.csv", "--into", "notes.txt", "--table", "t"]).0, 2);
    assert_eq!(read(&d, "notes.txt"), "my notes\n");
}

/// The same into a table of a Postgres server, where QUARTER_PG names one. Its table is named after this run and stays there. Without a
/// server only the refusals are tried, and the words SKIPPED say that the job was not proven.
#[test]
fn row_15_an_answer_goes_into_a_table_of_a_server() {
    let d = folder("r15pg");
    put(&d, "runs.csv", "motor,amps,day\nM1,1.5,2026-12-01\nM1,2.5,2026-12-02\nM2,4,2026-12-02\n");
    // Nobody listens on port 1. The password of the address is not shown.
    let (code, o, e) = entropy(&d, &["put", "select 1 as a", "runs.csv", "--into", "postgres://me:pw7x@127.0.0.1:1/lab", "--table", "t"]);
    assert!(code == 2 && e.contains("Nothing was changed") && e.contains("postgres://me@127.0.0.1:1/lab") && !format!("{o}{e}").contains("pw7x"), "{code} {o}{e}");
    let Ok(at) = std::env::var("QUARTER_PG") else { return println!("SKIPPED: QUARTER_PG names no server") };
    let table = format!("entropy_row_15_{}", std::process::id());
    let go = |q: &str, more: &[&str]| entropy(&d, &[&["put", q, "runs.csv", "--into", &at, "--table", &table][..], more].concat());
    let sums = "select motor, sum(amps) as amps, count(*) as n, max(day) as last from runs group by motor order by motor";
    let (code, o, e) = go(sums, &[]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("which has 2 rows now and is new."), "{o}");
    let (code, _, e) = go(sums, &[]);
    assert!(code == 2 && e.contains("is there already, with 2 rows"), "{code} {e}");
    let (code, o, e) = go("select 'M3' as motor, 7 as n, 0.5 as amps, max(day) as last from runs", &["--append"]);
    assert!(code == 0 && o.contains("3 rows now and had 2 before"), "{code} {o}{e}");
    let (code, _, e) = go("select motor, 'many' as amps, 1 as n, day as last from runs", &["--append"]);
    assert!(code == 2 && e.contains("Nothing was changed"), "{code} {e}");
    // Read back by the reader that asks a server.
    let (code, o, e) = entropy(&d, &["sql", &format!("select motor, amps * 2 as twice, n from {table} order by motor"), &at, "--to", "back.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "back.csv"), "motor,twice,n\nM1,8.0,2\nM2,8.0,1\nM3,1.0,7\n");
    let (code, o, e) = go(sums, &["--replace"]);
    assert!(code == 0 && o.contains("The 3 rows that it had are gone"), "{code} {o}{e}");
}

/// Numbers by chance that are the same each time, from 0 to 1.
fn chance(n: u64) -> impl FnMut() -> f64 {
    let mut s = n;
    move || {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (s >> 33) as f64 / (1u64 << 31) as f64
    }
}

/// amps = 5 + 3 a - 2 b with a little noise, and hot when a + b is over 1.1. The rows from 300 on are held out.
fn made_rows() -> Vec<(f64, f64, f64, &'static str)> {
    let mut c = chance(7);
    (0..400).map(|_| { let (a, b) = (c(), c()); (a, b, 5. + 3. * a - 2. * b + 0.02 * (c() - 0.5), if a + b > 1.1 { "hot" } else { "fine" }) }).collect()
}

fn table_of(rows: &[(f64, f64, f64, &str)]) -> String {
    format!("a,b,amps,state\n{}", rows.iter().map(|r| format!("{},{},{},{}\n", r.0, r.1, r.2, r.3)).collect::<String>())
}

/// The model learns from 300 rows and tells 100 others. Its errors are worked out here from the file, against the formula that made it.
#[test]
fn row_74_a_model_is_trained_and_scored_on_held_out_rows() {
    let d = folder("r74");
    let all = made_rows();
    put(&d, "old.csv", &table_of(&all[..300]));
    put(&d, "new.csv", &table_of(&all[300..]));
    let (code, o, e) = entropy(&d, &["learn", "old.csv", "--tell", "amps", "--from", "a,b", "--kind", "line", "--save", "amps.model"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Scores on rows that were not used for training"), "{o}");
    let said = after(line(&o, "Linear model"), "mean absolute error ");
    let baseline = after(line(&o, "Baseline"), "mean absolute error ");
    let (code, told, e) = entropy(&d, &["tell", "amps.model", "new.csv"]);
    assert_eq!(code, 0, "{told}{e}");
    let told: Vec<f64> = told.lines().skip(1).map(|l| l.parse().unwrap()).collect();
    assert_eq!(told.len(), 100);
    let off = told.iter().zip(&all[300..]).map(|(t, r)| (t - r.2).abs()).sum::<f64>() / 100.;
    // The noise alone is 0.005 on the average. What the model said of itself holds for rows that it never saw.
    assert!(off < 0.01 && said < 0.01 && (off - said).abs() < 0.003 && baseline > 0.5, "held out {off}, said {said}, baseline {baseline}");
    // A score of classes too: 100 held-out rows, counted here.
    let (code, o, e) = entropy(&d, &["learn", "old.csv", "--tell", "state", "--from", "a,b", "--kind", "line", "--save", "state.model"]);
    assert_eq!(code, 0, "{o}{e}");
    let (_, told, _) = entropy(&d, &["tell", "state.model", "new.csv"]);
    let right = told.lines().skip(1).zip(&all[300..]).filter(|(t, r)| t.trim_matches('"') == r.3).count();
    assert!(right >= 90, "{right} of 100");
}

fn line<'a>(o: &'a str, label: &str) -> &'a str {
    o.lines().map(str::trim_start).find(|l| l.starts_with(label)).unwrap_or_else(|| panic!("no line {label:?} in:\n{o}"))
}

/// Every score that is printed is worked out again here from the predictions that the command wrote.
#[test]
fn row_75_models_are_compared_by_precision_recall_and_errors() {
    let d = folder("r75");
    put(&d, "runs.csv", &table_of(&made_rows()));
    let kinds = [("plain", "Baseline"), ("line", "Linear model"), ("tree", "Decision tree"), ("forest", "Random forest"), ("boosted", "Boosted trees"), ("net", "Small neural network")];
    let columns = |name: &str| -> Vec<Vec<String>> { read(&d, name).lines().map(|l| l.split(',').map(String::from).collect()).collect() };
    let numbers = |o: &str, name: &str| -> Vec<f64> { line(o, name)[name.len()..].split_whitespace().map(|x| x.parse().unwrap()).collect() };
    let (code, o, e) = entropy(&d, &["models", "runs.csv", "--tell", "state", "--from", "a,b", "--to", "state.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let t = columns("state.csv");
    assert_eq!((t.len(), t[0][1].as_str()), (401, "state"));
    for (word, name) in kinds {
        let k = t[0].iter().position(|n| n == word).unwrap();
        let count = |truth: &str, told: &str| t[1..].iter().filter(|r| r[1] == truth && r[k] == told).count() as f64;
        let classes = [("hot", "fine"), ("fine", "hot")];
        let part = |a: f64, b: f64| if b > 0. { a / b } else { 0. };
        let mean = |f: &dyn Fn(f64, f64, f64) -> f64| classes.iter().map(|(c, other)| f(count(c, c), count(other, c), count(c, other))).sum::<f64>() / 2.;
        let want = [(count("hot", "hot") + count("fine", "fine")) / 400., mean(&|tp, fp, _| part(tp, tp + fp)), mean(&|tp, _, no| part(tp, tp + no)), mean(&|tp, fp, no| part(2. * tp, 2. * tp + fp + no))];
        for (got, want) in numbers(&o, name).iter().zip(want) {
            near(*got, want, 0.00051, name);
        }
    }
    assert!(o.contains("hot: precision") && o.contains("as hot"), "{o}");
    let (code, o, e) = entropy(&d, &["models", "runs.csv", "--tell", "amps", "--from", "a,b", "--to", "amps.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let t = columns("amps.csv");
    let truth: Vec<f64> = t[1..].iter().map(|r| r[1].parse().unwrap()).collect();
    let middle = truth.iter().sum::<f64>() / 400.;
    for (word, name) in kinds {
        let k = t[0].iter().position(|n| n == word).unwrap();
        let off: Vec<f64> = t[1..].iter().zip(&truth).map(|(r, y)| r[k].parse::<f64>().unwrap() - y).collect();
        let square = off.iter().map(|x| x * x).sum::<f64>();
        let want = [off.iter().map(|x| x.abs()).sum::<f64>() / 400., (square / 400.).sqrt(), off.iter().fold(0., |m: f64, x| m.max(x.abs())), 1. - square / truth.iter().map(|y| (y - middle).powi(2)).sum::<f64>()];
        let got = numbers(&o, name);
        assert_eq!(got.len(), 4, "{o}");
        for (got, want) in got.iter().zip(want) {
            near(*got, want, 1e-4, name);
        }
    }
    // The line made the numbers, so it stands right behind the baseline.
    let place = |n: &str| o.find(n).unwrap();
    assert!(place("Baseline") < place("Linear model") && kinds[2..].iter().all(|k| place("Linear model") < place(k.1)), "{o}");
}

/// amps = 5 + 3 a - 2 b: 6 at (1, 1) is outside of what was learned, 5.5 at (0.5, 0.5) is not.
#[test]
fn row_77_a_saved_model_is_used_on_new_rows() {
    let d = folder("r77");
    put(&d, "old.csv", &table_of(&made_rows()));
    assert_eq!(entropy(&d, &["learn", "old.csv", "--tell", "amps", "--from", "a,b", "--kind", "line", "--save", "amps.model"]).0, 0);
    // The columns in another order, one more, and none of the answer.
    put(&d, "new.csv", "serial,b,a\nX1,0.5,0.5\nX2,0.2,0.9\nX3,0.9,0.1\n");
    let (code, o, e) = entropy(&d, &["tell", "amps.model", "new.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let told: Vec<f64> = o.lines().skip(1).map(|l| l.parse().unwrap()).collect();
    assert_eq!((o.lines().next(), told.len()), (Some("\"amps, predicted\""), 3));
    for (t, want) in told.iter().zip([5.5, 7.3, 3.5]) {
        near(*t, want, 0.02, "amps");
    }
    put(&d, "far.csv", "a,b\n40,0.5\n0.5,0.5\n");
    let (_, _, e) = entropy(&d, &["tell", "amps.model", "far.csv"]);
    assert!(e.contains("a is outside the range of the training data in 1 of 2 rows"), "{e}");
    // A table without a column that the model needs, and a model that was changed, give no numbers.
    put(&d, "less.csv", "a,c\n0.5,1\n0.4,2\n");
    let (code, o, e) = entropy(&d, &["tell", "amps.model", "less.csv"]);
    assert!(code == 2 && o.is_empty() && e.contains("no column b"), "{code} {o}{e}");
    let model = read(&d, "amps.model");
    put(&d, "cut.model", &model[..model.len() / 2]);
    assert_eq!(entropy(&d, &["tell", "cut.model", "new.csv"]).0, 2);
}

/// y is 1 or 0 as a chess board of 2 by 2 fields: no single question about a or b helps, two one behind the other tell it all. So a tree
/// of depth 1 is wrong for about half, and one of depth 2 or more is nearly always right.
#[test]
fn row_79_settings_are_tried_on_folds_and_the_score_is_of_other_rows() {
    let d = folder("r79");
    let mut c = chance(3);
    let rows: Vec<(f64, f64)> = (0..400).map(|_| (c(), c())).collect();
    let board = |a: f64, b: f64| if (a > 0.5) != (b > 0.4) { "black" } else { "white" };
    put(&d, "t.csv", &format!("a,b,field\n{}", rows.iter().map(|(a, b)| format!("{a},{b},{}\n", board(*a, *b))).collect::<String>()));
    let (code, o, e) = entropy(&d, &["tune", "t.csv", "--tell", "field", "--kind", "tree", "deep=1,6", "least=5,150", "--save", "t.model"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("400 rows in 5 folds, 4 settings") && o.contains("Best: deep=6 least=5."), "{o}");
    let wrong = |s: &str| after(line(&o, s), "each class alike ");
    assert!(wrong("deep=1 least=5") > 0.25 && wrong("deep=6 least=5") < 0.1, "{o}");
    let honest = after(line(&o, "Score of this choice"), "each class alike ");
    assert!(honest < 0.1 && honest >= wrong("deep=6 least=5") - 1e-9, "{o}");
    // The saved model is the one with the best settings: it knows new fields.
    let mut c = chance(11);
    let new: Vec<(f64, f64)> = (0..200).map(|_| (c(), c())).collect();
    put(&d, "new.csv", &format!("a,b\n{}", new.iter().map(|(a, b)| format!("{a},{b}\n")).collect::<String>()));
    let (_, told, e) = entropy(&d, &["tell", "t.model", "new.csv"]);
    let right = told.lines().skip(1).zip(&new).filter(|(t, (a, b))| t.trim_matches('"') == board(*a, *b)).count();
    assert!(right >= 180, "{right} of 200 {e}");
    // A setting that the kind does not have, and folds of rows in the order of time, are refused.
    assert_eq!(entropy(&d, &["tune", "t.csv", "--tell", "field", "--kind", "line", "deep=1,2"]).0, 2);
    assert_eq!(entropy(&d, &["tune", "t.csv", "--tell", "field", "--kind", "tree", "deep=1,2", "--test", "later"]).0, 2);
}

/// The number of an attribute of an SVG element.
fn attr(e: &str, name: &str) -> f64 {
    let from = e.find(&format!(" {name}=\"")).unwrap_or_else(|| panic!("no {name} in {e}")) + name.len() + 3;
    e[from..].split(['"', 'm']).next().unwrap().parse().unwrap()
}

/// The dots of a PNG that are darker than a half, and its size.
fn dark(d: &std::path::Path, name: &str) -> (u32, u32, usize) {
    let p = resvg::tiny_skia::Pixmap::decode_png(&std::fs::read(d.join(name)).unwrap()).unwrap();
    (p.width(), p.height(), p.pixels().iter().filter(|c| c.red() < 128).count())
}

/// The plot has a view of 760 by 320 units. At a width of 160 mm and 300 dots to the inch that is 160 / 25.4 * 300 = 1890 dots across.
#[test]
fn row_47_a_chart_is_saved_as_a_picture_for_a_document() {
    let d = folder("r47");
    put(&d, "t.csv", "t,v\n0,1\n1,3\n2,2\n3,5\n");
    assert_eq!(entropy(&d, &["plot", "t.csv", "t", "v", "--svg", "v.svg", "--line"]).0, 0);
    let (code, o, e) = entropy(&d, &["picture", "v.svg", "--to", "v.png", "--width", "160"]);
    assert_eq!(code, 0, "{o}{e}");
    let (w, h, ink) = dark(&d, "v.png");
    assert_eq!((w, h), (1890, 796), "{o}");
    // Letters and the line are there: the line alone is far less.
    assert!(ink > 2000 && ink < 200_000, "{ink}");
    // 300 to the inch are 11811 to the metre, so a document takes it as 160 mm wide.
    let b = std::fs::read(d.join("v.png")).unwrap();
    assert_eq!((&b[37..41], &b[41..45], b[49]), (&b"pHYs"[..], &11811u32.to_be_bytes()[..], 1));
    assert!(o.contains("1890 x 796 dots, 160.0 x 67.4 mm"), "{o}");
    // Never over a file that is there, and only out of a picture.
    assert_eq!(entropy(&d, &["picture", "v.svg", "--to", "v.png"]).0, 2);
    assert_eq!(entropy(&d, &["picture", "t.csv", "--to", "t.png"]).0, 2);
    // A drawing that names another file as its picture is refused, not drawn without it.
    put(&d, "i.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><image href=\"v.png\" width=\"10\" height=\"10\"/></svg>");
    assert_eq!(entropy(&d, &["picture", "i.svg", "--to", "i.png"]).0, 2);
}

/// Readings 9, 10, 11 at 1 have the mean 10 and the deviation 1; 18, 20, 22 at 2 have 20 and 2; one of 31 at 3 has no deviation. The places
/// in the file are turned back into numbers with the ticks of the axis and held against these.
#[test]
fn row_48_a_figure_for_a_paper_has_axes_error_bars_and_vectors() {
    let d = folder("r48");
    put(&d, "t.csv", "load (N),bend (mm)\n2,18\n1,9\n1,10\n2,20\n1,11\n2,22\n3,31\n");
    let ask = |to: &str, more: &[&str]| entropy(&d, &[&["figure", "t.csv", "load", "bend", "--mean", "sd", "--to", to][..], more].concat());
    let (code, o, e) = ask("f.svg", &["--width", "85", "--height", "60"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("one standard deviation") && o.contains("1 mean has only one reading"), "{o}");
    let svg = read(&d, "f.svg");
    let all = |tag: &str| svg.lines().filter(|l| l.starts_with(tag)).map(String::from).collect::<Vec<_>>();
    near(attr(&all("<svg")[0], "width"), 85., 0.001, "width in mm");
    near(attr(&all("<svg")[0], "height"), 60., 0.001, "height in mm");
    assert!(svg.contains(">load (N)<") && svg.contains(">bend (mm)<"), "{svg}");
    // The ticks of the y axis: the letters stand 2.4 points below their place.
    let ticks: Vec<(f64, f64)> = all("<text").iter().filter(|l| l.contains("\"end\"")).map(|l| (attr(l, "y") - 2.4, l[l.find('>').unwrap() + 1..].split('<').next().unwrap().parse().unwrap())).collect();
    assert!(ticks.len() >= 3, "{ticks:?}");
    let (a, b) = (ticks[0], ticks[ticks.len() - 1]);
    let value = |y: f64| a.1 + (y - a.0) / (b.0 - a.0) * (b.1 - a.1);
    let dots: Vec<(f64, f64)> = all("<circle").iter().map(|l| (attr(l, "cx"), value(attr(l, "cy")))).collect();
    assert_eq!(dots.len(), 3);
    for ((_, y), want) in dots.iter().zip([10., 20., 31.]) {
        near(*y, want, 0.01, "mean");
    }
    near(dots[1].0 - dots[0].0, dots[2].0 - dots[1].0, 0.01, "even steps of x");
    // The bars: lines straight up and down through a dot.
    let bars: Vec<(f64, f64, f64)> = all("<polyline").iter().filter_map(|l| {
        let p: Vec<f64> = l.split('"').nth(1).unwrap().split([' ', ',']).map(|x| x.parse().unwrap()).collect();
        (p.len() == 4 && p[0] == p[2] && dots.iter().any(|d| (d.0 - p[0]).abs() < 0.01) && (p[1] - p[3]).abs() > 4.).then(|| (p[0], value(p[1]), value(p[3])))
    }).collect();
    assert_eq!(bars.len(), 2, "{svg}");
    for ((_, low, high), (want_low, want_high)) in bars.iter().zip([(9., 11.), (18., 22.)]) {
        near(*low, want_low, 0.01, "low end");
        near(*high, want_high, 0.01, "high end");
    }
    // The same as PDF: one leaf of 85 by 60 mm with letters, and a table that points at each part.
    let (code, o, e) = ask("f.pdf", &["--ylabel", "Bend at 20 °C (mm)"]);
    assert_eq!(code, 0, "{o}{e}");
    let pdf = std::fs::read(d.join("f.pdf")).unwrap();
    let text: String = pdf.iter().map(|b| *b as char).collect();
    assert!(text.starts_with("%PDF-1.4") && text.contains("/MediaBox [0 0 240.945 170.079]") && text.contains("(load \\(N\\)) Tj") && text.contains("(Bend at 20 °C \\(mm\\)) Tj"), "{text}");
    let table = text[text.find("xref\n").unwrap()..].to_string();
    for (i, l) in table.lines().skip(3).take(5).enumerate() {
        let at: usize = l[..10].parse().unwrap();
        assert!(pdf[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "part {}: {l}", i + 1);
    }
    // Error bars out of a column, and one that is blank is said.
    put(&d, "e.csv", "x,y,u\n1,5,0.5\n2,6,\n3,8,1\n4,9,1\n");
    let (code, o, _) = entropy(&d, &["figure", "e.csv", "x", "y", "--error", "u", "--fit", "--to", "e.png", "--dpi", "600"]);
    assert!(code == 5 && o.contains("1 point has no number to draw") && o.contains("error bars from u"), "{code} {o}");
    assert_eq!((dark(&d, "e.png").0, dark(&d, "e.png").1), (2008, 1417));
}

const DASH: &str = "title = \"Line <3>\"\nrefresh = 1\nfiles = [\"runs.csv\"]\n\n[[tile]]\ntitle = \"Yield\"\nsql = \"select 100.0 * sum(ok) / count(*) from runs\"\nunit = \"%\"\nleast = 70\n\n\
    [[tile]]\ntitle = \"By station\"\nsql = \"select station, count(*) as n from runs group by station order by station\"\nshow = \"table\"\n\n\
    [[tile]]\ntitle = \"Bars\"\nsql = \"select station, sum(ok) as good from runs group by station order by station\"\nshow = \"bar\"\n";

/// Waits until `f` is true, for at most 60 seconds.
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let began = std::time::Instant::now();
    while !f() {
        assert!(began.elapsed().as_secs() < 60, "{what}: not within 60 seconds");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// A program that is ended when the test ends, also when it fails.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(d: &std::path::Path, args: &[&str]) -> Running {
    Running(std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(d).env("HOME", me()).env("XDG_CONFIG_HOME", me()).env("APPDATA", me()).stdout(std::process::Stdio::piped()).spawn().unwrap())
}

/// 3 of 4 runs are good: 75 %. With two bad ones more it is 3 of 6, 50 %, under the least of 70.
#[test]
fn row_46_a_dashboard_page_that_is_written_again_when_the_data_change() {
    let d = folder("r46");
    put(&d, "dash.toml", DASH);
    put(&d, "runs.csv", "station,ok\nA,1\nA,1\nB,1\nB,0\n");
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "page.html"]);
    assert_eq!(code, 0, "{o}{e}");
    let page = read(&d, "page.html");
    for part in ["<h1>Line &lt;3&gt;</h1>", "<p class=\"big\">75 %</p><p class=\"good\">PASS, at least 70 %</p>", "<td>A</td><td class=\"n\">2</td>", "http-equiv=\"refresh\" content=\"1\"", "<svg", "SHA-256"] {
        assert!(page.contains(part), "{part}: {page}");
    }
    // Two bars, the first twice as high as the second.
    let bars: Vec<f64> = page.lines().filter(|l| l.starts_with("<rect x=")).map(|l| attr(l, "height")).collect();
    assert_eq!(bars.len(), 2, "{page}");
    near(bars[0], 2. * bars[1], 0.01, "bars");
    // It goes on by itself while it watches.
    let _run = start(&d, &["dashboard", "dash.toml", "--to", "page.html", "--watch"]);
    put(&d, "runs.csv", "station,ok\nA,1\nA,1\nB,1\nB,0\nB,0\nC,0\n");
    until("the page has the new data", || std::fs::read_to_string(d.join("page.html")).is_ok_and(|p| p.contains("<p class=\"big\">50 %</p><p class=\"bad\">FAIL, at least 70 %</p>") && p.contains("<td>C</td>")));
    // A file that is gone is no old number.
    std::fs::remove_file(d.join("runs.csv")).unwrap();
    until("the page says that the file is gone", || std::fs::read_to_string(d.join("page.html")).is_ok_and(|p| p.contains("Not checked") && !p.contains("50 %")));
    // A page that somebody else wrote is not written over.
    put(&d, "mine.html", "<html>mine</html>\n");
    assert_eq!(entropy(&d, &["dashboard", "dash.toml", "--to", "mine.html"]).0, 2);
    assert_eq!(read(&d, "mine.html"), "<html>mine</html>\n");
}

#[test]
fn row_138_a_colleague_opens_a_live_result_in_a_browser() {
    use std::io::{BufRead, Read, Write};
    let d = folder("r138");
    put(&d, "dash.toml", DASH);
    put(&d, "runs.csv", "station,ok\nA,1\nA,1\nB,1\nB,0\n");
    let mut run = start(&d, &["serve", "dash.toml"]);
    let mut first = String::new();
    let mut said = std::io::BufReader::new(run.0.stdout.take().unwrap());
    said.read_line(&mut first).unwrap();
    let address = first.trim().strip_prefix("Open http://").unwrap_or_else(|| panic!("{first}")).to_string();
    let (host, path) = address.split_once('/').unwrap();
    assert!(host.starts_with("127.0.0.1:") && path.len() == 33, "{address}");
    let ask = |how: &str, path: &str| {
        let mut s = std::net::TcpStream::connect(host).unwrap();
        write!(s, "{how} /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut b = String::new();
        s.read_to_string(&mut b).unwrap();
        b
    };
    let page = ask("GET", path);
    assert!(page.starts_with("HTTP/1.1 200 OK") && page.contains("<p class=\"big\">75 %</p>"), "{page}");
    // The next look has the new data, with nothing done in between.
    put(&d, "runs.csv", "station,ok\nA,1\nA,0\n");
    let page = ask("GET", path);
    assert!(page.contains("<p class=\"big\">50 %</p>") && !page.contains("75 %"), "{page}");
    // Without the key there is nothing, and nobody writes.
    assert!(ask("GET", "").starts_with("HTTP/1.1 404") && ask("GET", "runs.csv").starts_with("HTTP/1.1 404"));
    assert!(ask("POST", path).starts_with("HTTP/1.1 405"));
}

/// Runs of 10, 20 and 45 A: the mean is 25 and one is over 40. Without the last one the mean is 15, and the sentence is another one.
#[test]
fn row_136_the_text_of_a_report_changes_with_the_data() {
    let d = folder("r136");
    put(&d, "report.md", "files: runs.csv\n\n# Week <51>\nWe ran {{ select count(*) from runs }} tests, on the average at {{ select avg(amps) from runs | 2 }} A.\n\n{{ if select max(amps) <= 40 from runs }}No run was over 40 A.{{ else }}**{{ select count(*) from runs where amps > 40 }} run was over 40 A: {{ select id from runs order by amps desc limit 1 }}.**{{ end }}\n\n- a list\n\n{{ table select id, amps from runs order by id }}\n{{ bar select id, amps from runs order by id }}\n");
    put(&d, "runs.csv", "id,amps\nR1,10\nR2,20\nR3,45\n");
    let go = |to: &str| entropy(&d, &["write", "report.md", "--to", to]);
    let (code, o, e) = go("report.html");
    assert_eq!(code, 0, "{o}{e}");
    let page = read(&d, "report.html");
    for part in ["<h1>Week &lt;51&gt;</h1>", "<p>We ran 3 tests, on the average at 25.00 A.</p>", "<p><b>1 run was over 40 A: R3.</b></p>", "<ul><li>a list</li></ul>", "<td>R2</td><td class=\"n\">20</td>", "<svg", "<td>select avg(amps) from runs</td><td>25.00</td>"] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert!(!page.contains("No run was over"), "{page}");
    put(&d, "runs.csv", "id,amps\nR1,10\nR2,20\n");
    let (code, o, e) = go("report.html");
    assert_eq!(code, 0, "{o}{e}");
    let page = read(&d, "report.html");
    assert!(page.contains("<p>We ran 2 tests, on the average at 15.00 A.</p>") && page.contains("<p>No run was over 40 A.</p>") && !page.contains("R3"), "{page}");
    // A sentence whose number is not there is not written, and the last report stays as it was.
    put(&d, "runs.csv", "id,volts\nR1,10\n");
    let (code, _, e) = go("report.html");
    assert!(code == 2 && e.contains("line 4") && read(&d, "report.html") == page, "{code} {e}");
    // While it watches, it writes again by itself. As Markdown there are no charts, so this one has none.
    put(&d, "short.md", "files: runs.csv\nThe mean is {{ select avg(amps) from runs | 1 }} A.\n");
    put(&d, "runs.csv", "id,amps\nR1,10\nR2,20\n");
    let _run = start(&d, &["write", "short.md", "--to", "short-made.md", "--watch"]);
    let has = |words: &str| std::fs::read_to_string(d.join("short-made.md")).is_ok_and(|p| p.contains(words));
    until("the first report", || has("The mean is 15.0 A."));
    put(&d, "runs.csv", "id,amps\nR1,10\nR2,20\nR3,60\n");
    until("the second report", || has("The mean is 30.0 A."));
    // An if without its end, and a question that is not answered with yes or no.
    for text in ["files: runs.csv\n{{ if select 1 > 0 }}x\n", "files: runs.csv\n{{ if select 1 }}x{{ end }}\n", "files: runs.csv\n{{ select id from runs }}\n", "no files\n"] {
        put(&d, "bad.md", text);
        let (code, o, e) = entropy(&d, &["write", "bad.md", "--to", "bad.html"]);
        assert!(code == 2 && !d.join("bad.html").exists(), "{text}: {code} {o}{e}");
    }
}

/// The data change while the first report is being made. Noted after the report was written, that change was never seen: the report
/// said 15.0 for as long as it watched, and the mean was 30.0. The change comes at another moment each time, from before the first
/// look to after the first report. The new table is as long as the old one and was written in the same moment, so on a clock with
/// coarse steps both also look the same from outside.
#[test]
fn row_136_a_change_while_the_report_is_made_is_never_missed() {
    let rows: String = (0..20_000).map(|i| format!("R{i},{}\n", if i % 2 == 0 { 10 } else { 20 })).collect();
    let later = format!("id,amps\n{}", rows.replace(",10\n", ",20\n").replace(",20\n", ",30\n"));
    std::thread::scope(|s| for lane in 0..8u64 {
        let (rows, later) = (&rows, &later);
        s.spawn(move || for step in 0..3 {
            let after = (step * 8 + lane) * 15;
            let d = folder(&format!("r136-during-{after}"));
            put(&d, "short.md", "files: runs.csv\nThe mean is {{ select avg(amps) from runs | 1 }} A.\n");
            put(&d, "runs.csv", &format!("id,amps\n{rows}"));
            // The new table comes whole, as a program saves it.
            put(&d, "next.csv", later);
            let _run = start(&d, &["write", "short.md", "--to", "made.md", "--watch"]);
            std::thread::sleep(std::time::Duration::from_millis(after));
            until("the new table is there", || std::fs::rename(d.join("next.csv"), d.join("runs.csv")).is_ok());
            until(&format!("the change after {after} ms is in the report"), || std::fs::read_to_string(d.join("made.md")).is_ok_and(|p| p.contains("The mean is 30.0 A.")));
        });
    });
}

/// Sixty values with the places of a normal curve, in an order that mixes them. The statistics were worked out apart in python with numpy:
/// a line with even scatter breaks nothing, one with a square in it fails RESET (F = 206.141), one whose scatter grows fails Breusch-Pagan
/// (11.1403), three groups of which one scatters six times as much fail Levene (F = 21.7776).
#[test]
fn row_67_what_a_method_takes_for_granted_is_checked() {
    let d = folder("r67");
    let q: Vec<f64> = (1..=60).map(|i| entropy::dist::norm_q((f64::from(i * 17 % 61) - 0.5) / 60.)).collect();
    let table = |name: &str, head: &str, row: &dyn Fn(usize) -> String| { let text = format!("{head}\n{}", (0..60).map(|i| row(i) + "\n").collect::<String>()); put(&d, name, &text) };
    let t = |i: usize| i as f64 / 10.;
    table("even.csv", "t,y", &|i| format!("{},{}", t(i), 2. + 3. * t(i) + 0.5 * q[i]));
    table("curve.csv", "t,y", &|i| format!("{},{}", t(i), 2. + 3. * t(i) + 0.5 * t(i) * t(i) + 0.5 * q[i]));
    table("fan.csv", "t,y", &|i| format!("{},{}", t(i), 2. + 3. * t(i) + 0.5 * q[i] * (0.1 + t(i))));
    let regression = |f: &str| entropy(&d, &["assume", f, "y", "--for", "regression", "--on", "t"]);
    let (code, o, e) = regression("even.csv");
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(o.matches("no sign against it").count(), 5, "{o}");
    near(after(&o, "RESET F = "), 0.0361251, 1e-5, "RESET");
    near(after(&o, "A2 = "), 0.0474766, 1e-5, "Anderson-Darling");
    assert!(o.contains("34 runs about the median where 31 are expected"), "{o}");
    let (code, o, _) = regression("curve.csv");
    assert!(code == 1 && o.contains("DOES NOT HOLD: the relation is a straight line"), "{code} {o}");
    near(after(&o, "RESET F = "), 206.141, 2e-3, "RESET");
    assert!(o.contains("13 runs about the median") && o.contains("DOES NOT HOLD: the rows, in the order of the file"), "{o}");
    let (code, o, _) = regression("fan.csv");
    assert!(code == 1 && o.contains("DOES NOT HOLD: the scatter is the same along the line") && o.contains("no sign against it: the relation is a straight line"), "{code} {o}");
    near(after(&o, "(Koenker) "), 11.1403, 1e-3, "Breusch-Pagan");
    // A column that is 1 in one row only: that row alone decides its coefficient. Nothing is left over there, and that is no good sign.
    table("alone.csv", "t,d,y", &|i| format!("{},{},{}", t(i), i32::from(i == 6), 2. + 3. * t(i) + 0.5 * q[i]));
    let (code, o, _) = entropy(&d, &["assume", "alone.csv", "y", "--for", "regression", "--on", "t,d"]);
    assert!(code == 1 && o.contains("DOES NOT HOLD: no single row carries the line. row 7 (it alone decides"), "{code} {o}");
    // Groups: the same spread, and one that scatters more.
    for (name, wide, want, code) in [("g1.csv", 1., 0.164381, 0), ("g6.csv", 6., 21.7776, 1)] {
        table(name, "station,y", &|i| format!("{},{}", ["A", "B", "C"][i % 3], 10. * (i % 3) as f64 + if i % 3 == 2 { wide } else { 1. } * q[i]));
        let (got, o, e) = entropy(&d, &["assume", name, "y", "--for", "groups", "--by", "station"]);
        assert_eq!(got, code, "{o}{e}");
        near(after(&o, "Levene (about the medians) F = "), want, 1e-3, "Levene");
        assert_eq!(o.contains("DOES NOT HOLD: the groups have the same spread"), code == 1, "{o}");
    }
    // One mean: normal values, then e to their power, then the same values sorted.
    table("mean.csv", "y", &|i| q[i].to_string());
    table("skew.csv", "y", &|i| q[i].exp().to_string());
    let mut up = q.clone();
    up.sort_by(f64::total_cmp);
    table("sorted.csv", "y", &|i| up[i].to_string());
    let mean = |f: &str| entropy(&d, &["assume", f, "y", "--for", "mean"]);
    assert_eq!(mean("mean.csv").0, 0);
    let (code, o, _) = mean("skew.csv");
    assert!(code == 1 && o.contains("DOES NOT HOLD: the values are normal"), "{o}");
    near(after(&o, "A2 = "), 5.15083, 1e-4, "Anderson-Darling");
    let (code, o, _) = mean("sorted.csv");
    assert!(code == 1 && o.contains("2 runs about the median") && o.contains("no sign against it: the values are normal"), "{o}");
    // Ten rows prove nothing.
    put(&d, "few.csv", &format!("y\n{}", q[..10].iter().map(|v| format!("{v}\n")).collect::<String>()));
    let (code, o, _) = mean("few.csv");
    assert!(code == 5 && o.contains("With 10 rows the test finds only gross faults"), "{code} {o}");
}

/// Shocks out of twelve even numbers each, less 6: they have the variance 1.
fn shocks(seed: u64, n: usize) -> Vec<f64> {
    let mut c = chance(seed);
    (0..n).map(|_| (0..12).map(|_| c()).sum::<f64>() - 6.).collect()
}

/// The largest likelihood, its place and the forecasts were found apart in python with numpy, in another way: from the whole matrix of
/// covariances of the series (n by n) and not through a filter.
#[test]
fn row_82_arima_models_with_their_autocorrelations_and_forecast() {
    let d = folder("r82");
    let e = shocks(5, 170);
    let mut y = vec![0., 0.];
    for t in 2..170 {
        y.push(1.1 * y[t - 1] - 0.5 * y[t - 2] + e[t]);
    }
    put(&d, "ar.csv", &format!("v\n{}", y[50..].iter().map(|v| format!("{}\n", 20. + v)).collect::<String>()));
    let (code, o, err) = entropy(&d, &["arima", "ar.csv", "v", "--order", "2,0,0", "--ahead", "4", "--svg", "f.svg"]);
    assert_eq!(code, 0, "{o}{err}");
    near(after(line(&o, "ar1"), "ar1 "), 1.151936, 2e-4, "ar1");
    near(after(line(&o, "ar2"), "ar2 "), -0.606411, 2e-4, "ar2");
    near(after(line(&o, "mean"), "mean "), 19.717878, 1e-3, "mean");
    near(after(&o, "variance of the shocks "), 1.006971, 1e-4, "variance");
    near(after(&o, "log likelihood "), -171.508875, 1e-3, "log likelihood");
    for (row, want, half) in [(121, 17.450592, 1.966784), (122, 17.714792, 3.000203), (123, 18.785360, 3.318064), (124, 19.858372, 3.328124)] {
        let l = line(&o, &format!("row {row}:"));
        near(after(l, &format!("row {row}: ")), want, 2e-3, "forecast");
        near(after(l, " to "), want + half, 3e-3, "upper end");
    }
    assert!(read(&d, "f.svg").contains("<polyline"));
    // The partial autocorrelations of a series of order 2 stop after the second.
    let part = |k: &str| line(&o[o.find("  lag ").unwrap()..], k).split_whitespace().nth(2).unwrap().parse::<f64>().unwrap();
    assert!(part("1 ") > 0.5 && part("2 ") < -0.4 && part("3 ").abs() < 0.2, "{o}");
    // A sum of shocks with a moving average: ARIMA(0,1,1).
    let e = shocks(9, 150);
    let mut z = vec![100.];
    for t in 1..150 {
        z.push(z[t - 1] + e[t] - 0.6 * e[t - 1]);
    }
    put(&d, "ima.csv", &format!("v\n{}", z.iter().map(|v| format!("{v}\n")).collect::<String>()));
    let (code, o, err) = entropy(&d, &["arima", "ima.csv", "v", "--order", "0,1,1", "--ahead", "3"]);
    assert_eq!(code, 0, "{o}{err}");
    near(after(line(&o, "ma1"), "ma1 "), -0.498809, 2e-4, "ma1");
    near(after(&o, "log likelihood "), -206.482014, 1e-3, "log likelihood");
    for (row, half) in [(151, 1.894231), (152, 2.118824), (153, 2.321793)] {
        let l = line(&o, &format!("row {row}:"));
        near(after(l, &format!("row {row}: ")), 90.749314, 1e-3, "forecast");
        near(after(l, " to "), 90.749314 + half, 2e-3, "upper end");
    }
    // Without an order the models are tried, and the one that made the series, or one as good, comes first.
    let (_, o, _) = entropy(&d, &["arima", "ar.csv", "v", "--difference", "0"]);
    assert!(o.contains("Tried, the smallest AICc first") && o.contains("ARIMA(2,0,0)  AICc") && o.contains("by exact maximum likelihood"), "{o}");
    // A model that is too small leaves something over, and gives no forecast.
    let (code, o, _) = entropy(&d, &["arima", "ar.csv", "v", "--order", "0,0,0", "--ahead", "3"]);
    assert!(code == 5 && o.contains("still follows itself") && !o.contains("Forecast"), "{code} {o}");
}

/// The same complaint on two days: with one action late, then closed with a proof in the numbers. 1 bad of 400 is 0.25 %.
#[test]
fn row_108_a_complaint_is_kept_through_its_8d_steps() {
    let d = folder("r108");
    assert_eq!(entropy(&d, &["capa", "--new", "form.toml"]).0, 0);
    // The blank form is read, and says all that is open.
    put(&d, "form.toml", &read(&d, "form.toml").replace("received = \"\"", "received = \"2026-11-02\""));
    let (code, o, e) = entropy(&d, &["capa", "form.toml", "--on", "2026-12-20"]);
    assert!(code == 5 && o.contains("0 done") && o.contains("D4 cause: not said why it came about"), "{code} {o}{e}");
    let record = |done: &str, seen: &str, end: &str| format!("number = \"C-7\"\ncustomer = \"Nord\"\npart = \"RL-2 rev B\"\nreceived = \"2026-11-02\"\nproblem = \"4 of 50 relays do not close\"\nextent = \"lot 881, 400 parts\"\nteam = [\"Ada\", \"Cy\"]\n{end}\n\
        [[containment]]\naction = \"Lot 881 is locked\"\nowner = \"Cy\"\ndue = \"2026-11-03\"\ndone = \"2026-11-03\"\n\
        [cause]\nwhy = \"Cold solder joint\"\nevidence = \"Cross sections of 4 parts\"\nescape = \"No test under load\"\nescape_evidence = \"Test plan TP-4 rev A\"\n\
        [[corrective]]\naction = \"New solder profile\"\nowner = \"Ada\"\ndue = \"2026-11-20\"\ndone = \"{done}\"\n\
        [proof]\nquestion = \"select 100.0 * sum(bad) / count(*) < 0.5 from after\"\nfiles = [\"after.csv\"]\nseen = \"{seen}\"\n\
        [[preventive]]\naction = \"Profile check at each change of paste\"\nowner = \"Ada\"\ndue = \"2026-12-01\"\ndone = \"2026-11-28\"\n");
    put(&d, "after.csv", &format!("serial,bad\n{}", (1..=400).map(|i| format!("{i},{}\n", i32::from(i == 9))).collect::<String>()));
    put(&d, "c.toml", &record("", "", ""));
    let ask = |more: &[&str]| entropy(&d, &[&["capa", "c.toml", "--on", "2026-12-20"][..], more].concat());
    let (code, o, _) = ask(&[]);
    assert!(code == 1 && o.contains("New solder profile (Ada): was due 2026-11-20 and is not done") && o.contains("D6 proof: nothing shows yet"), "{code} {o}");
    // The proof is older than the fix.
    put(&d, "c.toml", &record("2026-11-19", "2026-11-10", ""));
    let (code, o, _) = ask(&[]);
    assert!(code == 1 && o.contains("before the fix of 2026-11-19"), "{code} {o}");
    let closed = "answered = \"2026-12-10\"\nclosed = \"2026-12-12\"\nclosed_by = \"B. Lead\"";
    put(&d, "c.toml", &record("2026-11-19", "2026-12-05", closed));
    let (code, o, e) = ask(&["--to", "c.html"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("is true in after.csv (seen 2026-12-05)") && o.contains("closed 2026-12-12 by B. Lead") && o.contains("9 done, 0 open, 0 FAIL."), "{o}");
    let page = read(&d, "c.html");
    assert!(page.contains("Complaint C-7") && page.contains("Cold solder joint") && page.contains("Approved by"), "{page}");
    // The same words with other numbers: 9 bad of 400 are 2.25 %, so the fix does not work, and a closed record says so.
    put(&d, "after.csv", &format!("serial,bad\n{}", (1..=400).map(|i| format!("{i},{}\n", i32::from(i < 10))).collect::<String>()));
    let (code, o, _) = ask(&[]);
    assert!(code == 1 && o.contains("is NOT true in after.csv") && o.contains("while a step above is not done"), "{code} {o}");
}

/// The form of a plan is filled in, revised, made looser than its requirement, corrected and revised again.
#[test]
fn row_124_a_test_plan_is_written_and_revised() {
    let d = folder("r124");
    assert_eq!(entropy(&d, &["testplan", "--new", "p.toml"]).0, 0);
    let (code, o, _) = entropy(&d, &["testplan", "p.toml"]);
    assert!(code == 5 && o.contains("not said: title, purpose, scope, safety") && o.contains("R1: tested by step 1"), "{code} {o}");
    let mut plan = read(&d, "p.toml");
    for k in ["title", "purpose", "scope", "safety"] {
        plan = plan.replace(&format!("{k} = \"\""), &format!("{k} = \"the {k}\""));
    }
    put(&d, "p.toml", &plan);
    let revise = |why: &str| entropy(&d, &["testplan", "p.toml", "--revise", why, "--by", "Ada"]);
    let (code, o, e) = revise("first issue");
    assert!(code == 0 && o.contains("Revision A of plan TP-001: first issue (Ada)"), "{code} {o}{e}");
    let (code, o, _) = entropy(&d, &["testplan", "p.toml", "--to", "a.html"]);
    assert!(code == 0 && o.contains("by Ada: first issue"), "{code} {o}");
    let page = read(&d, "a.html");
    for part in ["Measure the rail at full load", "3.2 to 3.4 V", "Result and initials", "Approved by"] {
        assert!(page.contains(part), "{part}: {page}");
    }
    // Nothing changed, so there is no new revision.
    assert_eq!(revise("again").0, 2);
    // Somebody opens the limit of the step: that is no revision, and it accepts more than the requirement.
    let a = read(&d, "p.toml");
    let step = a.find("[[step]]").unwrap();
    put(&d, "p.toml", &format!("{}{}", &a[..step], a[step..].replacen("most = 3.4", "most = 3.5", 1)));
    let (code, o, _) = entropy(&d, &["testplan", "p.toml"]);
    assert!(code == 1 && o.contains("it accepts 3.2 to 3.5 V, and R1 allows 3.2 to 3.4 V") && o.contains("the text was changed after revision A"), "{code} {o}");
    let (code, o, _) = revise("wider");
    assert!(code == 1 && o.contains("Not revised"), "{code} {o}");
    // More samples is a change that goes through, and the new revision says what changed.
    put(&d, "p.toml", &a.replace("samples = 5", "samples = 8"));
    let (code, o, e) = revise("more samples after C-7");
    assert!(code == 0 && o.contains("Revision B") && o.contains("  - samples = 5") && o.contains("  + samples = 8"), "{code} {o}{e}");
    assert_eq!(o.lines().filter(|l| l.starts_with("  - ") || l.starts_with("  + ")).count(), 2, "{o}");
    // The text of both revisions is kept.
    assert!(read(&d, "p.rev-A.toml").contains("samples = 5") && read(&d, "p.rev-B.toml").contains("samples = 8"));
    // A step put behind the revisions is in no SHA-256, so the plan is not read as revision B.
    let b = read(&d, "p.toml");
    put(&d, "p.toml", &format!("{b}\n[[step]]\nid = \"2\"\ndo = \"Skip the load\"\n"));
    let (code, _, e) = entropy(&d, &["testplan", "p.toml"]);
    assert!(code == 2 && e.contains("behind its revisions"), "{code} {e}");
    // A step without limits does not test a requirement that has them.
    put(&d, "bare.toml", &a[..a.find("[[revision]]").unwrap()].replacen("covers = [\"R1\"]\nuses = [\"DMM-1\"]\nleast = 3.2\nmost = 3.4\n", "covers = [\"R1\"]\nuses = [\"DMM-1\"]\nexpect = \"fine\"\n", 1));
    let (code, o, _) = entropy(&d, &["testplan", "bare.toml"]);
    assert!(code == 5 && o.contains("R1 allows 3.2 to 3.4 V, and the step has no limits"), "{code} {o}");
    // A requirement that nobody tests, and an instrument that is not in the list.
    put(&d, "p.toml", &b.replace("[[step]]", "[[requirement]]\nid = \"R2\"\ntext = \"Quiet\"\n\n[[step]]").replace("uses = [\"DMM-1\"]", "uses = [\"DMM-2\"]"));
    let (code, o, _) = entropy(&d, &["testplan", "p.toml"]);
    assert!(code == 1 && o.contains("R2: no step tests it") && o.contains("it uses DMM-2, which is not in the list"), "{code} {o}");
}

/// Twelve runs of 5 readings each. The amps of run k are 10 + 0.2 k with the same five steps about them, so they drift by 2.2 from the first
/// to the last; the volts go up and down. One run is a TDMS file, the others are CSV.
#[test]
fn row_123_a_folder_of_test_runs_on_one_page_with_its_drift() {
    let d = folder("r123");
    std::fs::create_dir(d.join("runs")).unwrap();
    let steps = [-0.02, 0.01, 0., 0.02, -0.01];
    let values = |k: usize| -> Vec<(f64, f64)> { steps.iter().map(|s| (10. + 0.2 * k as f64 + s, 5. + if k % 2 == 0 { 0.1 } else { -0.1 } + s)).collect() };
    for k in (1..=12).filter(|k| *k != 7) {
        put(&d.join("runs"), &format!("run{k}.csv"), &format!("time (s),amps (A),volts (V)\n{}", values(k).iter().enumerate().map(|(i, v)| format!("{i},{:.3},{:.3}\n", v.0, v.1)).collect::<String>()));
    }
    let channel = |name: &str, unit: &str| [long(&format!("/'g'/'{name}'")), 20u32.to_le_bytes().to_vec(), 10u32.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), 5u64.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), long("unit_string"), 0x20u32.to_le_bytes().to_vec(), long(unit)].concat();
    let raw: Vec<u8> = values(7).iter().map(|v| v.0).chain(values(7).iter().map(|v| v.1)).flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(d.join("runs/run7.tdms"), segment(0x0e, &[2u32.to_le_bytes().to_vec(), channel("amps", "A"), channel("volts", "V")].concat(), &raw)).unwrap();
    put(&d.join("runs"), "notes.pdf", "not a run");
    let (code, o, e) = entropy(&d, &["testruns", "runs", "--to", "runs.html"]);
    assert_eq!(code, 1, "{o}{e}");
    let amps = line(&o, "amps (A):");
    assert!(o.contains("12 runs in runs") && amps.contains("means from 10.2 to 12.4") && amps.contains("DRIFT"), "{o}");
    near(after(amps, "moves by "), 2.2, 1e-6, "drift");
    near(after(amps, "last ("), 0.2, 1e-6, "slope");
    assert!(line(&o, "volts (V):").contains("no drift seen"), "{o}");
    let page = read(&d, "runs.html");
    // Ten comes after nine, and the run of the other format stands at its place.
    let at = |n: &str| page.find(&format!("<td>{n}</td>")).unwrap_or_else(|| panic!("{n}: {page}"));
    assert!(at("run1.csv") < at("run2.csv") && at("run6.csv") < at("run7.tdms") && at("run7.tdms") < at("run8.csv") && at("run9.csv") < at("run10.csv"), "{page}");
    assert!(page.contains("Nothing was left unchecked") && page.matches("<svg").count() == 2, "{page}");
    // Against a limit: runs 10, 11 and 12 reach 12.02, 12.22 and 12.42.
    let (code, o, _) = entropy(&d, &["testruns", "runs", "--columns", "amps", "--most", "12", "--to", "limit.html"]);
    assert!(code == 1 && o.contains("3 runs are outside of the limits"), "{code} {o}");
    // Several columns: the message says which there are and how one is named.
    let (code, _, e) = entropy(&d, &["testruns", "runs", "--most", "12", "--to", "which.html"]);
    assert!(code == 2 && e.contains("--columns \"amps\"") && e.contains("volts"), "{code} {e}");
    // One column needs no name. Its second run has no samples from 1.9 to 5 s: its most is not known.
    std::fs::create_dir_all(d.join("one")).unwrap();
    let one = |more: f64, lost: std::ops::Range<i32>| (0..100).filter(|i| !lost.contains(i)).fold("time (s),amps (A)\n".to_string(), |s, i| s + &format!("{:.1},{:.2}\n", f64::from(i) / 10., f64::from(10 + i % 3) + more));
    for (k, more) in [0., 0.1, 0.05, 0.12, 0.02].into_iter().enumerate() {
        put(&d.join("one"), &format!("run{}.csv", k + 1), &one(more, 0..0));
    }
    let (code, o, e) = entropy(&d, &["testruns", "one", "--least", "0", "--most", "13", "--to", "one.html"]);
    assert_eq!(code, 0, "{o}{e}");
    put(&d.join("one"), "run2.csv", &one(0.1, 20..50));
    let (code, o, e) = entropy(&d, &["testruns", "one", "--least", "0", "--most", "13", "--to", "hole.html"]);
    assert!(code == 5 && o.contains("Not checked: run2.csv: There is no sample from"), "{o}{e}");
    // The same by times of the day, and a time that is blank or goes back cannot show a hole.
    let whole = one(0.1, 0..0);
    let day = |lost: std::ops::Range<i32>| (0..100).filter(|i| !lost.contains(i)).fold("time,amps (A)\n".to_string(), |s, i| s + &format!("14:{:02}:{:02},{:.2}\n", i / 60, i % 60, f64::from(10 + i % 3) + 0.1));
    for (file, code, says) in [(day(0..0), 0, "Test"), (day(20..50), 5, "There is no sample from"), (whole.replacen("\n4.0,", "\n,", 1), 5, "is blank, goes back"), (whole.replacen("\n4.0,", "\n3.0,", 1), 5, "goes back")] {
        put(&d.join("one"), "run2.csv", &file);
        std::fs::remove_file(d.join("day.html")).ok();
        let (got, o, e) = entropy(&d, &["testruns", "one", "--least", "0", "--most", "13", "--to", "day.html"]);
        assert!(got == code && (code == 0 || o.contains(says)), "{says}: {got} {o}{e}");
    }
    // A run that was cut is not left out in silence.
    put(&d.join("runs"), "run3.csv", "time (s),amps (A),volts (V)\n0,10.6,4.9\n1,10");
    let (_, o, _) = entropy(&d, &["testruns", "runs", "--columns", "volts", "--to", "cut.html"]);
    assert!(o.contains("Not checked: run3.csv"), "{o}");
}

fn cell(code: &str, shown: &str) -> serde_json::Value {
    let outs = if shown.is_empty() { serde_json::json!([]) } else { serde_json::json!([{"output_type": "stream", "name": "stdout", "text": [shown]}]) };
    serde_json::json!({"cell_type": "code", "execution_count": 1, "metadata": {}, "source": code, "outputs": outs})
}

fn book(cells: &[serde_json::Value]) -> String {
    serde_json::json!({"nbformat": 4, "nbformat_minor": 5, "metadata": {}, "cells": cells}).to_string()
}

/// Needs a python3, as the job does. 1 + 2 + 3 are 6, and with 4 in the file they are 10.
#[test]
fn row_127_a_notebook_runs_again_from_top_to_bottom() {
    let d = folder("r127");
    put(&d, "n.txt", "1 2 3");
    let read_it = "v = [int(x) for x in open('n.txt').read().split()]";
    let text = serde_json::json!({"cell_type": "markdown", "metadata": {}, "source": "# Sum"});
    put(&d, "a.ipynb", &book(&[text, cell(read_it, ""), cell("print(sum(v))", "6\n")]));
    let (code, o, e) = entropy(&d, &["notebook", "a.ipynb", "--check"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("2 cells of code ran from top to bottom in a new Python 3") && o.contains("PASS"), "{o}");
    // Other data: the kept output is not true any more, and the new notebook has the new one.
    put(&d, "n.txt", "1 2 3 4");
    let (code, o, _) = entropy(&d, &["notebook", "a.ipynb", "--check"]);
    assert!(code == 1 && o.contains("FAIL: cell 3 showed something else"), "{code} {o}");
    let before = read(&d, "a.ipynb");
    let (code, o, e) = entropy(&d, &["notebook", "a.ipynb", "--to", "b.ipynb"]);
    assert_eq!(code, 0, "{o}{e}");
    let new: serde_json::Value = serde_json::from_str(&read(&d, "b.ipynb")).unwrap();
    assert_eq!((new["cells"][2]["outputs"][0]["text"][0].as_str(), new["cells"][0]["source"][0].as_str()), (Some("10\n"), Some("# Sum")));
    assert_eq!(read(&d, "a.ipynb"), before);
    // Cells that only ran because they were started in another order fail from the top, and those behind are not run.
    put(&d, "order.ipynb", &book(&[cell("print(total)", "6\n"), cell("total = 6; open('ran', 'w')", "")]));
    let (code, o, _) = entropy(&d, &["notebook", "order.ipynb", "--check"]);
    assert!(code == 1 && o.contains("FAIL: cell 1") && o.contains("NameError") && !d.join("ran").exists(), "{code} {o}");
    // One that never ends is ended.
    put(&d, "long.ipynb", &book(&[cell("while True: pass", "")]));
    let (code, o, _) = entropy(&d, &["notebook", "long.ipynb", "--to", "l.ipynb", "--limit", "3"]);
    assert!(code == 1 && o.contains("did not end within 3 seconds"), "{code} {o}");
    // Nothing to hold it against is no PASS.
    put(&d, "bare.ipynb", &book(&[cell("print(1)", "")]));
    assert_eq!(entropy(&d, &["notebook", "bare.ipynb", "--check"]).0, 5);
    // A page of HTML without a text cannot be held against what is shown now: neither PASS nor FAIL.
    let html = serde_json::json!({"cell_type": "code", "execution_count": 1, "metadata": {}, "source": "1 + 1", "outputs": [{"output_type": "execute_result", "execution_count": 1, "metadata": {}, "data": {"text/html": "<b>2</b>"}}]});
    put(&d, "html.ipynb", &book(&[html]));
    let (code, o, _) = entropy(&d, &["notebook", "html.ipynb", "--check"]);
    assert!(code == 5 && o.contains("cannot be held against"), "{code} {o}");
}

/// Needs a python3. The packages are two folders that say their name and version, as pip leaves them.
#[test]
fn row_129_package_versions_are_kept_and_held_against_what_is_here() {
    let d = folder("r129");
    let package = |name: &str, version: &str| {
        let at = d.join("site").join(format!("{name}.dist-info"));
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join("METADATA"), format!("Metadata-Version: 2.1\nName: {name}\nVersion: {version}\n")).unwrap();
    };
    package("quarter_alpha", "1.2.3");
    package("quarter.beta", "0.9");
    let pins = |args: &[&str]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).arg("pins").args(args).current_dir(&d).env("HOME", me()).env("PYTHONPATH", d.join("site")).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    };
    let (code, o) = pins(&["--write", "pins.txt"]);
    assert_eq!(code, 0, "{o}");
    let kept = read(&d, "pins.txt");
    assert!(kept.contains("\nquarter-alpha==1.2.3\n") && kept.contains("\nquarter-beta==0.9\n") && kept.contains("\n# python 3."), "{kept}");
    let (code, o) = pins(&["--check", "pins.txt"]);
    assert!(code == 0 && o.contains("PASS"), "{code} {o}");
    // Another version, and one that is gone.
    package("quarter_alpha", "1.3.0");
    std::fs::remove_dir_all(d.join("site/quarter.beta.dist-info")).unwrap();
    let (code, o) = pins(&["--check", "pins.txt"]);
    assert!(code == 1 && o.contains("quarter-alpha: 1.2.3 is kept, and 1.3.0 is here") && o.contains("quarter-beta: 0.9 is kept, and it is not here") && o.contains("FAIL: 2 of"), "{code} {o}");
    // Another Python is said, and a list that pins nothing is refused.
    package("quarter_alpha", "1.2.3");
    package("quarter.beta", "0.9");
    let line = kept.lines().find(|l| l.starts_with("# python ")).unwrap();
    put(&d, "old.txt", &kept.replace(line, "# python 3.1.0"));
    let (code, o) = pins(&["--check", "old.txt"]);
    assert!(code == 1 && o.contains("python: 3.1.0 is kept"), "{code} {o}");
    put(&d, "loose.txt", "# python 3.1.0\nnumpy>=1\n");
    assert_eq!(pins(&["--check", "loose.txt"]).0, 2);
    put(&d, "none.txt", "numpy==1.0\n");
    assert_eq!(pins(&["--check", "none.txt"]).0, 5);
}

#[test]
fn row_130_versions_of_an_analysis_are_kept_and_one_is_put_back() {
    let d = folder("r130");
    let (one, two, three) = ("select avg(a) from t\n", "select median(a) from t\n", "select max(a) from t\n");
    put(&d, "fit.sql", one);
    put(&d, "other.txt", "first\n");
    let go = |more: &[&str]| entropy(&d, &[&["versions", "fit.sql"][..], more].concat());
    assert_eq!(go(&[]).0, 2, "no version yet");
    assert_eq!(go(&["--save", "mean"]).0, 0);
    let (code, o, _) = go(&["--save", "again"]);
    assert!(code == 0 && o.contains("Nothing changed"), "{code} {o}");
    put(&d, "fit.sql", two);
    put(&d, "other.txt", "second\n");
    assert_eq!(go(&["--save", "median"]).0, 0);
    // Not saved by hand, and still not lost below.
    put(&d, "fit.sql", three);
    let (code, o, _) = go(&[]);
    assert!(code == 0 && o.contains("2 versions") && line(&o, "1  ").contains("mean") && line(&o, "2  ").contains("median") && o.contains("is in no version"), "{code} {o}");
    let (code, o, e) = go(&["--copy", "1", "--to", "old.sql"]);
    assert!(code == 0 && read(&d, "old.sql") == one && read(&d, "fit.sql") == three, "{code} {o}{e}");
    let (code, o, e) = go(&["--back", "1"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!((read(&d, "fit.sql").as_str(), read(&d, "other.txt").as_str()), (one, "second\n"));
    // What stood there is a version now, and comes back too.
    let (_, o, _) = go(&[]);
    assert!(o.contains("3 versions") && line(&o, "3  ").contains("Before going back"), "{o}");
    assert!(line(&o, "1  ").contains("as the file is now"), "{o}");
    assert_eq!(go(&["--back", "3"]).0, 0);
    assert_eq!(read(&d, "fit.sql"), three);
    assert_eq!(go(&["--back", "9"]).0, 2);
}

/// `entropy` with settings of its own, so that what one test notes about its pipeline is not written over by another.
fn alone(d: &std::path::Path, args: &[&str]) -> std::process::Command {
    let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_entropy"));
    c.args(args).current_dir(d).env("HOME", d.join("home")).env("XDG_CONFIG_HOME", d.join("home")).env("APPDATA", d.join("home"));
    c
}

fn run_alone(d: &std::path::Path, args: &[&str]) -> (i32, String) {
    let o = alone(d, args).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

const DAY: &str = "name = \"Runs of the day\"\n\n[[step]]\nname = \"clean\"\nsql = \"select id, amps from raw where amps > 0\"\nfrom = [\"raw.csv\"]\nto = \"clean.csv\"\n\n[[step]]\nname = \"enough\"\nneeds = [\"clean\"]\ncheck = \"select count(*) >= 2 from clean\"\nfrom = [\"clean.csv\"]\n\n[[step]]\nname = \"sum\"\nneeds = [\"enough\"]\nsql = \"select sum(id) as ids, count(*) as n from clean\"\nfrom = [\"clean.csv\"]\nto = \"sum.csv\"\n";

/// Of the ids 1, 2, 3 the second has no current: 1 + 3 = 4. With a fourth it is 8. A bad day stops at the check, and the last good sum stays.
#[test]
fn row_131_a_pipeline_refreshes_its_outputs_and_keeps_its_history() {
    let d = folder("r131");
    put(&d, "day.flow", DAY);
    put(&d, "raw.csv", "id,amps\n1,1.5\n2,0\n3,2.5\n");
    let (code, o) = run_alone(&d, &["flow", "day.flow"]);
    assert_eq!(code, 0, "{o}");
    assert_eq!((read(&d, "clean.csv").as_str(), read(&d, "sum.csv").as_str()), ("id,amps\n1,1.5\n3,2.5\n", "ids,n\n4,2\n"));
    put(&d, "raw.csv", "id,amps\n1,1.5\n2,0\n3,2.5\n4,3.5\n");
    let (code, o) = run_alone(&d, &["flow", "day.flow"]);
    assert_eq!(code, 0, "{o}");
    assert_eq!(read(&d, "sum.csv"), "ids,n\n8,3\n");
    put(&d, "raw.csv", "id,amps\n1,0\n2,0\n3,2.5\n");
    let (code, o) = run_alone(&d, &["flow", "day.flow"]);
    assert!(code == 1 && o.contains("failed   enough") && o.contains("skipped  sum"), "{code} {o}");
    assert_eq!(read(&d, "sum.csv"), "ids,n\n8,3\n");
    // Three runs, the newest first, with the step that did not hold.
    let (code, o) = run_alone(&d, &["flow", "day.flow", "--history", "--json"]);
    assert_eq!(code, 0, "{o}");
    let all: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(all.as_array().map(Vec::len), Some(3), "{o}");
    assert_eq!((all[0]["ok"].as_bool(), all[1]["ok"].as_bool(), all[2]["ok"].as_bool()), (Some(false), Some(true), Some(true)));
    assert_eq!((all[0]["steps"][1]["state"].as_str(), all[0]["steps"][2]["state"].as_str()), (Some("failed"), Some("skipped")), "{o}");
    let (_, o) = run_alone(&d, &["flow", "day.flow", "--history"]);
    assert!(o.lines().count() == 3 && o.lines().next().unwrap().contains("not done: enough"), "{o}");
}

/// The clock of a schedule is held against times worked out by hand: 1 January 2026 is second 1767225600. Then a pipeline that runs every
/// two seconds goes on by itself, takes new data, and none of its runs begins before its time.
#[test]
fn row_132_a_pipeline_runs_at_its_times() {
    use entropy::flow::next;
    const DAY0: u64 = 1_767_225_600;
    // At 06:00 the run of 06:30 is today, at 06:30 and later it is tomorrow. An hour ahead of UTC, 06:30 is 05:30 UTC.
    assert_eq!(next("day 06:30", None, DAY0 + 6 * 3600, 0), Some(DAY0 + 6 * 3600 + 1800));
    assert_eq!(next("day 06:30", None, DAY0 + 6 * 3600 + 1800, 0), Some(DAY0 + 86_400 + 6 * 3600 + 1800));
    assert_eq!(next("day 06:30", None, DAY0, 60), Some(DAY0 + 5 * 3600 + 1800));
    assert_eq!(next("15 min", Some(DAY0), DAY0 + 60, 0), Some(DAY0 + 900));
    // One that was missed, because nothing ran then, is due now.
    assert_eq!(next("15 min", Some(DAY0), DAY0 + 5000, 0), Some(DAY0 + 5000));
    let d = folder("r132");
    put(&d, "day.flow", &format!("every = \"2 s\"\n{DAY}"));
    put(&d, "raw.csv", "id,amps\n1,1.5\n3,2.5\n");
    let mut c = alone(&d, &["flow", "day.flow", "--watch"]);
    let _run = Running(c.stdout(std::fs::File::create(d.join("said.txt")).unwrap()).spawn().unwrap());
    let sum = |want: &str| std::fs::read_to_string(d.join("sum.csv")).is_ok_and(|s| s == want);
    until("the first run", || sum("ids,n\n4,2\n"));
    put(&d, "raw.csv", "id,amps\n1,1.5\n3,2.5\n4,3.5\n");
    until("a later run with the new data", || sum("ids,n\n8,3\n"));
    until("three runs", || entropy::flow::history(&d.join("day.flow"), 10).len() >= 3);
    let mut began: Vec<u64> = entropy::flow::history(&d.join("day.flow"), 10).iter().map(|r| r.began).collect();
    began.reverse();
    assert!(began.windows(2).all(|w| w[1] >= w[0] + 2), "{began:?}");
    assert!(read(&d, "said.txt").contains("next at "), "{}", read(&d, "said.txt"));
}

/// volts 1, 2, 3, 4 give amps 3, 5, 7, 9.4: the mean is 6.1, the squares of the distances add up to 22.52, so s = sqrt(22.52 / 3) = 2.73983,
/// the median is 6. The line: slope = 10.6 / 5 = 2.12 and intercept = 6.1 - 2.12 * 2.5 = 0.8.
#[test]
fn row_135_a_report_with_the_numbers_and_how_they_were_made() {
    let d = folder("r135");
    let text = "volts (V),amps (A),unit\n1,3,A\n2,5,B\n3,7,A\n4,9.4,\n";
    put(&d, "t.csv", text);
    let (code, o, e) = entropy(&d, &["report", "t.csv", "--fit", "volts,amps", "--to", "r.html"]);
    assert_eq!(code, 0, "{o}{e}");
    let sum = quarter_report::sha256(text.as_bytes());
    let page = read(&d, "r.html");
    for part in ["6.1", "2.73983", "2.12 ±", "0.8 ±", sum.as_str(), "divided by n - 1", "fitted by least squares", "entropy report t.csv --fit volts,amps --to r.html", "Different words", "4 rows and 3 columns of t.csv", "<svg"] {
        assert!(page.contains(part), "{part}: {page}");
    }
    // The workbook has the numbers as numbers.
    let (code, o, e) = entropy(&d, &["report", "t.csv", "--fit", "volts,amps", "--to", "r.xlsx"]);
    assert_eq!(code, 0, "{o}{e}");
    let book = entropy::workbook::Book::open(&d.join("r.xlsx")).unwrap();
    let cells = format!("{:?}", book.pages.iter().map(|p| &p.rows).collect::<Vec<_>>());
    assert!(cells.contains("Number(6.1") && cells.contains(&sum), "{cells}");
    // With checks of the file the report says what holds, and it is not green when one does not.
    put(&d, "checks.toml", "[[table]]\nfiles = \"t.csv\"\n[table.column.amps]\nmost = 9\n");
    let (code, o, _) = entropy(&d, &["report", "t.csv", "--to", "c.html"]);
    assert!(code == 1 && o.contains("A check does not hold") && read(&d, "c.html").contains("FAIL"), "{code} {o}");
    // A file that was cut is said on the page.
    put(&d, "cut.csv", "volts,amps\n1,3\n2,5\n3");
    let (code, o, _) = entropy(&d, &["report", "cut.csv", "--to", "cut.html"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
}

const BIB: &str = r#"A remark by me@lab.example.
@article{box64, author = {Box, George E. P. and Cox, David R.}, title = "An {Analysis} of Transformations", journal = {J. R. Stat. Soc. B}, year = 1964, volume = 26, number = {2}, pages = {211--252}}
@book{mon,
  author = {Douglas C. Montgomery}, title = {Statistical Quality Control}, publisher = {Wiley}, year = {2012},
}
"#;

#[test]
fn row_139_a_library_of_papers_is_kept_and_cited() {
    let d = folder("r139");
    put(&d, "lib.bib", BIB);
    let go = |more: &[&str]| entropy(&d, &[&["papers", "lib.bib"][..], more].concat());
    let (code, o, e) = go(&[]);
    assert_eq!(code, 0, "{o}{e}");
    let box_cox = "Box, G. E. P. and Cox, D. R. (1964). An Analysis of Transformations. J. R. Stat. Soc. B 26(2), 211\u{2013}252.";
    assert!(o.contains("2 of 2 papers.") && o.contains(&format!("[@box64] {box_cox}")) && o.contains("Montgomery, D. C. (2012). Statistical Quality Control. Wiley."), "{o}");
    let (_, o, _) = go(&["--find", "quality wiley"]);
    assert!(o.contains("1 of 2 papers fit") && o.contains("[@mon]"), "{o}");
    // Two more papers by the same people in one year, with letters of TeX in a name.
    put(&d, "new.bib", "@article{g1, author={Kurt G{\\\"o}del and Ada van Dyke}, title={First}, journal={M}, year={1931}}\n@article{g2, author={Kurt G{\\\"o}del and Ada van Dyke}, title={Second}, journal={M}, year={1931}}\n");
    assert_eq!(go(&["--add", "new.bib"]).0, 0);
    let kept = read(&d, "lib.bib");
    // The same again, and the same paper under another key, are not added.
    assert_eq!(go(&["--add", "new.bib"]).0, 2);
    put(&d, "twin.bib", "@book{other, author={X}, title={statistical quality control}, publisher={W}, year={2012}}\n");
    let (code, _, e) = go(&["--add", "twin.bib"]);
    assert!(code == 2 && e.contains("already, as mon") && read(&d, "lib.bib") == kept, "{code} {e}");
    // Cited by number in the order of the text, and by name with a letter for each of the two.
    put(&d, "text.md", "Charts are old [@mon]. We took logs [@box64; @mon], as before [@g2; @g1]. An array[0] stays.\n");
    let (code, o, e) = go(&["--cite", "text.md", "--to", "n.md"]);
    assert_eq!(code, 0, "{o}{e}");
    let n = read(&d, "n.md");
    assert!(n.starts_with("Charts are old [1]. We took logs [2, 1], as before [3, 4]. An array[0] stays.\n\n## References\n\n1. Montgomery") && n.contains(&format!("\n2. {box_cox}\n")), "{n}");
    assert_eq!(go(&["--cite", "text.md", "--to", "a.md", "--style", "name"]).0, 0);
    let a = read(&d, "a.md");
    assert!(a.contains("(Montgomery 2012)") && a.contains("(Box and Cox 1964; Montgomery 2012)") && a.contains("(Gödel and van Dyke 1931b; Gödel and van Dyke 1931a)"), "{a}");
    assert!(a.contains("- Gödel, K. and van Dyke, A. (1931a). First. M.\n- Gödel, K. and van Dyke, A. (1931b). Second. M.\n"), "{a}");
    // The letters of TeX, and a command that only begins like one.
    put(&d, "tex.bib", "@misc{t, author={S{\\o}ren Str\\o m}, title={The $\\omega$ of Gau{\\ss}}, year={1950}}\n");
    let (_, o, _) = entropy(&d, &["papers", "tex.bib"]);
    assert!(o.contains("Strøm, S. (1950). The $\\omega$ of Gauß."), "{o}");
    // A key that the library lacks stops the text, and so does a file that was cut.
    put(&d, "wrong.md", "As in [@nobody].\n");
    let (code, _, e) = go(&["--cite", "wrong.md", "--to", "w.md"]);
    assert!(code == 2 && e.contains("no nobody") && !d.join("w.md").exists(), "{code} {e}");
    put(&d, "cut.bib", &BIB[..BIB.len() - 30]);
    assert_eq!(entropy(&d, &["papers", "cut.bib"]).0, 2);
}

/// Amps of 1, 3 and 5 for M1 and M2: the means 2 and 5, and their largest is 5. The chain goes from it over the means down to the raw file.
#[test]
fn row_140_a_number_is_traced_down_to_its_raw_file() {
    let d = folder("r140");
    std::fs::create_dir_all(d.join("raw")).unwrap();
    std::fs::create_dir_all(d.join("out")).unwrap();
    let raw = "motor,amps\nM1,1\nM1,3\nM2,5\n";
    put(&d.join("raw"), "runs.csv", raw);
    let (code, o, e) = entropy(&d, &["derive", "select motor, avg(amps) as mean from runs group by motor order by motor", "raw/runs.csv", "--to", "out/means.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = entropy(&d, &["derive", "select max(mean) as top from means", "out/means.csv", "--to", "out/top.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = entropy(&d, &["origin", "out/top.csv", "--row", "1", "--column", "top"]);
    assert_eq!(code, 0, "{o}{e}");
    let sum = quarter_report::sha256(raw.as_bytes());
    for part in ["top = 5", "select max(mean) as top from means", "from means.csv (SHA-256", "select motor, avg(amps) as mean", "from ../raw/runs.csv", sum.as_str(), "The chain ends here", "PASS: every step comes out again, down to 1 file"] {
        assert!(o.contains(part), "{part}: {o}");
    }
    assert_eq!(o.matches("asked again, the same").count(), 2, "{o}");
    // One raw number is another now. The chain says at which file, although the last table did not change.
    put(&d.join("raw"), "runs.csv", "motor,amps\nM1,1\nM1,3\nM2,4\n");
    let (code, o, _) = entropy(&d, &["origin", "out/top.csv"]);
    assert!(code == 1 && o.contains("from ../raw/runs.csv CHANGED") && o.contains("FAIL: 1 thing in this chain does not hold"), "{code} {o}");
    // A number that somebody typed into the table.
    put(&d.join("raw"), "runs.csv", raw);
    let top = read(&d, "out/top.csv");
    put(&d.join("out"), "top.csv", &top.replace('5', "6"));
    let (code, o, _) = entropy(&d, &["origin", "out/top.csv"]);
    assert!(code == 1 && o.contains("the table is not the one that was made then") && o.contains("something else comes out"), "{code} {o}");
    // A table without a word beside it is Not checked.
    assert_eq!(entropy(&d, &["origin", "raw/runs.csv"]).0, 5);
    assert_eq!(read(&d.join("raw"), "runs.csv"), raw);
}

#[test]
fn row_142_a_catalogue_of_data_sets_for_a_team() {
    let d = folder("r142");
    std::fs::create_dir(d.join("motors")).unwrap();
    put(&d.join("motors"), "bench.csv", "run,amps (A),motor\n1,1.5,M1\n2,2.5,M2\n");
    put(&d, "yield.csv", "week,good\n1,98\n2,97\n3,99\n");
    let go = |more: &[&str]| entropy(&d, &[&["catalog", "data.toml"][..], more].concat());
    let (code, o, e) = go(&["--add", "motors/bench.csv", "--name", "Motor bench", "--about", "Current of each motor at full load", "--owner", "Ada", "--tags", "motor,bench"]);
    assert!(code == 0 && o.contains("which has 1 data sets now") && o.contains("amps (number, A), motor (text), run (number)"), "{code} {o}{e}");
    assert_eq!(go(&["--add", "yield.csv", "--name", "Yield", "--about", "Good boards of each week", "--owner", "Cy"]).0, 0);
    // Found by a column, a tag or an owner.
    for (words, name) in [("amps", "Motor bench"), ("BENCH ada", "Motor bench"), ("week", "Yield"), ("cy", "Yield")] {
        let (code, o, _) = go(&["--find", words]);
        assert!(code == 0 && o.contains("1 of 2 data sets fit") && o.contains(&format!("  {name}: ")), "{words}: {code} {o}");
    }
    let (code, o, _) = go(&["--check"]);
    assert!(code == 0 && o.contains("2 of 2 data sets are as they were entered"), "{code} {o}");
    // The same content under another name, the same name, a file from elsewhere, and one that was cut, are not entered.
    let kept = read(&d, "data.toml");
    std::fs::copy(d.join("yield.csv"), d.join("copy.csv")).unwrap();
    put(&d, "cut.csv", "a,b\n1,2\n3");
    let away = put(&folder("r142-away"), "x.csv", "a,b\n1,2\n");
    for (f, name) in [("copy.csv", "Yield 2"), ("motors/bench.csv", "yield"), (away.as_str(), "Away"), ("cut.csv", "Cut")] {
        let (code, o, e) = go(&["--add", f, "--name", name, "--about", "x", "--owner", "x"]);
        assert_eq!(code, 2, "{f}: {o}{e}");
    }
    assert_eq!(read(&d, "data.toml"), kept);
    assert!(!d.join("data.lock").exists());
    // A file that changed and one that is gone are named, with whom to ask.
    put(&d, "yield.csv", "week,good,bad\n1,98,2\n");
    std::fs::rename(d.join("motors/bench.csv"), d.join("motors/old.csv")).unwrap();
    let (code, o, _) = go(&["--check"]);
    assert!(code == 1 && o.contains("Yield: CHANGED") && o.contains("3 rows then and 1 now (ask Cy)") && o.contains("the column bad (number) is new") && o.contains("Motor bench: GONE") && o.contains("0 of 2"), "{code} {o}");
    let (code, o, e) = go(&["--renew", "yield"]);
    assert!(code == 0 && o.contains("3 rows before and 1 now"), "{code} {o}{e}");
    assert_eq!(go(&["--drop", "Motor bench"]).0, 0);
    let (code, o, _) = go(&["--check"]);
    assert!(code == 0 && o.contains("1 of 1 data sets"), "{code} {o}");
    // Eight people enter something at the same moment, and nothing is lost.
    let all: Vec<_> = (0..8).map(|i| {
        put(&d, &format!("p{i}.csv"), &format!("a,b\n{i},2\n"));
        let d = d.clone();
        std::thread::spawn(move || entropy(&d, &["catalog", "data.toml", "--add", &format!("p{i}.csv"), "--name", &format!("P{i}"), "--about", "x", "--owner", "x"]).0)
    }).collect();
    assert!(all.into_iter().all(|t| t.join().unwrap() == 0));
    let (_, o, _) = go(&[]);
    assert!(o.contains("9 of 9 data sets"), "{o}");
}

/// b.csv is said to be made of a.csv, and a.csv of b.csv. Each question comes out again, so it passed "down to 0 files". So did a table
/// that names no file at all, and one that names /dev/zero was read without an end.
#[test]
fn a_chain_that_ends_at_no_file_is_no_pass() {
    let d = folder("ring");
    put(&d, "b.csv", "x\n1\n2\n");
    let (code, o, e) = entropy(&d, &["derive", "select x from b order by x", "b.csv", "--to", "a.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(read(&d, "a.csv"), read(&d, "b.csv"));
    let note = read(&d, "a.csv.origin.json");
    assert!(note.contains("from b order") && note.contains("\"b.csv\""), "{note}");
    put(&d, "b.csv.origin.json", &note.replace("from b order", "from a order").replace("\"b.csv\"", "\"a.csv\""));
    let (code, o, _) = entropy(&d, &["origin", "a.csv"]);
    assert!(code == 1 && o.contains("made of itself") && !o.contains("PASS"), "{code} {o}");
    // No file at all.
    let sum = quarter_report::sha256(b"x\n1\n");
    put(&d, "c.csv", "x\n1\n");
    let bare = |files: &str| format!("{{\"entropy\":\"1\",\"made\":\"now\",\"question\":\"select 1 as x\",\"sha256\":\"{sum}\",\"files\":[{files}]}}");
    put(&d, "c.csv.origin.json", &bare(""));
    let (code, o, _) = entropy(&d, &["origin", "c.csv"]);
    assert!(code == 5 && o.contains("names no file") && !o.contains("PASS"), "{code} {o}");
    #[cfg(unix)]
    {
        put(&d, "c.csv.origin.json", &bare(&format!("{{\"path\":\"/dev/zero\",\"sha256\":\"{sum}\"}}")));
        let (code, o, _) = entropy(&d, &["origin", "c.csv"]);
        assert!(code == 1 && o.contains("no plain file"), "{code} {o}");
    }
}

/// A catalogue from somebody else that names a file above its folder. --renew wrote the names of its columns into the shared text.
#[test]
fn a_catalogue_reads_nothing_outside_of_its_folder() {
    let d = folder("r142-out");
    std::fs::create_dir(d.join("team")).unwrap();
    put(&d, "mine.csv", "salary,name\n1,Ada\n");
    put(&d.join("team"), "x.csv", "a,b\n1,2\n");
    let go = |more: &[&str]| entropy(&d, &[&["catalog", "team/data.toml"][..], more].concat());
    let (code, o, e) = go(&["--add", "team/x.csv", "--name", "X", "--about", "x", "--owner", "x"]);
    assert_eq!(code, 0, "{o}{e}");
    let text = read(&d, "team/data.toml");
    assert!(text.contains("file = \"x.csv\""), "{text}");
    put(&d.join("team"), "data.toml", &text.replace("file = \"x.csv\"", "file = \"../mine.csv\""));
    let (code, o, e) = go(&["--renew", "X"]);
    assert!(code == 2 && e.contains("outside of the folder") && !read(&d, "team/data.toml").contains("salary"), "{code} {o}{e}");
    let (code, o, _) = go(&["--check"]);
    assert!(code == 5 && !o.contains("salary"), "{code} {o}");
}

/// A server that does not answer (port 1 of this computer). The page for the shared folder said why, with the password in the address.
#[test]
fn a_page_never_shows_the_password_of_a_server() {
    let d = folder("r46-secret");
    let at = "postgres://ada:Geheim1@127.0.0.1:1/db?sslmode=disable";
    put(&d, "dash.toml", &format!("title = \"T\"\nfiles = [\"{at}\"]\n[[tile]]\ntitle = \"N\"\nsql = \"select 1\"\n"));
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "page.html"]);
    let page = read(&d, "page.html");
    assert!(code == 5 && page.contains("Not checked") && page.contains("postgres://ada@127.0.0.1:1/db"), "{code} {o}{e}");
    assert!(![&page, &o, &e].iter().any(|t| t.contains("Geheim1")), "{o}{e}{page}");
    // Nobody said yes to this server, so it is not connected to. With --trust it is tried, and does not answer.
    assert!(page.contains("nothing was sent to 127.0.0.1:1"), "{page}");
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "page.html", "--trust"]);
    let page = read(&d, "page.html");
    assert!(code == 5 && page.contains("Not checked") && !page.contains("nothing was sent to") && !page.contains("Geheim1"), "{code} {o}{e}{page}");
    let (code, o, e) = entropy(&d, &["sql", "select 1", at]);
    assert!(code == 2 && !format!("{o}{e}").contains("Geheim1"), "{code} {o}{e}");
    // A device as the file of a dashboard: said, and not read without an end.
    #[cfg(unix)]
    {
        put(&d, "zero.toml", "title = \"T\"\nfiles = [\"/dev/zero\"]\n[[tile]]\ntitle = \"N\"\nsql = \"select 1\"\n");
        assert_eq!(entropy(&d, &["dashboard", "zero.toml", "--to", "zero.html"]).0, 5);
        assert!(read(&d, "zero.html").contains("no plain file"));
    }
}

/// The proof of a fix is a question over files. "select true" over none was a proof, and the record was closed with every step done.
#[test]
fn a_proof_that_asks_no_file_is_none() {
    let d = folder("r108-proof");
    let act = |s: &str| format!("[[{s}]]\naction = \"a\"\nowner = \"Ada\"\ndue = \"2026-11-20\"\ndone = \"2026-11-19\"\n");
    let record = |files: &str| format!("number = \"C-1\"\ncustomer = \"K\"\npart = \"P\"\nreceived = \"2026-11-01\"\nproblem = \"open joints\"\nextent = \"9 parts\"\nteam = [\"Ada\"]\nanswered = \"2026-12-01\"\nclosed = \"2026-12-02\"\nclosed_by = \"Ada\"\n{}[cause]\nwhy = \"w\"\nevidence = \"e\"\nescape = \"s\"\nescape_evidence = \"f\"\n{}[proof]\nquestion = \"select true\"\nfiles = [{files}]\nseen = \"2026-11-25\"\n{}", act("containment"), act("corrective"), act("preventive"));
    put(&d, "c.toml", &record(""));
    let (code, o, e) = entropy(&d, &["capa", "c.toml", "--on", "2026-12-20"]);
    assert!(code != 0 && o.contains("open  D6 proof: the question of the proof names no files"), "{code} {o}{e}");
}

/// The requirement allows 3.2 to 3.4 V, and the step has nan for both limits. No comparison with nan holds, so the step was not looser.
#[test]
fn a_test_plan_with_a_limit_that_is_no_number_fails() {
    let d = folder("r124-nan");
    let plan = |least: &str, most: &str| format!("number = \"TP-1\"\ntitle = \"Rail\"\nkind = \"plan\"\npurpose = \"p\"\nscope = \"s\"\nsafety = \"none\"\nequipment = [\"DMM-1\"]\n[[requirement]]\nid = \"R1\"\ntext = \"t\"\nleast = 3.2\nmost = 3.4\nunit = \"V\"\n[[step]]\nid = \"1\"\ndo = \"measure\"\ncovers = [\"R1\"]\nuses = [\"DMM-1\"]\nleast = {least}\nmost = {most}\nunit = \"V\"\nsamples = 5\nrecord = \"volts\"\n");
    put(&d, "good.toml", &plan("3.2", "3.4"));
    assert_eq!(entropy(&d, &["testplan", "good.toml", "--revise", "first", "--by", "Ada"]).0, 0);
    put(&d, "bad.toml", &plan("nan", "nan"));
    let (code, o, e) = entropy(&d, &["testplan", "bad.toml", "--revise", "first", "--by", "Ada"]);
    assert!(code == 1 && o.contains("step 1: a limit of it is no number") && !read(&d, "bad.toml").contains("[[revision]]"), "{code} {o}{e}");
}

/// A text of 1 MB beside a list of 5000 entries is a file of 1 MB, and 5 GB when the text is repeated on each row. And an object with
/// 200000 fields, each of which was held against all before it.
#[test]
fn a_small_json_does_not_become_a_table_that_fills_the_memory() {
    let d = folder("r4big");
    put(&d, "big.json", &format!("{{\"t\":\"{}\",\"l\":[{}1]}}", "x".repeat(1_000_000), "1,".repeat(4999)));
    let (code, o, e) = entropy(&d, &["flatten", "big.json", "--to", "big.csv"]);
    assert!(code == 2 && e.contains("too large") && !d.join("big.csv").exists(), "{code} {o}{e}");
    let many: Vec<String> = (0..200_000).map(|i| format!("\"f{i}\":1")).collect();
    put(&d, "many.json", &format!("{{{}}}", many.join(",")));
    let (code, o, e) = entropy(&d, &["flatten", "many.json", "--to", "many.csv"]);
    assert!(code == 2 && e.contains("columns"), "{code} {o}{e}");
    put(&d, "twice.json", "{\"a\":1,\"a\":2}");
    assert_eq!(entropy(&d, &["flatten", "twice.json", "--to", "twice.csv"]).0, 2);
}
