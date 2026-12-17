use std::str::FromStr;

use lsp_types::{
    DidOpenTextDocumentParams, GotoDefinitionParams, GotoDefinitionResponse, Location, Position,
    Range, SemanticTokensParams, SemanticTokensResult, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri,
    notification::DidOpenTextDocument,
    request::{GotoDefinition, Rename, SemanticTokensFullRequest},
};

use super::{CIRCLE, Content, ContentParams, Editor, hover, projects, rename, target};

#[test]
fn a_name_of_the_standard_library_leads_to_its_text_on_the_server() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.hl").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(
            uri.clone(),
            "hilen".to_string(),
            1,
            CIRCLE.to_string(),
        ),
    });
    let problems = editor.problems();
    assert!(problems.diagnostics.is_empty(), "{problems:?}");
    let at = |line, character| {
        TextDocumentPositionParams::new(file.clone(), Position::new(line, character))
    };

    // `PI` in `area`.
    let pi = at(1, 26);
    assert_eq!(
        hover(&mut editor, &pi),
        "```hilen\nPI = 3.141592653589793\n```"
    );
    let (consts, name) = target(&mut editor, &pi);
    assert_eq!(name, "PI");
    // A file of the library is no file on the disk, the server gives its
    // text.
    assert_eq!(consts.as_str(), "hilen:std/consts.hl");
    // The method `abs` of `z`, which is a `C` by the `+` of the library.
    let (complex, name) = target(&mut editor, &at(6, 17));
    assert_eq!(name, "abs");
    assert_eq!(complex.as_str(), "hilen:std/complex.hl");
    assert_eq!(hover(&mut editor, &at(6, 15)), "```hilen\nz: C\n```");

    // A name of the library is defined in another file.
    assert_eq!(
        editor.refused::<Rename>(rename(&pi, "TAU")),
        "only a name this file or its project defines can be renamed"
    );

    // The `a` of `area F64`, in `if a < 0`. Its place is the type in the
    // head, and it has no name there to change.
    let value = at(1, 7);
    assert_eq!(hover(&mut editor, &value), "```hilen\na: F64\n```");
    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: value.clone(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let head = Range::new(Position::new(0, 5), Position::new(0, 8));
    assert_eq!(
        defined,
        Some(GotoDefinitionResponse::Scalar(Location::new(
            uri.clone(),
            head
        )))
    );
    assert_eq!(
        editor.refused::<Rename>(rename(&value, "radius")),
        "the parameter of a function that takes 1 value is always `a`"
    );
    assert_eq!(
        hover(&mut editor, &at(6, 10)),
        "```hilen\nfn area(a: F64) -> F64\n```"
    );

    let tokens = editor
        .ask::<SemanticTokensFullRequest>(SemanticTokensParams {
            text_document: file,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let SemanticTokensResult::Tokens(tokens) = tokens else {
        panic!("the whole list of tokens was due");
    };
    // `if` and `else` are keywords with the mark of the legend, and `PI`
    // is the 1 token with the type of a constant.
    let marked = tokens
        .data
        .iter()
        .filter(|token| token.token_modifiers_bitset == 1)
        .map(|token| (token.token_type, token.length))
        .collect::<Vec<_>>();
    assert_eq!(marked, [(0, 2), (0, 4)]);
    let constants = tokens
        .data
        .iter()
        .filter(|token| token.token_type == 8)
        .count();
    assert_eq!(constants, 1);

    // An editor that opens the file gets no problems for it, and a name
    // in it still says what it is.
    let text = editor.text_at(&consts);
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(consts.clone(), "hilen".to_string(), 1, text),
    });
    assert!(editor.problems().diagnostics.is_empty());
    let (same, name) = target(&mut editor, &pi);
    assert_eq!((same, name.as_str()), (consts.clone(), "PI"));
    // An address the server has no text for is refused.
    let nothing = Uri::from_str("hilen:std/nothing.hl").unwrap();
    assert_eq!(
        editor.refused::<Content>(ContentParams { uri: nothing }),
        "the standard library has no file `nothing.hl`"
    );
    editor.end();
}

#[test]
fn generic_hover_matches_explicit_code_at_the_definition_and_calls() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.hl").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    let source = "double T = a * 2\n\nmain {\n    print(double(5))\n    print(double(5.4))\n}\n";
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri, "hilen".to_string(), 1, source.to_string()),
    });
    assert!(editor.problems().diagnostics.is_empty());
    for place in [
        Position::new(0, 1),
        Position::new(3, 11),
        Position::new(4, 11),
    ] {
        let at = TextDocumentPositionParams::new(file.clone(), place);
        assert_eq!(
            hover(&mut editor, &at),
            "```hilen\nfn double<T>(a: T) -> T\n```"
        );
    }
    projects::retype(&mut editor, &file.uri, 2, "double T = missing\n");
    assert!(!editor.problems().diagnostics.is_empty());
    let at = TextDocumentPositionParams::new(file, Position::new(0, 1));
    assert_eq!(
        hover(&mut editor, &at),
        "```hilen\nfn double<T>(a: T) -> ?\n```"
    );
}
