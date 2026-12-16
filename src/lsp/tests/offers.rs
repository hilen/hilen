//! The names the list of completions offers: the words of the language, the
//! names of the standard library, and what a function can name by itself.

use super::*;
use crate::lsp::shelf::{Part, book};

/// The names every place of a body offers first: the built in functions,
/// the words of the language and the built in types.
const BUILT_IN: [&str; 35] = [
    "print", "eprint", "expect", "refuse", "if", "else", "while", "for", "break", "continue",
    "return", "true", "false", "and", "or", "not", "xor", "shl", "shr", "spawn", "detach", "F32",
    "F64", "I8", "I16", "I32", "I64", "I128", "U8", "U16", "U32", "U64", "U128", "Bool", "Text",
];

/// The built in names, then `rest`.
fn after_built_in<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    BUILT_IN.iter().chain(rest).copied().collect()
}

#[test]
fn a_source_that_does_not_parse_still_has_its_names() {
    let source = "area(width: F64, height: F64) {\n    wid\n}\n\nmain {\n    print(ar\n";
    let index = index(source);
    let in_area = alone(&index).offers(byte(source, "wid\n", 0) + 3, source);
    assert_eq!(
        labels(&in_area),
        after_built_in(&["area", "main", "width", "height"])
    );
    let in_main = alone(&index).offers(source.len(), source);
    assert!(in_main.iter().all(|offer| offer.label != "width"));
    assert_eq!(
        in_main.iter().find(|offer| offer.label == "area"),
        Some(&offer(
            "area",
            "area(width: F64, height: F64)",
            OfferKind::Function
        ))
    );
}

#[test]
fn a_method_offers_what_it_can_name_by_itself() {
    let index = index(POINT);
    let inside = alone(&index).offers(byte(POINT, "x + y", 0), POINT);
    assert_eq!(
        labels(&inside),
        after_built_in(&[
            "Point", "Line", "corner", "main", "self", "x", "y", "sum", "grow", "with_x"
        ])
    );
    // In `main` a `let` counts only below its own line.
    let before = alone(&index).offers(byte(POINT, "p", 0), POINT);
    let before = labels(&before).join(" ");
    assert!(before.ends_with("corner main line"), "{before}");
    let after = alone(&index).offers(byte(POINT, "print(corner", 0), POINT);
    let after = labels(&after).join(" ");
    assert!(after.ends_with("corner main line p"), "{after}");
}

const COMPLEX: &str = "main {
    z = 3 + 4i
    w = z^2 / (1 - 2i) + I
    print(z.abs + 2 * PI)
    print(sin(1) + w.r)
}
";

#[test]
fn a_name_of_the_standard_library_is_known() {
    let index = full(COMPLEX);
    let known = known(&index);
    let text_of = |home: Home| match home {
        Home::Here => COMPLEX,
        Home::Library(at) => &*books()[at].text,
    };
    // Where a symbol is defined, as the text of its name there.
    let defined = |symbol: &Symbol| {
        let (home, bytes) = known.definition(symbol).unwrap();
        (home, &text_of(home)[bytes])
    };

    let pi = symbol(&index, COMPLEX, "PI", 0);
    assert_eq!(pi, Symbol::Constant("PI".to_string()));
    assert_eq!(defined(&pi), (Home::Library(0), "PI"));
    assert_eq!(
        known.describe(&pi, COMPLEX).unwrap(),
        "PI = 3.141592653589793"
    );
    let unit = symbol(&index, COMPLEX, "I", 0);
    assert_eq!(defined(&unit), (Home::Library(2), "I"));
    assert_eq!(known.describe(&unit, COMPLEX).unwrap(), "I = 1i");
    assert_eq!(marked(&index, COMPLEX, Role::Constant), ["I", "PI"]);
    assert_eq!(
        marked(&index, COMPLEX, Role::Number),
        ["3", "4i", "2", "1", "2i", "2", "1"]
    );

    // An operator of the library gives its type to the `let`.
    assert_eq!(known.describe(&local(0, "z"), COMPLEX).unwrap(), "z: C");
    assert_eq!(known.describe(&local(0, "w"), COMPLEX).unwrap(), "w: C");
    let abs = symbol(&index, COMPLEX, "abs", 0);
    assert_eq!(abs, method("C", "abs"));
    assert_eq!(defined(&abs), (Home::Library(2), "abs"));
    assert_eq!(known.describe(&abs, COMPLEX).unwrap(), "abs -> F64");
    let part = symbol(&index, COMPLEX, "r)", 0);
    assert_eq!(part, field("C", "r"));
    assert_eq!(defined(&part), (Home::Library(2), "r"));
    let sin = symbol(&index, COMPLEX, "sin", 0);
    assert_eq!(defined(&sin), (Home::Library(1), "sin"));
    assert_eq!(known.describe(&sin, COMPLEX).unwrap(), "sin F64 -> F64");

    let behind = known.offers(byte(COMPLEX, "z.", 0) + 2, COMPLEX);
    assert_eq!(
        labels(&behind),
        [
            "r", "i", "conj", "abs", "arg", "exp", "log", "whole", "formula"
        ]
    );
    let anywhere = known.offers(byte(COMPLEX, "print", 0), COMPLEX);
    assert_eq!(
        labels(&anywhere),
        after_built_in(&[
            "PI",
            "sin",
            "cos",
            "tan",
            "asin",
            "acos",
            "atan",
            "atan2",
            "sinh",
            "cosh",
            "tanh",
            "exp",
            "log",
            "log2",
            "log10",
            "sqrt",
            "floor",
            "ceil",
            "round",
            "trunc",
            "abs",
            "min",
            "max",
            "C",
            "I",
            "Option",
            "Result",
            "Heap",
            "Weak",
            "Time",
            "clock",
            "sleep",
            "now",
            "time",
            "letter",
            "Set",
            "random",
            "seed",
            "Captured",
            "env",
            "read_line",
            "read_input",
            "args",
            "exit",
            "platform",
            "hostname",
            "run",
            "capture",
            "run_with",
            "capture_with",
            "FileInfo",
            "read_file",
            "write_file",
            "append_file",
            "read_bytes",
            "write_bytes",
            "append_bytes",
            "file_exists",
            "remove_file",
            "read_folder",
            "make_folder",
            "remove_folder",
            "folder_exists",
            "rename",
            "copy_file",
            "join_path",
            "file_name",
            "parent_folder",
            "extension",
            "resolve_path",
            "home",
            "current_folder",
            "change_folder",
            "file_info",
            "is_symlink",
            "make_symlink",
            "read_symlink",
            "SQLite3",
            "SQLite3Stmt",
            "Destructor",
            "Database",
            "SQLITE_TRANSIENT",
            "sqlite3_open",
            "sqlite3_close_v2",
            "sqlite3_errmsg",
            "sqlite3_prepare_v2",
            "sqlite3_bind_parameter_count",
            "sqlite3_bind_text",
            "sqlite3_step",
            "sqlite3_column_count",
            "sqlite3_column_text",
            "sqlite3_expanded_sql",
            "sqlite3_finalize",
            "sqlite3_last_insert_rowid",
            "open_database",
            "JsonWriter",
            "JsonReader",
            "json",
            "pretty_json",
            "from_json",
            "json_blank",
            "json_plain",
            "json_escape",
            "json_real",
            "json_whole",
            "json_error",
            "json_stop",
            "json_path",
            "TomlNode",
            "TomlReader",
            "toml",
            "pretty_toml",
            "toml_key",
            "toml_pair",
            "toml_table",
            "toml_value",
            "toml_bare",
            "from_toml",
            "Thread",
            "Mutex",
            "MutexLock",
            "MutexGuard",
            "Channel",
            "Atomic",
            "Future",
            "Task",
            "DetachedTask",
            "CliField",
            "CliParser",
            "command_name",
            "cli_value",
            "cli_parse",
            "cli",
            "SocketHandle",
            "TcpListener",
            "TcpStream",
            "tcp_open",
            "tcp_take",
            "tcp_retain",
            "tcp_release",
            "tcp_fd",
            "tcp_port",
            "tcp_ready",
            "tcp_stopped",
            "tcp_stop",
            "tcp_wait_accept",
            "tcp_cancel",
            "net_wait",
            "tcp_error",
            "tcp_receive",
            "tcp_send",
            "tcp_listen",
            "tcp_connect_async",
            "tcp_connect",
            "Type",
            "NumberType",
            "FunctionType",
            "StructType",
            "EnumType",
            "Case",
            "Field",
            "Method",
            "Param",
            "Builder",
            "main",
            "z",
            "w"
        ])
    );
}

const CHILD: &str = "Box { v: F64 }

Child {
    parent: F64
    name: Text
    age: I64
}

main {
    a = Child { pa}
    b = Child { parent: 1 n
    c = Child { parent: p
    d = Child { parent: Box { v: 1 } a
";

#[test]
fn a_struct_value_offers_its_fields_with_no_value_yet() {
    let index = index(CHILD);
    let known = alone(&index);
    let at = |word: &str| byte(CHILD, word, 0) + word.len();
    assert_eq!(
        labels(&known.offers(at("{ pa"), CHILD)),
        ["parent", "name", "age"]
    );
    assert_eq!(
        known.offers(at("{ pa"), CHILD)[0],
        offer("parent", "parent: F64", OfferKind::Field)
    );
    // Right behind the `{`, with no letter typed yet.
    let empty = byte(CHILD, "{ pa", 0) + 2;
    assert_eq!(
        labels(&known.offers(empty, CHILD)),
        ["parent", "name", "age"]
    );
    // Behind the value of a field stands the name of the next one.
    assert_eq!(labels(&known.offers(at("1 n"), CHILD)), ["name", "age"]);
    // A struct value inside the value of a field is a value, and the
    // struct around it wants a name behind it.
    assert_eq!(labels(&known.offers(at("} a"), CHILD)), ["name", "age"]);
    // A name with a value is offered at its own place.
    assert_eq!(labels(&known.offers(at("{ v: 1") - 3, CHILD)), ["v"]);
    // The value of a field can name anything.
    let value = known.offers(at("parent: p"), CHILD);
    assert!(labels(&value).contains(&"main"));
}

#[test]
fn a_struct_value_of_a_library_offers_its_fields() {
    let source = "main {\n    p = geo.Point { y: 1 \n";
    let mut shelf = books().to_vec();
    shelf.push(book(
        "Point { x: F64 y: F64 }\n".to_string(),
        None,
        Part::Export("geo".to_string()),
        books(),
    ));
    let scan = scan(source, Origin::Program);
    let index = Index::new(&scan.tokens, &scan.comments, &shelf);
    let known = Known::new(&index, &shelf);
    assert_eq!(labels(&known.offers(source.len(), source)), ["x"]);
}

/// At the head of a member of a block of methods only `static` stands, on
/// the line of a word being typed and on an empty line. A body offers what
/// a body always does, `static` not.
#[test]
fn the_head_of_a_member_offers_static() {
    let source = "Point {\n    x: F64\n}\n\nPoint {\n    grow {\n        print(x)\n    }\n\n    sta\n\n    half = x / 2\n}\n\nmain {\n    \n}\n";
    let index = index(source);
    let typed = alone(&index).offers(byte(source, "sta\n", 0) + 3, source);
    assert_eq!(labels(&typed), ["static"]);
    let empty = alone(&index).offers(byte(source, "\n\n    sta", 0) + 1, source);
    assert_eq!(labels(&empty), ["static"]);
    for inside in ["print(x)", "x / 2", "    \n}\n"] {
        let body = alone(&index).offers(byte(source, inside, 0) + 4, source);
        let body = labels(&body);
        assert!(
            body.contains(&"if") && !body.contains(&"static"),
            "{inside}: {body:?}"
        );
    }
}

#[test]
fn tasks_offer_await_and_show_the_result() {
    let source = "async later I64 -> I64 = a\n\nasync main {\n    job = spawn later(1)\n    value = job.await\n    print(value)\n}\n";
    let index = full(source);
    let known = known(&index);
    let behind = known.offers(byte(source, "job.", 0) + 4, source);
    assert!(labels(&behind).contains(&"await"));
    assert_eq!(
        known.describe(&local(1, "value"), source).unwrap(),
        "value: I64"
    );
}

#[test]
fn wait_operations_offer_their_result_types() {
    let source = r"async main {
    box: Mutex<I64> = Mutex.new(0)
    held = box.lock.await
    inbox: Channel<Text> = Channel.new
    message = inbox.receive.await
    sleep(0.01).await
    print(held.load)
}
";
    let index = full(source);
    let known = known(&index);
    assert_eq!(
        known.describe(&local(0, "held"), source).unwrap(),
        "held: MutexGuard<I64>"
    );
    assert_eq!(
        known.describe(&local(0, "message"), source).unwrap(),
        "message: Text?"
    );
    let timer = known.offers(byte(source, "0.01).", 0) + 6, source);
    assert!(labels(&timer).contains(&"await"));
}
