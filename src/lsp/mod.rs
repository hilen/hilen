//! The language server of Math. `math lsp` talks the language server
//! protocol on its stdin and stdout.

mod body;
mod c_code;
mod c_names;
mod content;
mod explicit;
mod heads;
mod index;
mod known;
mod problems;
mod shelf;
#[cfg(test)]
mod tests;
mod text;
mod walk;

use std::{borrow::Cow, cell::RefCell, collections::HashMap, mem::take, ops::Range, path::PathBuf};

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    CodeLens, CodeLensOptions, CodeLensParams, Command, CompletionItem, CompletionItemKind,
    CompletionOptions, CompletionParams, CompletionResponse, GotoDefinitionParams,
    GotoDefinitionResponse, Hover, HoverContents, HoverParams, HoverProviderCapability,
    InitializeParams, InlayHint, InlayHintKind, InlayHintLabel, InlayHintParams, Location,
    MarkupContent, MarkupKind, OneOf, Position, PublishDiagnosticsParams, ReferenceParams,
    RenameParams, SemanticToken, SemanticTokenModifier, SemanticTokenType, SemanticTokens,
    SemanticTokensFullOptions, SemanticTokensLegend, SemanticTokensOptions, SemanticTokensParams,
    SemanticTokensResult, SemanticTokensServerCapabilities, ServerCapabilities, ServerInfo,
    TextDocumentPositionParams, TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit, Uri,
    WorkspaceEdit,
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
    c_code::{CRequest, KeptC, c_marks, is_c},
    content::{
        Capabilities, ContentParams, ContentWorkspace, Started, TextDocumentContent,
        TextDocumentContentRefresh, header_uri, is_content,
    },
    explicit::{ExplicitRequest, Kept, source_of},
    index::{Function, Index, Numbers, Role, Symbol, Ty},
    known::{Home, Known, OfferKind},
    problems::clean,
    shelf::{Book, Part, book, books, file_uri, sources},
    text::{Encoding, Lines},
};
use crate::{
    ast::PARAM,
    check::{World, check},
    error::{Error, Origin},
    lexer::{Scan, is_name, scan},
    library,
    project::Project,
};

const NAME: &str = "math";

/// The type of each written number of a text, as the compiler settles it
/// from the function the number stands in. None for a text with a
/// mistake, and for a file that needs the other files of its project: a
/// number is shown as a `Z` there, or as an `R` when it has a `.`.
fn settled(text: &str, scan: &Scan) -> Numbers {
    if scan.error.is_some() {
        return Numbers::new();
    }
    let checked = library::with(text, scan.tokens.clone())
        .and_then(|program| check(&program, &World::EDITOR));
    let Ok(checked) = checked else {
        return Numbers::new();
    };
    checked
        .numbers
        .into_iter()
        .filter(|(pos, _)| pos.origin == Origin::Program)
        .filter_map(|(pos, ty)| Some(((pos.line, pos.column), Ty::number(ty)?)))
        .collect()
}
/// The language of a project file, for a line of it in a hover.
const TOML: &str = "toml";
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
const ROLES: [Role; 13] = [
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
    Role::Library,
    Role::Case,
    Role::Text,
];

pub fn serve() -> Result<(), Error> {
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
        marked: HashMap::new(),
        stale: Vec::new(),
        asked: 0,
        explicit: HashMap::new(),
        c: RefCell::new(HashMap::new()),
    };
    let result = Started {
        capabilities: Capabilities {
            base: server.capabilities(),
            workspace: ContentWorkspace::new(),
        },
        server_info: ServerInfo {
            name: NAME.to_string(),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
        },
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
                for problems in server.told(notification) {
                    let method = PublishDiagnostics::METHOD.to_string();
                    let notice = Notification::new(method, problems);
                    send(connection, Message::Notification(notice))?;
                }
                for uri in take(&mut server.stale) {
                    server.asked += 1;
                    let id = RequestId::from(server.asked);
                    let method = TextDocumentContentRefresh::METHOD.to_string();
                    let ask = Request::new(id, method, ContentParams { uri });
                    send(connection, Message::Request(ask))?;
                }
            }
            // The editor answers a refresh with nothing.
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
        Role::Library => SemanticTokenType::NAMESPACE,
        Role::Case => SemanticTokenType::ENUM_MEMBER,
        Role::Text => SemanticTokenType::STRING,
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
        Known::new(&self.index, &self.shelf)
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
    /// The files that are not open and show a mistake of a project, by
    /// the folder of the project. The next check of the project takes the
    /// mistake away from the ones that have none any more.
    marked: HashMap<PathBuf, Vec<Uri>>,
    /// The open headers whose text changed, the editor is asked to read
    /// them again.
    stale: Vec<Uri>,
    /// The number of the last request of the server to the editor.
    asked: i32,
    /// The explicit code of each file the server checked, by the address
    /// of the file.
    explicit: HashMap<Uri, Kept>,
    /// The last C that built of each file an editor asked the C of, by the
    /// address of the file.
    c: RefCell<HashMap<Uri, KeptC>>,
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
    /// text of a file changed: in a project the ones of every file the
    /// change can touch.
    fn told(&mut self, notification: Notification) -> Vec<PublishDiagnosticsParams> {
        let Notification { method, params } = notification;
        match method.as_str() {
            DidOpenTextDocument::METHOD => {
                let Some(opened) = read::<DidOpenTextDocument>(params) else {
                    return Vec::new();
                };
                let file = opened.text_document;
                self.docs.insert(file.uri.clone(), file.text);
                self.problems(&file.uri, Some(file.version))
            }
            DidChangeTextDocument::METHOD => {
                let Some(changed) = read::<DidChangeTextDocument>(params) else {
                    return Vec::new();
                };
                let file = changed.text_document;
                let Some(text) = self.docs.get_mut(&file.uri) else {
                    return Vec::new();
                };
                for change in changed.content_changes {
                    let Some(range) = change.range else {
                        *text = change.text;
                        continue;
                    };
                    let lines = Lines::new(text, self.encoding);
                    let bytes = lines.byte(range.start)..lines.byte(range.end);
                    text.replace_range(bytes, &change.text);
                }
                self.problems(&file.uri, Some(file.version))
            }
            DidCloseTextDocument::METHOD => {
                let Some(closed) = read::<DidCloseTextDocument>(params) else {
                    return Vec::new();
                };
                let uri = closed.text_document.uri;
                self.docs.remove(&uri);
                // The problems of a closed file leave the list of the editor.
                let mut sent = vec![clean(&uri, None)];
                sent.extend(self.closed(&uri));
                sent
            }
            _ => Vec::new(),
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
            TextDocumentContent::METHOD => {
                reply::<TextDocumentContent>(request, |params| self.content(&params.uri))
            }
            ExplicitRequest::METHOD => {
                reply::<ExplicitRequest>(request, |params| self.explicit(&params.uri))
            }
            CRequest::METHOD => reply::<CRequest>(request, |params| self.c_code(&params.uri)),
            method => Response::new_err(
                request.id.clone(),
                ErrorCode::MethodNotFound as i32,
                format!("math does not answer {method}"),
            ),
        }
    }

    /// An open file of Math. A text of C is no Math, so it has none.
    fn view(&self, uri: &Uri) -> Option<View<'_>> {
        if is_c(uri) {
            return None;
        }
        let text = self.docs.get(uri)?;
        let scan = scan(text, Origin::Program);
        let shelf = self.shelf(uri);
        Some(View {
            text,
            lines: Lines::new(text, self.encoding),
            index: Index::with_numbers(&scan.tokens, &scan.comments, &shelf, settled(text, &scan)),
            shelf,
        })
    }

    /// The project an open file is a part of. None for a file that stands
    /// alone, and for one the disk does not have yet. A project file that
    /// does not read is told with the problems, a request shows the file
    /// like one that stands alone.
    fn around(&self, uri: &Uri) -> Option<Around> {
        self.project_of(uri).ok()?
    }

    /// The project an open file is a part of, or why its project file does
    /// not read.
    fn project_of(&self, uri: &Uri) -> Result<Option<Around>, Error> {
        let Some(path) = file_of(uri) else {
            return Ok(None);
        };
        let Some(mut project) = Project::find(&path)? else {
            return Ok(None);
        };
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
        Ok(own.map(|own| Around { project, own }))
    }

    /// The texts a file can name things of: the standard library, and in a
    /// project the headers of the libraries and the other source files.
    /// Explicit code names the things its file names.
    fn shelf(&self, uri: &Uri) -> Cow<'static, [Book]> {
        let source = source_of(uri);
        let uri = source.as_ref().unwrap_or(uri);
        let Some(around) = self.around(uri) else {
            return Cow::Borrowed(books());
        };
        let Around { project, own } = around;
        let mut shelf = books().to_vec();
        if let Some(headers) = self.headers.get(&project.folder) {
            for (name, header) in headers {
                let uri = header_uri(&project.folder, name);
                let part = Part::Header(name.clone());
                shelf.push(book(header.clone(), uri, part, books()));
            }
        }
        let folder = &project.folder;
        let address = |name: &str| file_uri(&folder.join(name));
        let files = project.files.into_iter();
        let files = files.map(|file| (file.text, address(&file.name)));
        let mut files = sources(files.collect(), &shelf);
        // The text itself is no book on its own shelf.
        files.remove(own);
        shelf.extend(files);
        Cow::Owned(shelf)
    }

    /// The symbol under the cursor of a request, with its file.
    fn symbol_at(&self, place: &TextDocumentPositionParams) -> Option<(View<'_>, Symbol)> {
        let view = self.view(&place.text_document.uri)?;
        let byte = view.lines.byte(place.position);
        let symbol = view.index.name_at(byte)?.symbol.clone();
        Some((view, symbol))
    }

    fn tokens(&self, params: &SemanticTokensParams) -> Option<SemanticTokensResult> {
        let uri = &params.text_document.uri;
        if is_c(uri) {
            let text = self.docs.get(uri)?;
            let lines = Lines::new(text, self.encoding);
            return encoded(&lines, &c_marks(text));
        }
        let view = self.view(uri)?;
        encoded(&view.lines, &view.index.marks)
    }

    /// Where the name under the cursor is defined: in its file, in another
    /// source file of its project, or in the copy of a file of the standard
    /// library or of the header of a library.
    fn definition(&self, params: &GotoDefinitionParams) -> Option<GotoDefinitionResponse> {
        let place = &params.text_document_position_params;
        if is_c(&place.text_document.uri) {
            return self.c_definition(place).map(GotoDefinitionResponse::Scalar);
        }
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
        let place = &params.text_document_position_params;
        if is_c(&place.text_document.uri) {
            return self.c_hover(place);
        }
        let (view, symbol) = self.symbol_at(place)?;
        let value = if let Symbol::Library(library) = &symbol {
            // What a library is stands in the project file.
            let line = self.named_line(&place.text_document.uri, library)?;
            format!("```{TOML}\n{line}\n```")
        } else {
            let code = view.known().describe(&symbol, view.text)?;
            let mut value = format!("```{NAME}\n{code}\n```");
            // A built in type has no source to show, a sentence says what
            // it is.
            if let Some(about) = Known::about(&symbol) {
                value.push_str("\n\n");
                value.push_str(about);
            }
            value
        };
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            }),
            range: None,
        })
    }

    /// The line of the project file of an open file that names a library.
    fn named_line(&self, uri: &Uri, library: &str) -> Option<String> {
        let project = self.around(uri)?.project;
        let named = project.named(library)?.bytes.start;
        let text = &project.manifest;
        let start = text.get(..named)?.rfind('\n').map_or(0, |at| at + 1);
        let end = text[named..].find('\n').map_or(text.len(), |at| named + at);
        Some(text[start..end].trim().to_string())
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
                    OfferKind::Enum => CompletionItemKind::ENUM,
                    OfferKind::Case => CompletionItemKind::ENUM_MEMBER,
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
        let mut places = Vec::new();
        for (uri, ranges) in self.uses(&view, &symbol, &place.text_document.uri) {
            places.extend(
                ranges
                    .into_iter()
                    .map(|range| Location::new(uri.clone(), range)),
            );
        }
        Some(places)
    }

    /// Every place a symbol is written, the one that defines it too, by
    /// file: in the text of the view, whose address is `uri`, and in the
    /// other source files of its project. A parameter or a name a body
    /// declares is known in its own text alone.
    fn uses(&self, view: &View, symbol: &Symbol, uri: &Uri) -> Vec<(Uri, Vec<lsp_types::Range>)> {
        let own = view.index.uses(symbol);
        let own = own.iter().map(|bytes| view.lines.range(bytes)).collect();
        let mut uses = vec![(uri.clone(), own)];
        if matches!(symbol, Symbol::Local { .. }) {
            return uses;
        }
        for book in view.shelf.iter().filter(|book| book.part == Part::Source) {
            let Some(uri) = &book.uri else {
                continue;
            };
            let lines = Lines::new(&book.text, self.encoding);
            let found = book.index.uses(symbol);
            if !found.is_empty() {
                let found = found.iter().map(|bytes| lines.range(bytes)).collect();
                uses.push((uri.clone(), found));
            }
        }
        uses
    }

    /// A lens on the name of each function that takes no value and of each
    /// test, where an editor shows its run button. The command of the lens
    /// has the file, and the name of the function when it is not `main` or
    /// of the test: `math run` takes the same words.
    fn lenses(&self, params: &CodeLensParams) -> Result<Option<Vec<CodeLens>>, String> {
        let uri = &params.text_document.uri;
        // A file of the standard library or the header of a library is no
        // program, nothing in it runs.
        if is_content(uri) {
            return Ok(Some(Vec::new()));
        }
        let Some(view) = self.view(uri) else {
            return Ok(None);
        };
        let file = to_value(uri).map_err(|error| error.to_string())?;
        let runs =
            |function: &&Function| function.owner.is_none() && function.params().next().is_none();
        let lenses = view
            .index
            .functions
            .iter()
            .filter(runs)
            .map(|function| {
                let mut arguments = vec![file.clone()];
                if function.test || function.name != MAIN {
                    arguments.push(Value::String(function.name.clone()));
                }
                CodeLens {
                    range: view.lines.range(&function.range),
                    command: Some(Command::new(
                        "Run".to_string(),
                        RUN_COMMAND.to_string(),
                        Some(arguments),
                    )),
                    data: None,
                }
            })
            .collect();
        Ok(Some(lenses))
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
        // A name of the standard library or of a library is defined in a
        // text that cannot change.
        let known = view.known();
        let defined = match known.definition(&symbol) {
            Some((Home::Here, bytes)) if !is_content(&place.text_document.uri) => Some(bytes),
            // Another source file of the project defines it.
            Some((Home::Library(at), _))
                if view
                    .shelf
                    .get(at)
                    .is_some_and(|book| book.part == Part::Source) =>
            {
                None
            }
            _ => {
                return Err(
                    "only a name this file or its project defines can be renamed".to_string(),
                );
            }
        };
        // The parameter of a function that takes 1 value is defined by the
        // type in the head, where no name stands.
        if let Some(defined) = &defined
            && !view.index.uses(&symbol).contains(defined)
        {
            return Err(format!(
                "the parameter of a function that takes 1 value is always `{PARAM}`"
            ));
        }
        let uses = self.uses(&view, &symbol, &place.text_document.uri);
        let edit = |range| TextEdit::new(range, new_name.clone());
        let edits = uses
            .into_iter()
            .map(|(uri, ranges)| (uri, ranges.into_iter().map(edit).collect()));
        Ok(Some(WorkspaceEdit::new(edits.collect())))
    }
}

/// The semantic tokens of the marks of a text, each a range of bytes with
/// its role.
fn encoded(lines: &Lines, marks: &[(Range<usize>, Role)]) -> Option<SemanticTokensResult> {
    let mut data = Vec::with_capacity(marks.len());
    let mut last = Position::new(0, 0);
    for (bytes, role) in marks {
        // `if` is a keyword with the mark of the legend, its first bit.
        let (role, bits) = match role {
            Role::Control => (Role::Keyword, 1),
            other => (*other, 0),
        };
        let number = ROLES.iter().position(|known| *known == role)?;
        // A token of the editor stays on 1 line, so a raw text over lines
        // is 1 token for each of them.
        for piece in lines.pieces(bytes) {
            let range = lines.range(&piece);
            let (start, end) = (range.start, range.end);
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
                token_modifiers_bitset: bits,
            });
            last = start;
        }
    }
    Some(SemanticTokensResult::Tokens(SemanticTokens {
        result_id: None,
        data,
    }))
}
