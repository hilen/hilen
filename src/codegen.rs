mod arrays;
mod blocks;
mod closure;
mod define;
mod flow;
mod foreign;
mod heap;
mod inline;
mod invoke;
mod kept;
mod keys;
mod known;
mod number;
mod parts;
mod place;
mod print;
mod random;
mod system;
mod text;
mod time;
mod walk;

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use cranelift::{
    codegen::{CodegenError, ir, print_errors::pretty_verifier_error},
    prelude::{
        AbiParam, Configurable, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder,
        Signature, Value, Variable, settings,
    },
};
use cranelift_module::{DataId, FuncId, Linkage, Module, ModuleError, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use self::{
    arrays::{ArrayCalls, Lesses},
    blocks::BlockCalls,
    closure::{ClosureCalls, Drops},
    flow::Loop,
    foreign::ForeignIds,
    heap::{Arg, Heap, Helpers, import},
    inline::callees_first,
    keys::KeyHelpers,
    number::NumberCalls,
    parts::ir,
    print::Writers,
    random::RandomCalls,
    system::SystemCalls,
    text::TextCalls,
    time::TimeCalls,
};
pub use self::{
    foreign::CLinks,
    kept::{ENDING as KEPT_ENDING, Kept},
};
use crate::{
    ast::Comparison,
    error::Error,
    layout::{Kind, Layout, layout},
    typed::{Block, Builtin, Expr, ExprKind, Function, Program, Statement, TextOp, Type},
};

/// What the code generator made of a build.
pub struct Compiled {
    /// The object file.
    pub object: Vec<u8>,
    /// Which functions are small enough to be taken into their callers, by
    /// their places in the program. A library ships the body of each of
    /// them.
    pub small: Vec<bool>,
    /// The build compiled a function and kept its code. A build that
    /// found the code of every function kept compiled none.
    pub stored: bool,
    pub links: CLinks,
}

/// The object file of a build. `library` says a library is built: its
/// functions get symbols the programs that use it can call. `kept` is
/// where the code of each function is kept for the next build.
pub fn compile(program: &Program, library: bool, kept: Option<&Kept>) -> Result<Compiled, Error> {
    compile_watched(program, library, kept, |_, _| {})
}

/// Compiles a program and shows `watch` each function as it goes into the
/// object file, with the calls of small functions already replaced by their
/// bodies.
fn compile_watched(
    program: &Program,
    library: bool,
    kept: Option<&Kept>,
    watch: impl FnMut(&Function, &ir::Function),
) -> Result<Compiled, Error> {
    let mut module = new_module()?;
    let real = [Kind::F64];
    let pow = declare(&mut module, POW, Linkage::Import, &[Kind::F64; 2], &real)?;
    let print_real = declare(&mut module, PRINT_REAL, Linkage::Import, &real, &[])?;
    let write_real = declare(&mut module, WRITE_REAL, Linkage::Import, &real, &[])?;
    let mut runtime = vec![
        (POW, pow),
        (PRINT_REAL, print_real),
        (WRITE_REAL, write_real),
    ];
    let write_text = import(&mut module, &mut runtime, WRITE_TEXT, &[Arg::Address], &[])?;
    let heap = Heap::declare(&mut module, &mut runtime)?;
    let blocks = BlockCalls::declare(&mut module, &mut runtime)?;
    let text = TextCalls::declare(&mut module, &mut runtime)?;
    let number = NumberCalls::declare(&mut module, &mut runtime)?;
    let closures = ClosureCalls::declare(&mut module, &mut runtime)?;
    let arrays = ArrayCalls::declare(&mut module, &mut runtime)?;
    let random = RandomCalls::declare(&mut module, &mut runtime)?;
    let time = TimeCalls::declare(&mut module, &mut runtime)?;
    let system = SystemCalls::declare(&mut module, &mut runtime)?;
    let needed = callees_first(program);
    let mut reached = vec![false; program.functions.len()];
    for index in &needed {
        reached[*index] = true;
    }
    let mut functions = Vec::with_capacity(program.functions.len());
    for (function, reached) in program.functions.iter().zip(&reached) {
        // A C function has a signature of C, and a function that is made
        // only on use and is not used is no part of the object file.
        if function.foreign.is_some() || (function.on_use && !reached) {
            functions.push(None);
            continue;
        }
        let (params, results) = shape(program, function);
        let linkage = if function.ready {
            Linkage::Import
        } else if library && function.shared {
            Linkage::Export
        } else {
            Linkage::Local
        };
        let id = declare(&mut module, &function.symbol, linkage, &params, &results)?;
        functions.push(Some(id));
    }
    let (foreign, links) = foreign::declare(&mut module, program, &needed)?;
    let named = functions
        .iter()
        .zip(&program.functions)
        .filter_map(|(id, function)| Some((function.symbol.as_str(), (*id)?)));
    let c_named = foreign
        .functions
        .iter()
        .map(|(index, id)| (program.functions[*index].symbol.as_str(), *id))
        .chain(
            foreign
                .frees
                .iter()
                .map(|(symbol, id)| (symbol.as_str(), *id)),
        );
    let ids: HashMap<String, FuncId> = named
        .chain(c_named)
        .chain(runtime)
        .map(|(symbol, id)| (symbol.to_string(), id))
        .collect();
    let symbols = ids
        .iter()
        .map(|(symbol, id)| (id.as_u32(), symbol.clone()))
        .collect();
    let mut generator = Generator {
        module,
        program,
        functions,
        foreign,
        pow,
        print_real,
        write_real,
        write_text,
        texts: HashMap::new(),
        text_of: HashMap::new(),
        ids,
        symbols,
        kept,
        stored: false,
        heap,
        blocks,
        text,
        number,
        closures,
        arrays,
        random,
        time,
        system,
        helpers: Helpers::new(),
        keys: KeyHelpers::new(),
        drops: Drops::new(),
        lesses: Lesses::new(),
        writers: Writers::new(),
        tables: HashMap::new(),
        layouts: RefCell::new(HashMap::new()),
        fault: None,
    };
    let mut builder_context = FunctionBuilderContext::new();
    let small = generator.define_all(&mut builder_context, watch)?;
    generator.define_writers(&mut builder_context)?;
    generator.define_helpers(&mut builder_context)?;
    generator.define_key_helpers(&mut builder_context)?;
    generator.define_drops(&mut builder_context)?;
    generator.define_lesses(&mut builder_context)?;
    if let Some(main) = program.main {
        generator.define_entry(main, &mut builder_context)?;
    } else if let Some(tests) = &program.tests {
        generator.define_tests_entry(tests, &mut builder_context)?;
    }
    if let Some(fault) = generator.fault.take() {
        return Err(fault);
    }
    let stored = generator.stored;
    let object = generator.module.finish().emit().map_err(Error::backend)?;
    Ok(Compiled {
        object,
        small,
        stored,
        links,
    })
}

/// The functions every program can call that are no Math code: the power
/// of the C library, and the runtime that prints.
pub const POW: &str = "pow";
const PRINT_REAL: &str = "math_rt_print_real";
const WRITE_REAL: &str = "math_rt_write_real";
const WRITE_TEXT: &str = "math_rt_write_text";

fn new_module() -> Result<ObjectModule, Error> {
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").map_err(Error::backend)?;
    flags.set("is_pic", "true").map_err(Error::backend)?;
    // A struct goes back to its caller as 1 part per number. Without this
    // setting cranelift refuses a function that gives back more parts
    // than the registers hold, 2 of them on x86-64.
    flags
        .set("enable_multi_ret_implicit_sret", "true")
        .map_err(Error::backend)?;
    let isa = cranelift_native::builder()
        .map_err(Error::backend)?
        .finish(settings::Flags::new(flags))
        .map_err(Error::backend)?;
    let builder =
        ObjectBuilder::new(isa, "math", default_libcall_names()).map_err(Error::backend)?;
    Ok(ObjectModule::new(builder))
}

/// The kinds of the parts a function takes and the ones it gives back.
fn shape(program: &Program, function: &Function) -> (Vec<Kind>, Vec<Kind>) {
    let kinds = |ty: &Type| -> Vec<Kind> {
        layout(&program.structs, *ty)
            .parts
            .iter()
            .map(|part| part.kind)
            .collect()
    };
    let params = function.locals[..function.params]
        .iter()
        .flat_map(kinds)
        .collect();
    let mut results = if function.changing {
        function.locals.first().map(kinds).unwrap_or_default()
    } else {
        Vec::new()
    };
    results.extend(kinds(&function.result));
    (params, results)
}

/// The signature of a function that takes and gives parts of these kinds.
fn kinds_signature(module: &ObjectModule, params: &[Kind], results: &[Kind]) -> Signature {
    let mut signature = module.make_signature();
    let param = |kind: &Kind| AbiParam::new(ir(*kind));
    signature.params.extend(params.iter().map(param));
    signature.returns.extend(results.iter().map(param));
    signature
}

fn declare(
    module: &mut ObjectModule,
    symbol: &str,
    linkage: Linkage,
    params: &[Kind],
    results: &[Kind],
) -> Result<FuncId, Error> {
    let signature = kinds_signature(module, params, results);
    module
        .declare_function(symbol, linkage, &signature)
        .map_err(Error::backend)
}

fn float_code(op: Comparison) -> FloatCC {
    match op {
        Comparison::Equal => FloatCC::Equal,
        Comparison::NotEqual => FloatCC::NotEqual,
        Comparison::Less => FloatCC::LessThan,
        Comparison::LessEqual => FloatCC::LessThanOrEqual,
        Comparison::Greater => FloatCC::GreaterThan,
        Comparison::GreaterEqual => FloatCC::GreaterThanOrEqual,
    }
}

/// The error of a function the module refused. A verifier error is a
/// fault of the code generator, so it comes with the code it found wrong.
fn refused_code(error: ModuleError, code: &ir::Function) -> Error {
    match error {
        ModuleError::Compilation(error) => wrong_code(error, code),
        other => Error::backend(other),
    }
}

/// `refused_code` for a pass over the code of a function.
fn wrong_code(error: CodegenError, code: &ir::Function) -> Error {
    match error {
        CodegenError::Verifier(errors) => Error::new(pretty_verifier_error(code, None, errors)),
        other => Error::backend(other),
    }
}

fn refused() -> Error {
    Error::new("the code generator met code that the checker should have refused")
}

/// The function that is being built: its instructions, and a variable for
/// each part of each of its locals. A variable and not a fixed value, so
/// a local that 1 block of an `if` changes is read right after the `if`.
struct Frame<'a> {
    builder: FunctionBuilder<'a>,
    locals: Vec<Vec<Variable>>,
    /// The loops around the code that is being built, the innermost last.
    loops: Vec<Loop>,
    /// The values that are computed and wait for the code that uses
    /// them, like the first value of a call while the second one is
    /// computed. A way out of the function in between drops them.
    waiting: Vec<(Type, Vec<Value>)>,
    /// What a way out of the function has to know of it. None for a
    /// helper, which has no such way.
    exit: Option<Exit>,
    /// The blocks of the heaps that a loop or a call works inside now. A
    /// way out of the function frees them for a change again.
    holds: Vec<Value>,
}

/// What a `return` has to know of its function.
#[derive(Clone)]
struct Exit {
    /// The type of each local, the parameters first.
    locals: Vec<Type>,
    /// Whether the function drops the local of each place when it leaves.
    owned: Vec<bool>,
    /// Whether the local of each place reads a value where it stays, so
    /// nothing drops what it holds.
    lent: Vec<bool>,
    /// The method gives its changed struct back in front of its result.
    changing: bool,
    result: Type,
}

impl Frame<'_> {
    /// A frame for code that never leaves its function early.
    fn plain(builder: FunctionBuilder<'_>) -> Frame<'_> {
        Frame {
            builder,
            locals: Vec::new(),
            loops: Vec::new(),
            waiting: Vec::new(),
            exit: None,
            holds: Vec::new(),
        }
    }

    fn read(&mut self, variables: &[Variable]) -> Vec<Value> {
        variables
            .iter()
            .map(|variable| self.builder.use_var(*variable))
            .collect()
    }

    fn write(&mut self, variables: &[Variable], values: &[Value]) {
        for (variable, value) in variables.iter().zip(values) {
            self.builder.def_var(*variable, *value);
        }
    }
}

struct Generator<'a> {
    module: ObjectModule,
    program: &'a Program,
    /// The functions of the program in its own order. None for a C
    /// function and for one that is no part of the object file.
    functions: Vec<Option<FuncId>>,
    foreign: ForeignIds,
    pow: FuncId,
    print_real: FuncId,
    write_real: FuncId,
    write_text: FuncId,
    /// The pieces of text the object file holds, each of them once.
    texts: HashMap<String, DataId>,
    /// Each piece of text by the number the module gave it.
    text_of: HashMap<u32, String>,
    /// Every function the object file can name, by its symbol.
    ids: HashMap<String, FuncId>,
    /// The symbol of each of them, by the number the module gave it.
    symbols: HashMap<u32, String>,
    /// Where the code of each function is kept for the next build.
    kept: Option<&'a Kept<'a>>,
    /// The build compiled a function and kept its code.
    stored: bool,
    /// The functions of the runtime for arrays and dictionaries.
    heap: Heap,
    /// The functions of the runtime for heaps.
    blocks: BlockCalls,
    /// The functions of the runtime for texts and files.
    text: TextCalls,
    /// The functions of the runtime for numbers.
    number: NumberCalls,
    /// The functions of the runtime for function values.
    closures: ClosureCalls,
    /// The functions of the runtime for the methods of an array.
    arrays: ArrayCalls,
    /// The functions of the runtime for numbers of chance.
    random: RandomCalls,
    /// The functions of the runtime for time.
    time: TimeCalls,
    /// The functions of the runtime for the system, stderr and tests.
    system: SystemCalls,
    /// The functions that count the lists and texts inside 1 element of a
    /// list.
    helpers: Helpers,
    /// The functions that hash and compare the keys that hold a text.
    keys: KeyHelpers,
    /// The functions that drop the copies a function value holds.
    drops: Drops,
    /// The functions the runtime asks while it sorts by a function of the
    /// program.
    lesses: Lesses,
    /// The functions that write a struct which holds itself.
    writers: Writers,
    /// The table of each list type by the types of its keys and values,
    /// which the runtime takes in each call.
    tables: HashMap<(Option<Type>, Type), DataId>,
    /// Where the parts of a value of each type lie.
    layouts: RefCell<HashMap<Type, Rc<Layout>>>,
    /// The first fault of code that cannot give it back, like the walk
    /// that drops a value. The build fails with it.
    fault: Option<Error>,
}

impl Generator<'_> {
    /// Runs the statements of a block and gives the parts of its value.
    fn block(&mut self, block: &Block, frame: &mut Frame) -> Result<Vec<Value>, Error> {
        for statement in &block.steps {
            match statement {
                // A local that reads a value where it stays gets it with
                // no copy.
                Statement::Set { place, value } if Self::lent_local(place, frame) => {
                    let (values, _) = self.operand(value, frame)?;
                    self.set(place, &values, frame)?;
                }
                Statement::Set { place, value } => {
                    let values = self.value(value, frame)?;
                    self.set(place, &values, frame)?;
                }
                Statement::Run(expr) => {
                    let values = self.value(expr, frame)?;
                    self.release(expr.ty, &values, frame);
                }
                Statement::Each {
                    element,
                    list,
                    body,
                } => self.each(*element, list, body, frame)?,
                Statement::While { condition, body } => self.repeat(condition, body, frame)?,
                Statement::Unrolled(bodies) => self.unrolled(bodies, frame)?,
                Statement::For {
                    counter,
                    from,
                    to,
                    body,
                } => self.count(*counter, (from, to), body, frame)?,
                Statement::Break(drops) => {
                    self.drop_locals(drops, frame);
                    self.leave(true, frame)?;
                }
                Statement::Continue(drops) => {
                    self.drop_locals(drops, frame);
                    self.leave(false, frame)?;
                }
                Statement::Return(value, drops) => {
                    let values = match value {
                        Some(value) => self.value(value, frame)?,
                        None => Vec::new(),
                    };
                    self.drop_locals(drops, frame);
                    self.leave_function(values, frame)?;
                    // The code behind a `return` never runs. It goes into
                    // a block that no jump leads to.
                    let dead = frame.builder.create_block();
                    frame.builder.switch_to_block(dead);
                    frame.builder.seal_block(dead);
                }
                Statement::Bail {
                    held,
                    option,
                    stops,
                    drops,
                } => self.bail(*held, (*option, *stops), drops, frame)?,
            }
        }
        let values = match &block.tail {
            Some(tail) => self.value(tail, frame)?,
            None => Vec::new(),
        };
        self.drop_locals(&block.drops, frame);
        Ok(values)
    }

    /// Drops the locals `drops` the code leaves, in their order. Each one
    /// holds nothing after it, so nothing drops it again.
    fn drop_locals(&mut self, drops: &[usize], frame: &mut Frame) {
        for &at in drops {
            let Some(ty) = frame.exit.as_ref().map(|exit| exit.locals[at]) else {
                return;
            };
            if !self.counted(ty) {
                continue;
            }
            let variables = frame.locals[at].clone();
            let values = frame.read(&variables);
            self.release(ty, &values, frame);
            let zeros = self.zeros(ty, frame);
            frame.write(&variables, &zeros);
        }
    }

    /// The parts of a value. A call that gives no value has none. A value
    /// that holds a list is a copy of its own, which the caller drops or
    /// gives to a place.
    fn value(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Vec<Value>, Error> {
        Ok(match &expr.kind {
            ExprKind::Number(number) => self.real_value(*number, expr.ty, frame),
            ExprKind::Closure {
                symbol,
                captures,
                lent,
            } => self.closure(symbol, captures, lent, frame)?,
            ExprKind::CallValue { function, args } => self.call_value(function, args, frame)?,
            ExprKind::Whole(bits) => Self::whole_value(*bits, expr.ty, frame),
            ExprKind::Convert(inner) => {
                let values = self.value(inner, frame)?;
                self.convert(inner.ty, expr.ty, &values, frame)?
            }
            ExprKind::Cloned(inner) => self.value(inner, frame)?,
            ExprKind::MovedOut { local, part, place } => {
                // The part leaves zeros where it stood, so the drop of the
                // rest does not reach it.
                let values = match place {
                    Some(place) => {
                        let spot = self.reach(place, false, frame)?;
                        let values = self.read_spot(&spot, frame);
                        let zeros = self.zeros(part.ty, frame);
                        self.write_spot(&spot, &zeros, frame);
                        values
                    }
                    None => self.value(part, frame)?,
                };
                let local_type = frame
                    .exit
                    .as_ref()
                    .map(|exit| exit.locals[*local])
                    .ok_or_else(refused)?;
                let variables = frame.locals[*local].clone();
                let held = frame.read(&variables);
                self.release(local_type, &held, frame);
                let zeros = self.zeros(local_type, frame);
                frame.write(&variables, &zeros);
                values
            }
            ExprKind::Bits { op, left, right } => {
                let first = self.value(left, frame)?;
                let second = self.value(right, frame)?;
                self.bit_sign(*op, expr.ty, &first, (&second, right.ty), frame)?
            }
            ExprKind::Flip(inner) => {
                let values = self.value(inner, frame)?;
                Self::flipped(expr.ty, &values, frame)?
            }
            ExprKind::Local(_) => {
                let values = self.borrowed(expr, frame)?.ok_or_else(refused)?;
                self.cloned(expr.ty, &values, frame)
            }
            ExprKind::Heap(op) => self.heap_op(op, expr, frame)?,
            ExprKind::Part { base, reals } => match self.borrowed(expr, frame)? {
                Some(values) => self.cloned(expr.ty, &values, frame),
                None => {
                    let whole = self.value(base, frame)?;
                    let part = whole[reals.clone()].to_vec();
                    if self.counted(base.ty) {
                        let part = self.cloned(expr.ty, &part, frame);
                        self.release(base.ty, &whole, frame);
                        part
                    } else {
                        part
                    }
                }
            },
            ExprKind::Negate(inner) => {
                let values = self.value(inner, frame)?;
                self.negated(expr.ty, &values, frame)?
            }
            ExprKind::Binary { op, left, right } => {
                let left = self.value(left, frame)?;
                let right = self.value(right, frame)?;
                self.arithmetic(*op, expr.ty, &left, &right, frame)?
            }
            ExprKind::Literal(fields) => {
                let mut parts = Vec::with_capacity(fields.len());
                let waiting = frame.waiting.len();
                for (start, field) in fields {
                    let values = self.value(field, frame)?;
                    self.wait(field.ty, &values, frame);
                    parts.push((*start, values));
                }
                frame.waiting.truncate(waiting);
                // The fields ran in the order of the source, and the struct
                // holds them in its own order.
                parts.sort_by_key(|(start, _)| *start);
                parts.into_iter().flat_map(|(_, values)| values).collect()
            }
            ExprKind::Variant { case, values } => {
                let mut data = Vec::new();
                let waiting = frame.waiting.len();
                for value in values {
                    let computed = self.value(value, frame)?;
                    self.wait(value.ty, &computed, frame);
                    data.extend(computed);
                }
                frame.waiting.truncate(waiting);
                self.variant(expr.ty, *case, &data, frame)
            }
            ExprKind::CaseOf(value) => {
                let (values, owned) = self.operand(value, frame)?;
                let case = self.case_of(value.ty, &values, frame);
                self.done_with(value.ty, &values, owned, frame);
                vec![case]
            }
            ExprKind::Call {
                function,
                args,
                changed,
            } => self.invoke(*function, args, changed.as_ref(), frame)?,
            ExprKind::Foreign {
                function,
                args,
                outs,
            } => self.foreign_call(*function, args, outs, frame)?,
            ExprKind::Print(inner, out) => {
                let (values, owned) = self.operand(inner, frame)?;
                self.begin_out(*out, frame);
                self.print(inner.ty, &values, frame)?;
                self.end_out(*out, frame);
                self.done_with(inner.ty, &values, owned, frame);
                Vec::new()
            }
            ExprKind::PrintText(text, out) => {
                self.begin_out(*out, frame);
                self.print_text(text, frame)?;
                self.end_out(*out, frame);
                Vec::new()
            }
            ExprKind::Expect { condition, message } => {
                self.expect(condition, message, frame)?;
                Vec::new()
            }
            ExprKind::Unwrap {
                value,
                option,
                message,
            } => self.unwrap(value, *option, message, expr.ty, frame)?,
            ExprKind::Text(text) => self.text_value(text, frame)?,
            ExprKind::Format(pieces) => self.format(pieces, frame)?,
            ExprKind::Block(block) => self.block(block, frame)?,
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => self.branch(condition, then, otherwise, expr.ty, frame)?,
            ExprKind::Compare { .. } | ExprKind::Not(_) | ExprKind::Logic { .. } => {
                self.boolean(expr, frame)?
            }
            ExprKind::Array(elements) => self.array(elements, expr.ty, frame)?,
            ExprKind::Dict(entries) => self.dict(entries, expr.ty, frame)?,
            ExprKind::Element { base, index } => self.item(base, index, expr.ty, frame)?,
            ExprKind::Value { base, key } => self.item(base, key, expr.ty, frame)?,
            ExprKind::Builtin {
                op: Builtin::Text(TextOp::Append),
                args,
                changed: Some(place),
            } => self.text_append(args, place, frame)?,
            ExprKind::Builtin {
                op: Builtin::Text(op),
                args,
                ..
            } => self.text_builtin(*op, args, expr.ty, frame)?,
            ExprKind::Builtin {
                op: Builtin::File(op),
                args,
                ..
            } => self.file_call(*op, args, expr.ty, frame)?,
            ExprKind::Builtin {
                op: Builtin::Array(op),
                args,
                changed,
            } => self.array_builtin(*op, args, changed.as_ref(), expr.ty, frame)?,
            ExprKind::Builtin {
                op: Builtin::Random | Builtin::Seed,
                args,
                ..
            } => self.chance(args, frame)?,
            ExprKind::Builtin {
                op: Builtin::Time(op),
                args,
                ..
            } => self.time_call(*op, args, frame)?,
            ExprKind::Builtin {
                op: Builtin::System(op),
                args,
                ..
            } => self.system_call(*op, args, expr.ty, frame)?,
            ExprKind::Builtin { op, args, changed } => {
                self.builtin(*op, args, changed.as_ref(), expr.ty, frame)?
            }
            ExprKind::Known(known) => {
                let constant = self.constant(known, expr.ty)?;
                self.value(&constant, frame)?
            }
        })
    }

    /// Leaves the function with the parts of what it gives. The values
    /// that wait and every local the function owns are dropped first, as
    /// at the end of the body.
    fn leave_function(&mut self, values: Vec<Value>, frame: &mut Frame) -> Result<(), Error> {
        let Some(exit) = frame.exit.clone() else {
            return Err(refused());
        };
        let mut results = Vec::new();
        if exit.changing
            && let Some(changed) = frame.locals.first().cloned()
        {
            results = frame.read(&changed);
        }
        results.extend(values);
        for (ty, waiting) in frame.waiting.clone() {
            self.release(ty, &waiting, frame);
        }
        for block in frame.holds.clone() {
            self.busy(block, -1, frame);
        }
        for (at, (ty, owned)) in exit.locals.iter().zip(&exit.owned).enumerate() {
            if *owned && self.counted(*ty) {
                let variables = frame.locals[at].clone();
                let held = frame.read(&variables);
                self.release(*ty, &held, frame);
            }
        }
        frame.builder.ins().return_(&results);
        Ok(())
    }

    /// The `?` behind a value that the local `held` keeps. A value that
    /// is not the first case of its enum leaves the function: with the
    /// `Err` of a `Result` and its reason, or with `None`, and drops the
    /// locals `drops` first. In `main`, which `stops` says, the program
    /// tells the reason and ends.
    fn bail(
        &mut self,
        held: usize,
        (option, stops): (bool, bool),
        drops: &[usize],
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let variables = frame.locals[held].clone();
        let row = frame.read(&variables);
        let (Some(exit), Some(held_type)) = (
            frame.exit.clone(),
            frame.exit.as_ref().map(|exit| exit.locals[held]),
        ) else {
            return Err(refused());
        };
        let fine = self.first_case(held_type, &row, frame);
        let out = frame.builder.create_block();
        let on = frame.builder.create_block();
        frame.builder.ins().brif(fine, on, &[], out, &[]);
        frame.builder.switch_to_block(out);
        frame.builder.seal_block(out);
        // The reason of an `Err` is the text its second case holds.
        let reason = (!option)
            .then(|| self.case_data(held_type, 1, &row).first().copied())
            .flatten();
        if stops {
            let Some(reason) = reason else {
                return Err(refused());
            };
            self.fail_with(reason, frame);
        } else {
            // `Err` and `None` are the second case of their enums. The
            // reason moves out of the local, which holds zeros then.
            let data: Vec<Value> = reason.into_iter().collect();
            let zeros = self.zeros(held_type, frame);
            frame.write(&variables, &zeros);
            let values = self.variant(exit.result, 1, &data, frame);
            self.drop_locals(drops, frame);
            self.leave_function(values, frame)?;
        }
        frame.builder.switch_to_block(on);
        frame.builder.seal_block(on);
        Ok(())
    }

    /// The value of a result, or None after its fault is kept for the end
    /// of the build.
    fn noted<T>(&mut self, result: Result<T, Error>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(fault) => {
                self.fault.get_or_insert(fault);
                None
            }
        }
    }

    fn real(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Value, Error> {
        self.value(expr, frame)?
            .first()
            .copied()
            .ok_or_else(refused)
    }

    fn call(&mut self, id: FuncId, args: &[Value], frame: &mut Frame) -> Vec<Value> {
        let callee = self.module.declare_func_in_func(id, frame.builder.func);
        let call = frame.builder.ins().call(callee, args);
        frame.builder.inst_results(call).to_vec()
    }
}

#[cfg(test)]
mod tests;
