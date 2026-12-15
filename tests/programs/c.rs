use std::{
    fs::{read, read_dir, read_to_string, write},
    process::Command,
};

use super::{build, error, folder, freed, math, run, run_in};

#[test]
fn a_c_function_takes_and_gives_numbers_texts_and_handles() {
    let source = r#"import C <ctype.h> <math.h> <stdio.h> <stdlib.h> <string.h> {
    File = FILE *
    strlen Text -> U64
    toupper I32 -> I32
    labs I64 -> I64
    sqrtf F32 -> F32
    fabs R -> R
    strdup Text -> Text
    fopen(path: Text, mode: Text) -> File?
    fputs(text: Text, file: File) -> I32
    fclose File -> I32
}

main {
    print(strlen("hello"))
    print(toupper(97))
    print(labs(-7))
    print(sqrtf(2))
    print(fabs(-1.5))
    print(strdup("a copy"))
    fopen("note.txt", "w") {
        Some(file) {
            fputs("written by C", file)
            print(fclose(file))
        }
        None print("no file")
    }
    print(read_file("note.txt"))
    print(fopen("no/such/folder/note.txt", "r"))
}
"#;
    assert_eq!(
        run(source),
        "5\n65\n7\n1.4142135\n1.5\na copy\n0\nOk(\"written by C\")\nNone\n"
    );
}

#[test]
fn a_text_of_c_is_a_copy_and_every_text_is_freed() {
    let source = r#"import C <stdlib.h> <string.h> {
    strlen Text -> U64
    getenv Text -> CText?
    strdup Text -> Text
}

main {
    print(strlen("ab" + "cd"))
    print(getenv("MATH_LISTS"))
    print(getenv("MATH_NO_SUCH_NAME"))
    copy = strdup("x" + "y")
    print(copy + "!")
}
"#;
    assert_eq!(freed(source), "4\nSome(\"1\")\nNone\nxy!\n");
}

/// A view of a part has no 0 byte behind it, so C gets a copy with one.
#[test]
fn c_reads_a_part_of_a_text_up_to_its_end() {
    let source = r#"import C <string.h> {
    strlen Text -> U64
}

size(text: Text) -> U64 = strlen(text)

main {
    line = "hello"
    line += " world"
    print(size(line.part(0, 4)))
    for word in line.words {
        print(strlen(word))
    }
}
"#;
    assert_eq!(freed(source), "5\n5\n5\n");
}

#[test]
fn a_parameter_gives_a_handle_back_into_a_new_name_or_a_variable() {
    let source = r#"import C <stdlib.h> {
    Memory = void *
    posix_memalign(memory -> Memory?, alignment: U64, size: U64) -> I32
    free Memory
}

main {
    print(posix_memalign(memory, 64, 128))
    print(memory)
    memory {
        Some(block) free(block)
        None print("no memory")
    }
    posix_memalign(memory, 64, 32)
    memory {
        Some(block) free(block)
        None print("no memory")
    }
    print("freed")
}
"#;
    assert_eq!(run(source), "0\nSome(Memory)\nfreed\n");
}

#[test]
fn a_null_where_the_head_has_no_question_mark_stops_the_program() {
    let (dir, output) = build(
        "import C <stdlib.h> {\n    getenv Text -> CText\n}\n\nmain {\n    print(getenv(\"MATH_NO_SUCH_NAME\"))\n}\n",
    );
    assert!(output.status.success());
    let program = Command::new(dir.path().join("target").join("main"))
        .output()
        .unwrap();
    assert!(!program.status.success());
    let told = String::from_utf8(program.stderr).unwrap();
    assert!(
        told.contains("the C function `getenv` gave NULL, and its head has no `?` for it"),
        "{told}"
    );
}

#[test]
fn a_head_with_a_type_c_has_no_value_for_is_refused() {
    let types = "a C function takes and gives numbers of up to 64 bits, `Bool`, `Text`, `CText` and handle types";
    assert_eq!(
        error("import C <math.h> {\n    sum [R] -> R\n}\n"),
        format!("main.math:2:9: C has no [R], {types}")
    );
    assert_eq!(
        error("import C <math.h> {\n    wide U128 -> R\n}\n"),
        format!("main.math:2:10: C has no U128, {types}")
    );
    assert_eq!(
        error("import C <stdio.h> {\n    puts CText -> I32\n}\n"),
        "main.math:2:10: a `CText` is a text that C gives, so a value `puts` takes is a `Text`"
    );
    assert_eq!(
        error("import C <math.h> {\n    frexp(value: R, exponent -> I32) -> R\n}\n"),
        "main.math:2:21: C gives only a text or a handle back through a parameter, and `frexp` gives a `I32` back here"
    );
    assert_eq!(
        error("import C <stdlib.h> {\n    abs I64 -> I64\n}\n"),
        "main.math:2:5: `abs` belongs to the standard library, a program cannot define it"
    );
    assert_eq!(
        error("import C <stdlib.h> {\n    Memory = void *\n}\n\nMemory {\n    size: R\n}\n"),
        "main.math:2:5: type `Memory` is defined twice"
    );
}

#[test]
fn a_call_that_gets_a_value_back_needs_a_name_there() {
    let head = "import C <stdlib.h> {\n    Memory = void *\n    posix_memalign(memory -> Memory?, alignment: U64, size: U64) -> I32\n}\n\n";
    assert_eq!(
        error(&format!(
            "{head}main {{\n    print(posix_memalign(1, 64, 8))\n}}\n"
        )),
        "main.math:7:26: `posix_memalign` gives a value back here, so a name stands here"
    );
    assert_eq!(
        error(&format!(
            "{head}main {{\n    memory = 1\n    print(posix_memalign(memory, 64, 8))\n}}\n"
        )),
        "main.math:8:26: `posix_memalign` gives a `Memory?` back here, but this is a `Z`"
    );
    assert_eq!(
        error(&format!(
            "{head}main {{\n    print([64].map(posix_memalign))\n}}\n"
        )),
        "main.math:7:20: C gives a value back through a parameter of `posix_memalign`, so it is no function value"
    );
}

#[test]
fn the_standard_library_runs_sql_in_sqlite() {
    let source = r#"main {
    db = open_database(":memory:")?
    db.run("create table fruit (name text not null, count integer)", [])?
    db.run("insert into fruit values (?, ?), (?, null)", ["pear" "5" "plum"])?
    print(db.last_id)
    print(db.rows("select name, count from fruit order by name", [])?)
    print(db.rows("select nope from fruit", []))
    print(db.run("insert into fruit values (?, ?)", ["fig"]))
    print(db.run("insert into fruit (count) values (?)", ["7"]))
    db.close()
}
"#;
    assert_eq!(
        freed(source),
        r#"2
[[Some("pear") Some("5")] [Some("plum") None]]
Err("no such column: nope")
Err("the SQL has more `?` than the 1 values")
Err("NOT NULL constraint failed: fruit.name, in `insert into fruit (count) values ('7')`")
"#
    );
}

/// The program names the C library of SQLite.
fn links_sqlite(source: &str) -> bool {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = read(dir.path().join("target").join("main")).unwrap();
    program.windows(10).any(|bytes| bytes == b"libsqlite3")
}

#[test]
fn only_a_program_that_calls_sqlite_links_it() {
    assert!(!links_sqlite("main {\n    print(sqrt(4))\n}\n"));
    assert!(links_sqlite(
        "main {\n    open_database(\":memory:\") {\n        Ok(db) db.close()\n        Err(why) print(why)\n    }\n}\n"
    ));
}

#[test]
fn a_library_gives_its_c_functions_and_its_c_library_to_its_users() {
    let dir = folder(&[
        ("chars/math.toml", "[package]\nname = \"chars\"\n"),
        (
            "chars/chars.math",
            "import C \"sqlite3\" <sqlite3.h> {\n    sqlite3_libversion_number -> I32\n}\n\nimport C <ctype.h> {\n    toupper I32 -> I32\n}\n\nupper I32 -> I32 = toupper(a)\n\nversion_above I32 -> Bool = sqlite3_libversion_number > a\n",
        ),
        (
            "chars/export.math",
            "upper\nversion_above\ntoupper\nsqlite3_libversion_number\n",
        ),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\nchars = { path = \"../chars\" }\n",
        ),
        (
            "app/main.math",
            "main {\n    print(chars.upper(98))\n    print(chars.toupper(99))\n    print(chars.version_above(3000000))\n}\n",
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "66\n67\ntrue\n");
    let output = math(&dir, &["export", "chars"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(
        export.contains("\nimport C <ctype.h> {\n    toupper I32 -> I32\n}\n"),
        "{export}"
    );
    assert!(
        export.contains("\nimport C \"sqlite3\" <sqlite3.h> {\n"),
        "{export}"
    );
}

/// The C of a program declares no function and no struct of the standard
/// library itself. `std.h` includes a header for each Math file of it, and
/// each of those compiles alone.
#[test]
fn a_program_takes_the_standard_library_from_its_headers() {
    let source =
        "main {\n    z = 3 + 4i\n    print(z + z)\n    word = \"a\"\n    print(word + \"b\")\n}\n";
    assert_eq!(run(source), "C { r: 6 i: 8 }\nab\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let folder = dir.path().join("target/.c/main");
    let c = read_to_string(folder.join("main.c")).unwrap();
    assert!(c.contains("math_op_C_add_C("), "{c}");
    assert!(c.contains("math_op_Text_add_Text("), "{c}");
    for line in [
        "C math_op_C_add_C(C, C);",
        "Text math_op_Text_add_Text(TextView, TextView);",
        "typedef struct C {",
    ] {
        assert!(!c.contains(line), "{line} is in:\n{c}");
    }
    let std = folder.join("std");
    let mut headers = Vec::new();
    for entry in read_dir(&std).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".math.h") {
            headers.push(name);
        }
    }
    assert!(
        headers.contains(&"complex.math.h".to_string()),
        "{headers:?}"
    );
    assert!(headers.contains(&"text.math.h".to_string()), "{headers:?}");
    let alone = std.join("alone.c");
    for name in &headers {
        write(&alone, format!("#include \"{name}\"\n")).unwrap();
        let compiled = Command::new("cc")
            .args(["-std=c23", "-fsyntax-only", "-iquote"])
            .arg(&std)
            .arg(&alone)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&compiled.stderr)
        );
    }
}

/// A number a C function gives goes into the line that reads it, with no
/// local of its own.
#[test]
fn a_number_from_c_needs_no_local() {
    let source = "Point {\n    x: R\n    y: R\n}\n\nPoint {\n    length {\n        sqrt(x^2 + y^2)\n    }\n}\n\nmain {\n    p = Point { x: 3 y: 4 }\n    print(p.length)\n}\n";
    assert_eq!(run(source), "5\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(
        c.contains("    return sqrt(pow(self.x, 2.0) + pow(self.y, 2.0));\n"),
        "{c}"
    );
    assert!(!c.contains("raw"), "{c}");
}

/// The C that uses `sqrt` and `^` includes `math.h` and declares no
/// function of it. A Math name that `math.h` takes gets a number, a field
/// keeps its name.
#[test]
fn math_h_gives_the_c_functions_of_numbers() {
    let source = "NAN = 2.5\n\nhypot R = sqrt(a) ^ 2\n\nCorner {\n    hypot: R\n}\n\nmain {\n    corner = Corner { hypot: 9 }\n    print(hypot(corner.hypot) + NAN)\n}\n";
    assert_eq!(run(source), "11.5\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in ["double pow(", "double sqrt("] {
        assert!(!c.contains(line), "{line} is in:\n{c}");
    }
    for part in [
        "#include \"std/std.h\"\n#include <math.h>\n",
        "NAN_2",
        "hypot_2(",
        ".hypot",
    ] {
        assert!(c.contains(part), "{part} is not in:\n{c}");
    }
}

/// The C includes the headers of the C functions it calls, and declares
/// none of them itself. A Math name a header has gets a number.
#[test]
fn the_c_includes_the_headers_of_its_c_functions() {
    let source = "import C <ctype.h> <string.h> {\n    strlen Text -> U64\n    toupper I32 -> I32\n}\n\nstrchr I32 -> I32 = toupper(a)\n\nmain {\n    print(strlen(\"four\"))\n    print(strchr(97))\n}\n";
    assert_eq!(run(source), "4\n65\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(
        c.starts_with("#include \"std/std.h\"\n#include <ctype.h>\n#include <string.h>\n"),
        "{c}"
    );
    for line in ["strlen(char", "toupper(int32_t", "void free("] {
        assert!(!c.contains(line), "{line} is in:\n{c}");
    }
    assert!(c.contains("strchr_2("), "{c}");
}

/// A constant of C is read with no call, and a handle has the C type its
/// line names.
#[test]
fn a_constant_of_c_is_read_by_its_name() {
    let source = "import C <stdio.h> {\n    File = FILE *\n    stdout: File\n    EOF: I32\n    fflush File -> I32\n}\n\nmain {\n    print(EOF)\n    print(fflush(stdout))\n}\n";
    assert_eq!(run(source), "-1\n0\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for part in ["#include <stdio.h>", "(EOF)", "fflush(stdout)"] {
        assert!(c.contains(part), "{part} is not in:\n{c}");
    }
    assert!(!c.contains("EOF()") && !c.contains("stdout()"), "{c}");
}

/// A Math function that changes nothing and cannot stop the program goes
/// into the line of another call. One that prints keeps its order, with a
/// local of its own.
#[test]
fn a_pure_function_goes_into_the_line_of_another_call() {
    let source = "half R = a / 2\n\nloud R -> R {\n    print(a)\n    a\n}\n\nmain {\n    x = 3.0\n    y = half(x) + half(x + 1)\n    z = loud(1) + loud(2)\n    print(y)\n    print(z)\n}\n";
    assert_eq!(run(source), "1\n2\n3.5\n3\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "    double y = half(x) + half(x + 1.0);\n",
        "    double given = loud(1.0);\n    double z = given + loud(2.0);\n",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
}
