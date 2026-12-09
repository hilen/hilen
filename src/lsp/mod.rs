//! The language server of Math. `math lsp` talks the language server
//! protocol on its stdin and stdout.

mod body;
mod index;
mod known;
mod shelf;
#[cfg(test)]
mod tests;
mod text;
mod walk;

use std::{borrow::Cow, collections::HashMap, path::PathBuf};

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    CodeLens, CodeLensOptions, CodeLensParams, Command, CompletionItem, CompletionItemKind,
    CompletionOptions, CompletionParams, CompletionResponse, Diagnostic, DiagnosticSeverity,
    GotoDefinitionParams, GotoDefinitionResponse, Hover, HoverContents, HoverParams,
    HoverProviderCapability, InitializeParams, InitializeResult, InlayHint, InlayHintKind,
    InlayHintLabel, InlayHintParams, Location, MarkupContent, MarkupKind, OneOf, Position,
    PublishDiagnosticsParams, ReferenceParams, RenameParams, SemanticToken, SemanticTokenModifier,
    SemanticTokenType, SemanticTokens, SemanticTokensFullOptions, SemanticTokensLegend,
    SemanticTokensOptions, SemanticTokensParams, SemanticTokensResult,
    SemanticTokensServerCapabilities, ServerCapabilities, ServerInfo, TextDocumentPositionParams,
    TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit, Uri, WorkspaceEdit,
    notification::{
        DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument,
        Notification as NotificationKind, PublishDiagnostics,
    },
    request::{
        CodeLensRequest, Completion, GotoDefinition, HoverRequest, InlayHintRequest, References,
        Rename, Request as RequestKind, SemanticTokensFullRequest,
    },
};
use serde_json::{Value, from_value, to_value};
use url::Url;

use self::{
    index::{Index, Role, Symbol},
    known::{Home, Known, OfferKind},
    shelf::{Book, book, book_of, books, file_uri, header_copy, write_copies},
    text::{Encoding, Lines},
};
use crate::{
    ast::PARAM,
    build::{Failed, look},
    cache::root,
    check::{World, check},
    error::{Error, Origin, Pos},
    lexer::{is_name, scan},
    library,
    project::Project,
};

const NAME: &str = "math";
/// The name of the function a program starts in.
const MAIN: &str = "main";
/// The command of the lens on `main`. An editor that knows it runs the
/// file, with `math run`, the address of the file is its 1 argument.
const RUN_COMMAND: &str = "math.run";
/// The token type of a constant and the mark of a keyword that picks what
/// runs, like `if`. The protocol has no name for either, these are the
/// ones rust-analyzer sends, which editors know.
const CONSTANT: &str = "const";
const CONTROL_FLOW: &str = "controlFlow";
/// The roles in the order the legend numbers them.
const ROLES: [Role; 10] = [
    Role::Keyword,
    Role::Number,
    Role::Type,
    Role::Function,
    Role::Parameter,
    Role::Comment,
    Role::Variable,
    Role::Field,
    Role::Constant,
    Role::TypeParameter,
];

pub fn serve() -> Result<(), Error> {
    // With no copies a jump into the standard library finds no file, the
    // rest of the server works.
    if let Err(error) = write_copies() {
        eprintln!("math lsp: the copies of the standard library were not written: {error}");
    }
    let (connection, io_threads) = Connection::stdio();
    let outcome = run(&connection);
    // The thread that writes ends when the last sender is gone.
    drop(connection);
    io_threads.join().map_err(Error::backend)?;
    outcome
}

fn run(connection: &Connection) -> Result<(), Error> {
    let (id, params) = connection.initialize_start().map_err(Error::backend)?;
    let params: InitializeParams = from_value(params).map_err(Error::backend)?;
    let mut server = Server {
        encoding: Encoding::picked(&params),
        docs: HashMap::new(),
        headers: HashMap::new(),
    };
    let result = InitializeResult {
        capabilities: server.capabilities(),
        server_info: Some(ServerInfo {
            name: NAME.to_string(),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
        }),
    };
    let result = to_value(result).map_err(Error::backend)?;
    connection
        .initialize_finish(id, result)
        .map_err(Error::backend)?;
    for message in &connection.receiver {
        match message {
            Message::Request(request) => {
                if connection
                    .handle_shutdown(&request)
                    .map_err(Error::backend)?
                {
                    return Ok(());
                }
                send(connection, Message::Response(server.answer(request)))?;
            }
            Message::Notification(notification) => {
                if let Some(problems) = server.told(notification) {
                    let method = PublishDiagnostics::METHOD.to_string();
                    let notice = Notification::new(method, problems);
                    send(connection, Message::Notification(notice))?;
                }
            }
            // This side asks the editor nothing, so no answer is due.
            Message::Response(_) => {}
        }
    }
    Ok(())
}

fn send(connection: &Connection, message: Message) -> Result<(), Error> {
    connection.sender.send(message).map_err(Error::backend)
}

/// The params of a notice as their type. One that does not fit is told on
/// stderr and left out, the server goes on.
fn read<N: NotificationKind>(params: Value) -> Option<N::Params> {
    match from_value(params) {
        Ok(params) => Some(params),
        Err(error) => {
            eprintln!(
                "math lsp: the params of {} were not read: {error}",
                N::METHOD
            );
            None
        }
    }
}

fn reply<R: RequestKind>(
    request: Request,
    answer: impl FnOnce(R::Params) -> Result<R::Result, String>,
) -> Response {
    let Request { id, params, .. } = request;
    let refused = |message| Response::new_err(id.clone(), ErrorCode::InvalidParams as i32, message);
    match from_value::<R::Params>(params) {
        Ok(params) => match answer(params) {
            Ok(result) => Response::new_ok(id.clone(), result),
            Err(message) => refused(message),
        },
        Err(error) => refused(error.to_string()),
    }
}

fn token_type(role: Role) -> SemanticTokenType {
    match role {
        Role::Keyword | Role::Control => SemanticTokenType::KEYWORD,
        Role::Number => SemanticTokenType::NUMBER,
        Role::Type => SemanticTokenType::TYPE,
        Role::Function => SemanticTokenType::FUNCTION,
        Role::Parameter => SemanticTokenType::PARAMETER,
        Role::Comment => SemanticTokenType::COMMENT,
        Role::Variable => SemanticTokenType::VARIABLE,
        Role::Field => SemanticTokenType::PROPERTY,
        Role::Constant => SemanticTokenType::new(CONSTANT),
        Role::TypeParameter => SemanticTokenType::TYPE_PARAMETER,
    }
}

/// An open file with what a request needs of it.
struct View<'a> {
    text: &'a str,
    lines: Lines<'a>,
    index: Index,
    /// The texts the file can name things of.
    shelf: Cow<'static, [Book]>,
}

impl View<'_> {
    /// What the file can name: its own names, the standard library, and in
    /// a project the other source files and the libraries.
    fn known(&self) -> Known<'_> {
        Known {
            index: &self.index,
            library: &self.shelf,
        }
    }
}

/// The project an open file is a part of.
struct Around {
    /// The project with the text of each open file as the editor has it.
    project: Project,
    /// The place of the file among the source files of the project.
    own: usize,
}

struct Server {
    encoding: Encoding,
    /// The text of every open file, as the editor has it.
    docs: HashMap<Uri, String>,
    /// The libraries of each project an open file is a part of, by the
    /// folder of the project: each library with its name and its header.
    /// The check of a changed file reads them again.
    headers: HashMap<PathBuf, Vec<(String, String)>>,
}

/// The file an address names.
fn file_of(uri: &Uri) -> Option<PathBuf> {
    Url::parse(uri.as_str()).ok()?.to_file_path().ok()
}

impl Server {
    fn capabilities(&self) -> ServerCapabilities {
        let tokens = SemanticTokensOptions {
            legend: SemanticTokensLegend {
                token_types: ROLES.map(token_type).to_vec(),
                token_modifiers: vec![SemanticTokenModifier::new(CONTROL_FLOW)],
            },
            full: Some(SemanticTokensFullOptions::Bool(true)),
            ..SemanticTokensOptions::default()
        };
        ServerCapabilities {
            position_encoding: Some(self.encoding.kind()),
            text_document_sync: Some(TextDocumentSyncCapability::Kind(
                TextDocumentSyncKind::INCREMENTAL,
            )),
            semantic_tokens_provider: Some(
                SemanticTokensServerCapabilities::SemanticTokensOptions(tokens),
            ),
            definition_provider: Some(OneOf::Left(true)),
            hover_provider: Some(HoverProviderCapability::Simple(true)),
            completion_provider: Some(CompletionOptions::default()),
            references_provider: Some(OneOf::Left(true)),
            rename_provider: Some(OneOf::Left(true)),
            code_lens_provider: Some(CodeLensOptions {
                resolve_provider: Some(false),
            }),
            inlay_hint_provider: Some(OneOf::Left(true)),
            ..ServerCapabilities::default()
        }
    }

    /// A notice of the editor. Gives the problems to send back when the
    /// text of a file changed.
    fn told(&mut self, notification: Notification) -> Option<PublishDiagnosticsParams> {
        let Notification { method, params } = notification;
        match method.as_str() {
            DidOpenTextDocument::METHOD => {
                let file = read::<DidOpenTextDocument>(params)?.text_document;
                self.docs.insert(file.uri.clone(), file.text);
                Some(self.problems(file.uri, Some(file.version)))
            }
            DidChangeTextDocument::METHOD => {
                let changed = read::<DidChangeTextDocument>(params)?;
                let file = changed.text_document;
                let text = self.docs.get_mut(&file.uri)?;
                for change in changed.content_changes {
                    let Some(range) = change.range else {
                        *text = change.text;
                        continue;
                    };
                    let lines = Lines::new(text, self.encoding);
                    let bytes = lines.byte(range.start)..lines.byte(range.end);
                    text.replace_range(bytes, &change.text);
                }
                Some(self.problems(file.uri, Some(file.version)))
            }
            DidCloseTextDocument::METHOD => {
                let file = read::<DidCloseTextDocument>(params)?.text_document;
                self.docs.remove(&file.uri);
                // The problems of a closed file leave the list of the editor.
                Some(PublishDiagnosticsParams::new(file.uri, Vec::new(), None))
            }
            _ => None,
        }
    }

    fn answer(&self, request: Request) -> Response {
        match request.method.as_str() {
            SemanticTokensFullRequest::METHOD => {
                reply::<SemanticTokensFullRequest>(request, |params| Ok(self.tokens(&params)))
            }
            GotoDefinition::METHOD => {
                reply::<GotoDefinition>(request, |params| Ok(self.definition(&params)))
            }
            HoverRequest::METHOD => {
                reply::<HoverRequest>(request, |params| Ok(self.hover(&params)))
            }
            Completion::METHOD => {
                reply::<Completion>(request, |params| Ok(self.completion(&params)))
            }
            References::METHOD => {
                reply::<References>(request, |params| Ok(self.references(&params)))
            }
            Rename::METHOD => reply::<Rename>(request, |params| self.rename(&params)),
            CodeLensRequest::METHOD => {
                reply::<CodeLensRequest>(request, |params| self.lenses(&params))
            }
            InlayHintRequest::METHOD => {
                reply::<InlayHintRequest>(request, |params| Ok(self.hints(&params)))
            }
            method => Response::new_err(
                request.id.clone(),
                ErrorCode::MethodNotFound as i32,
                format!("math does not answer {method}"),
            ),
        }
    }

    fn view(&self, uri: &Uri) -> Option<View<'_>> {
        let text = self.docs.get(uri)?;
        let scan = scan(text, Origin::Program);
        let shelf = self.shelf(uri);
        Some(View {
            text,
            lines: Lines::new(text, self.encoding),
            index: Index::new(&scan.tokens, &scan.comments, &shelf),
            shelf,
        })
    }

    /// The project an open file is a part of. None for a file that stands
    /// alone, and for one the disk does not have yet.
    fn around(&self, uri: &Uri) -> Option<Around> {
        let path = file_of(uri)?;
        // A project file that does not read is told by the build, the
        // editor shows the file like one that stands alone.
        let mut project = Project::find(&path).ok()??;
        let open: HashMap<PathBuf, &String> = self
            .docs
            .iter()
            .filter_map(|(uri, text)| Some((file_of(uri)?, text)))
            .collect();
        let mut own = None;
        for (at, file) in project.files.iter_mut().enumerate() {
            let place = project.folder.join(&file.name);
            if let Some(text) = open.get(&place) {
                file.text.clone_from(text);
            }
            if place == path {
                own = Some(at);
            }
        }
        Some(Around { project, own: own? })
    }

    /// The texts a file can name things of: the standard library, and in a
    /// project the other source files and the headers of the libraries.
    fn shelf(&self, uri: &Uri) -> Cow<'static, [Book]> {
        let Some(around) = self.around(uri) else {
            return Cow::Borrowed(books());
        };
        let Around { project, own } = around;
        let mut shelf = books().to_vec();
        if let Some(headers) = self.headers.get(&project.folder) {
            for (name, header) in headers {
                let uri = header_copy(name, header);
                shelf.push(book(header.clone(), uri, books()));
            }
        }
        for (at, file) in project.files.into_iter().enumerate() {
            if at != own {
                let uri = file_uri(&project.folder.join(&file.name));
                shelf.push(book(file.text, uri, books()));
            }
        }
        Cow::Owned(shelf)
    }

    /// The symbol under the cursor of a request, with its file.
    fn symbol_at(&self, place: &TextDocumentPositionParams) -> Option<(View<'_>, Symbol)> {
        let view = self.view(&place.text_document.uri)?;
        let byte = view.lines.byte(place.position);
        let symbol = view.index.name_at(byte)?.symbol.clone();
        Some((view, symbol))
    }

    /// The first mistake the compiler finds in the text of a file, or in
    /// the project the file is a part of. A copy of a file of the standard
    /// library or of the header of a library is no program and has none.
    fn problems(&mut self, uri: Uri, version: Option<i32>) -> PublishDiagnosticsParams {
        let found = self.problem_of(&uri).into_iter().collect();
        PublishDiagnosticsParams::new(uri, found, version)
    }

    fn problem_of(&mut self, uri: &Uri) -> Option<Diagnostic> {
        let kept = root().zip(file_of(uri));
        if kept.is_some_and(|(root, path)| path.starts_with(root)) {
            return None;
        }
        let Some(around) = self.around(uri) else {
            let text = self.docs.get(uri)?;
            if book_of(text).is_some() {
                return None;
            }
            // A project file that does not read is the mistake to tell: the
            // names of the project are not known without it.
            if let Some(Err(error)) = file_of(uri).map(|path| Project::find(&path)) {
                return Some(self.diagnostic(text, None, error.message().to_string()));
            }
            let scan = scan(text, Origin::Program);
            let error = match scan.error {
                Some(error) => error,
                None => library::with(scan.tokens.clone())
                    .and_then(|program| check(&program, &World::PROGRAM))
                    .err()?,
            };
            let own = error.pos().filter(|pos| pos.origin == Origin::Program);
            return Some(self.diagnostic(text, own, error.message().to_string()));
        };
        // The check of a project is a build of it with no program made, so
        // the editor and `math run` tell the same mistake.
        let looked = look(&around.project);
        self.headers
            .insert(around.project.folder.clone(), looked.headers);
        let Failed { error, texts } = looked.failed?;
        let text = self.docs.get(uri)?;
        let own = error
            .pos()
            .filter(|pos| pos.origin == Origin::File(around.own));
        // A mistake in another text names that text.
        let message = match own {
            Some(_) => error.message().to_string(),
            None => error.describe_in(&around.project.name, &texts),
        };
        Some(self.diagnostic(text, own, message))
    }

    /// A mistake as the editor shows it in the text of a file. `own` is its
    /// place in that text. With none it shows on the first line: a mistake
    /// of the whole program, like a missing `main`, or one in another text.
    fn diagnostic(&self, text: &str, own: Option<Pos>, message: String) -> Diagnostic {
        let scan = scan(text, Origin::Program);
        let lines = Lines::new(text, self.encoding);
        let bytes = match own {
            Some(pos) => {
                let start = lines.byte_of(pos);
                let token = scan
                    .tokens
                    .iter()
                    .find(|token| token.range.start == start && !token.range.is_empty());
                match token {
                    Some(token) => token.range.clone(),
                    // A char the lexer does not know is no token.
                    None => start..start + text[start..].chars().next().map_or(0, char::len_utf8),
                }
            }
            None => 0..text.find('\n').unwrap_or(text.len()),
        };
        Diagnostic {
            range: lines.range(&bytes),
            severity: Some(DiagnosticSeverity::ERROR),
            source: Some(NAME.to_string()),
            message,
            ..Diagnostic::default()
        }
    }

    fn tokens(&self, params: &SemanticTokensParams) -> Option<SemanticTokensResult> {
        let view = self.view(&params.text_document.uri)?;
        let mut data = Vec::with_capacity(view.index.marks.len());
        let mut last = Position::new(0, 0);
        for (bytes, role) in &view.index.marks {
            let range = view.lines.range(bytes);
            let (start, end) = (range.start, range.end);
            // `if` is a keyword with the mark of the legend, its first bit.
            let (role, marks) = match role {
                Role::Control => (Role::Keyword, 1),
                other => (*other, 0),
            };
            let number = ROLES.iter().position(|known| *known == role)?;
            // Each token says how far it starts after the one before, on
            // the same line in units, else in lines.
            data.push(SemanticToken {
                delta_line: start.line.saturating_sub(last.line),
                delta_start: if start.line == last.line {
                    start.character.saturating_sub(last.character)
                } else {
                    start.character
                },
                length: end.character.saturating_sub(start.character),
                token_type: u32::try_from(number).ok()?,
                token_modifiers_bitset: marks,
            });
            last = start;
        }
        Some(SemanticTokensResult::Tokens(SemanticTokens {
            result_id: None,
            data,
        }))
    }

    /// Where the name under the cursor is defined: in its file, in another
    /// source file of its project, or in the copy of a file of the standard
    /// library or of the header of a library.
    fn definition(&self, params: &GotoDefinitionParams) -> Option<GotoDefinitionResponse> {
        let place = &params.text_document_position_params;
        let (view, symbol) = self.symbol_at(place)?;
        let (home, bytes) = view.known().definition(&symbol)?;
        let location = match home {
            Home::Here => Location::new(place.text_document.uri.clone(), view.lines.range(&bytes)),
            Home::Library(at) => {
                let book = view.shelf.get(at)?;
                let lines = Lines::new(&book.text, self.encoding);
                Location::new(book.uri.clone()?, lines.range(&bytes))
            }
        };
        Some(GotoDefinitionResponse::Scalar(location))
    }

    fn hover(&self, params: &HoverParams) -> Option<Hover> {
        let (view, symbol) = self.symbol_at(&params.text_document_position_params)?;
        let code = view.known().describe(&symbol, view.text)?;
        let mut value = format!("```{NAME}\n{code}\n```");
        // A built in type has no source to show, a sentence says what it is.
        if let Some(about) = Known::about(&symbol) {
            value.push_str("\n\n");
            value.push_str(about);
        }
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            }),
            range: None,
        })
    }

    fn completion(&self, params: &CompletionParams) -> Option<CompletionResponse> {
        let place = &params.text_document_position;
        let view = self.view(&place.text_document.uri)?;
        let byte = view.lines.byte(place.position);
        let items = view
            .known()
            .offers(byte, view.text)
            .into_iter()
            .map(|offer| CompletionItem {
                label: offer.label,
                kind: Some(match offer.kind {
                    OfferKind::Function => CompletionItemKind::FUNCTION,
                    OfferKind::Method => CompletionItemKind::METHOD,
                    OfferKind::Struct => CompletionItemKind::STRUCT,
                    OfferKind::Field => CompletionItemKind::FIELD,
                    OfferKind::Local => CompletionItemKind::VARIABLE,
                    OfferKind::Keyword => CompletionItemKind::KEYWORD,
                    OfferKind::Type => CompletionItemKind::TYPE_PARAMETER,
                    OfferKind::Constant => CompletionItemKind::CONSTANT,
                }),
                detail: Some(offer.detail).filter(|detail| !detail.is_empty()),
                ..CompletionItem::default()
            })
            .collect();
        Some(CompletionResponse::Array(items))
    }

    fn references(&self, params: &ReferenceParams) -> Option<Vec<Location>> {
        let place = &params.text_document_position;
        let (view, symbol) = self.symbol_at(place)?;
        let uses = view.index.uses(&symbol);
        Some(
            uses.iter()
                .map(|bytes| {
                    Location::new(place.text_document.uri.clone(), view.lines.range(bytes))
                })
                .collect(),
        )
    }

    /// A lens on the name of `main`, where an editor shows its run button.
    /// A file with no `main` is no program and has none.
    fn lenses(&self, params: &CodeLensParams) -> Result<Option<Vec<CodeLens>>, String> {
        let uri = &params.text_document.uri;
        let Some(view) = self.view(uri) else {
            return Ok(None);
        };
        let Some(main) = view.index.free(MAIN) else {
            return Ok(Some(Vec::new()));
        };
        let file = to_value(uri).map_err(|error| error.to_string())?;
        Ok(Some(vec![CodeLens {
            range: view.lines.range(&main.range),
            command: Some(Command::new(
                "Run".to_string(),
                RUN_COMMAND.to_string(),
                Some(vec![file]),
            )),
            data: None,
        }]))
    }

    /// What each function gives that leaves that to its body, as a hint
    /// behind its head: an editor shows `-> R` there in gray. Only the
    /// hints inside the asked part of the file come.
    fn hints(&self, params: &InlayHintParams) -> Option<Vec<InlayHint>> {
        let view = self.view(&params.text_document.uri)?;
        let asked = params.range;
        let hints = view
            .index
            .functions
            .iter()
            .filter(|function| !function.written)
            .filter_map(|function| {
                let ty = function.result.as_ref()?;
                let position = view.lines.position(function.header.end);
                let inside = asked.start <= position && position <= asked.end;
                inside.then(|| InlayHint {
                    position,
                    label: InlayHintLabel::String(format!("-> {}", ty.written())),
                    kind: Some(InlayHintKind::TYPE),
                    text_edits: None,
                    tooltip: None,
                    padding_left: Some(true),
                    padding_right: None,
                    data: None,
                })
            })
            .collect();
        Some(hints)
    }

    fn rename(&self, params: &RenameParams) -> Result<Option<WorkspaceEdit>, String> {
        let new_name = &params.new_name;
        if !is_name(new_name) {
            return Err(format!("`{new_name}` is not a name Math can use"));
        }
        let place = &params.text_document_position;
        let Some((view, symbol)) = self.symbol_at(place) else {
            return Ok(None);
        };
        // A name of the standard library is defined in another text.
        let defined = match view.known().definition(&symbol) {
            Some((Home::Here, bytes)) if book_of(view.text).is_none() => bytes,
            _ => return Err("only a name this file defines can be renamed".to_string()),
        };
        let uses = view.index.uses(&symbol);
        // The parameter of a function that takes 1 value is defined by the
        // type in the head, where no name stands.
        if !uses.contains(&defined) {
            return Err(format!(
                "the parameter of a function that takes 1 value is always `{PARAM}`"
            ));
        }
        let edits = uses
            .iter()
            .map(|bytes| TextEdit::new(view.lines.range(bytes), new_name.clone()))
            .collect();
        let uri = place.text_document.uri.clone();
        Ok(Some(WorkspaceEdit::new(HashMap::from([(uri, edits)]))))
    }
}
