//! The language server of Math. `math lsp` talks the language server
//! protocol on its stdin and stdout.

mod index;
mod text;
mod walk;

use std::collections::HashMap;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    CodeLens, CodeLensOptions, CodeLensParams, Command, CompletionItem, CompletionItemKind,
    CompletionOptions, CompletionParams, CompletionResponse, Diagnostic, DiagnosticSeverity,
    GotoDefinitionParams, GotoDefinitionResponse, Hover, HoverContents, HoverParams,
    HoverProviderCapability, InitializeParams, InitializeResult, Location, MarkupContent,
    MarkupKind, OneOf, Position, PublishDiagnosticsParams, ReferenceParams, RenameParams,
    SemanticToken, SemanticTokenType, SemanticTokens, SemanticTokensFullOptions,
    SemanticTokensLegend, SemanticTokensOptions, SemanticTokensParams, SemanticTokensResult,
    SemanticTokensServerCapabilities, ServerCapabilities, ServerInfo, TextDocumentPositionParams,
    TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit, Uri, WorkspaceEdit,
    notification::{
        DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument,
        Notification as NotificationKind, PublishDiagnostics,
    },
    request::{
        CodeLensRequest, Completion, GotoDefinition, HoverRequest, References, Rename,
        Request as RequestKind, SemanticTokensFullRequest,
    },
};
use serde_json::{Value, from_value, to_value};

use self::{
    index::{Index, OfferKind, Role, Symbol},
    text::{Encoding, Lines},
};
use crate::{
    check::check,
    error::Error,
    lexer::{is_name, scan},
    parser::parse,
};

const NAME: &str = "math";
/// The name of the function a program starts in.
const MAIN: &str = "main";
/// The command of the lens on `main`. An editor that knows it runs the
/// file, with `math run`, the address of the file is its 1 argument.
const RUN_COMMAND: &str = "math.run";
/// The roles in the order the legend numbers them.
const ROLES: [Role; 8] = [
    Role::Keyword,
    Role::Number,
    Role::Type,
    Role::Function,
    Role::Parameter,
    Role::Comment,
    Role::Variable,
    Role::Field,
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
        Role::Keyword => SemanticTokenType::KEYWORD,
        Role::Number => SemanticTokenType::NUMBER,
        Role::Type => SemanticTokenType::TYPE,
        Role::Function => SemanticTokenType::FUNCTION,
        Role::Parameter => SemanticTokenType::PARAMETER,
        Role::Comment => SemanticTokenType::COMMENT,
        Role::Variable => SemanticTokenType::VARIABLE,
        Role::Field => SemanticTokenType::PROPERTY,
    }
}

/// An open file with what a request needs of it.
struct View<'a> {
    text: &'a str,
    lines: Lines<'a>,
    index: Index,
}

struct Server {
    encoding: Encoding,
    /// The text of every open file, as the editor has it.
    docs: HashMap<Uri, String>,
}

impl Server {
    fn capabilities(&self) -> ServerCapabilities {
        let tokens = SemanticTokensOptions {
            legend: SemanticTokensLegend {
                token_types: ROLES.map(token_type).to_vec(),
                token_modifiers: Vec::new(),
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
            method => Response::new_err(
                request.id.clone(),
                ErrorCode::MethodNotFound as i32,
                format!("math does not answer {method}"),
            ),
        }
    }

    fn view(&self, uri: &Uri) -> Option<View<'_>> {
        let text = self.docs.get(uri)?;
        let scan = scan(text);
        Some(View {
            text,
            lines: Lines::new(text, self.encoding),
            index: Index::new(&scan.tokens, &scan.comments),
        })
    }

    /// The symbol under the cursor of a request, with its file.
    fn symbol_at(&self, place: &TextDocumentPositionParams) -> Option<(View<'_>, Symbol)> {
        let view = self.view(&place.text_document.uri)?;
        let byte = view.lines.byte(place.position);
        let symbol = view.index.name_at(byte)?.symbol.clone();
        Some((view, symbol))
    }

    /// The first mistake the compiler finds in the text of a file.
    fn problems(&self, uri: Uri, version: Option<i32>) -> PublishDiagnosticsParams {
        let found = self
            .docs
            .get(&uri)
            .and_then(|text| self.problem(text))
            .into_iter()
            .collect();
        PublishDiagnosticsParams::new(uri, found, version)
    }

    fn problem(&self, text: &str) -> Option<Diagnostic> {
        let scan = scan(text);
        let error = match scan.error {
            Some(error) => error,
            None => parse(scan.tokens.clone())
                .and_then(|program| check(&program))
                .err()?,
        };
        let lines = Lines::new(text, self.encoding);
        let bytes = match error.pos() {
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
            // A mistake of the whole program, like a missing `main`, shows
            // on the first line.
            None => 0..text.find('\n').unwrap_or(text.len()),
        };
        Some(Diagnostic {
            range: lines.range(&bytes),
            severity: Some(DiagnosticSeverity::ERROR),
            source: Some(NAME.to_string()),
            message: error.message().to_string(),
            ..Diagnostic::default()
        })
    }

    fn tokens(&self, params: &SemanticTokensParams) -> Option<SemanticTokensResult> {
        let view = self.view(&params.text_document.uri)?;
        let mut data = Vec::with_capacity(view.index.marks.len());
        let mut last = Position::new(0, 0);
        for (bytes, role) in &view.index.marks {
            let range = view.lines.range(bytes);
            let (start, end) = (range.start, range.end);
            let number = ROLES.iter().position(|known| known == role)?;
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
                token_modifiers_bitset: 0,
            });
            last = start;
        }
        Some(SemanticTokensResult::Tokens(SemanticTokens {
            result_id: None,
            data,
        }))
    }

    fn definition(&self, params: &GotoDefinitionParams) -> Option<GotoDefinitionResponse> {
        let place = &params.text_document_position_params;
        let (view, symbol) = self.symbol_at(place)?;
        let bytes = view.index.definition(&symbol)?;
        Some(GotoDefinitionResponse::Scalar(Location::new(
            place.text_document.uri.clone(),
            view.lines.range(&bytes),
        )))
    }

    fn hover(&self, params: &HoverParams) -> Option<Hover> {
        let (view, symbol) = self.symbol_at(&params.text_document_position_params)?;
        let code = view.index.describe(&symbol, view.text)?;
        let mut value = format!("```{NAME}\n{code}\n```");
        // A built in type has no source to show, a sentence says what it is.
        if let Some(about) = Index::about(&symbol) {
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
            .index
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

    fn rename(&self, params: &RenameParams) -> Result<Option<WorkspaceEdit>, String> {
        let new_name = &params.new_name;
        if !is_name(new_name) {
            return Err(format!("`{new_name}` is not a name Math can use"));
        }
        let place = &params.text_document_position;
        let Some((view, symbol)) = self.symbol_at(place) else {
            return Ok(None);
        };
        if view.index.definition(&symbol).is_none() {
            return Err("only a name this file defines can be renamed".to_string());
        }
        let edits = view
            .index
            .uses(&symbol)
            .iter()
            .map(|bytes| TextEdit::new(view.lines.range(bytes), new_name.clone()))
            .collect();
        let uri = place.text_document.uri.clone();
        Ok(Some(WorkspaceEdit::new(HashMap::from([(uri, edits)]))))
    }
}
