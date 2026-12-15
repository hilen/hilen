use std::{collections::HashSet, ops::Range};

use crate::error::Pos;

/// The function that ends the program, so a call of it leaves its block.
const EXIT: &str = "exit";

/// The name of the type of a real number.
pub const REAL: &str = "R";
/// The name of the type of `true` and `false`.
pub const BOOL: &str = "Bool";
/// The name of the type of a text.
pub const TEXT: &str = "Text";
/// The name of what a function gives that gives no value, like the
/// `Void` of `fn main() -> Void`.
pub const VOID: &str = "Void";
/// The method that writes a struct, for `print` and a text with values in
/// braces.
pub const TEXT_METHOD: &str = "text";
/// The methods that write a value of the struct that defines them, like
/// the `json` that `std/json.math` writes a struct with. A child does not
/// take them from its parent and can have its own.
pub const OWN_ONLY: [&str; 2] = [TEXT_METHOD, "json"];
/// The struct of the standard library that a number like `4i` is.
pub const COMPLEX: &str = "C";
/// A text that C keeps. The call copies it and frees nothing.
pub const CTEXT: &str = "CText";
/// The word of the line of an `import C` block that names what frees its
/// texts, like `sqlite3_free frees Text`.
pub const FREES: &str = "frees";
/// The name of the parameter of a function that takes 1 value. Its head
/// has only the type, like `double R { 2 * a }`. A function written in
/// place takes its first value by this name too.
pub const PARAM: &str = "a";
/// The name a function written in place takes its second value by, like
/// the `b` of `a < b`.
pub const SECOND: &str = "b";
/// The type that stands for any type. A struct or a function that names
/// it is a template, and no struct can have the name. A head that declares
/// its type names in `< >` gives `T` no meaning of its own.
pub const ANY: &str = "T";
/// The type names of the class `Dictionary` of `std/dictionary.math`: the
/// type of a key and the type of a value.
pub const KEY: &str = "K";
pub const VALUE: &str = "V";
/// What a call writes in `< >` for a type its values tell, like the `_` of
/// `apply<_, Text>(xs, f)`.
pub const TOLD: &str = "_";
/// The arm of a match for every case that has no arm of its own, and the
/// name an arm gives to a value it leaves out.
pub const ANY_CASE: &str = "_";
/// The word in front of the name of a test, like `test adds { .. }`. It
/// is a word only there, so a name can still be `test`.
pub const TEST: &str = "test";
/// The built in check, like `expect(total == 4)`.
pub const EXPECT: &str = "expect";

#[derive(Default)]
pub struct Program {
    pub structs: Vec<Struct>,
    pub impls: Vec<Impl>,
    pub functions: Vec<Function>,
    pub constants: Vec<Constant>,
    /// Their functions are in `functions`.
    pub imports: Vec<Import>,
    /// The `test` blocks, each as a function with the name of the test,
    /// which takes no values.
    pub tests: Vec<Function>,
    /// The places of the values written with `&` in front, which are lent:
    /// a value of a call and a name a function made in place reads.
    pub lent: HashSet<Pos>,
}

pub struct Import {
    /// None for the C library of the system.
    pub library: Option<String>,
    /// The headers of C that declare what the block names, like
    /// `sqlite3.h`.
    pub headers: Vec<String>,
    pub pos: Pos,
    pub handles: Vec<CHandle>,
    /// None for `free`.
    pub frees: Option<Named>,
    pub whole: Range<usize>,
}

pub struct Named {
    pub name: String,
    pub pos: Pos,
}

/// A handle type of an `import C` block, like `SQLite3 = sqlite3 *`.
pub struct CHandle {
    pub name: String,
    pub pos: Pos,
    /// The type C gives it, like `sqlite3 *`.
    pub c_type: String,
}

pub struct Foreign {
    /// The place of the block in `Program::imports`.
    pub block: usize,
    /// For each parameter, whether C gives a value back through it.
    pub outs: Vec<bool>,
    /// A constant of C, like `SQLITE_TRANSIENT: Destructor`, which C reads
    /// with no call.
    pub constant: bool,
}

/// A struct, or an enum: a type whose value is 1 of its cases. An enum has
/// cases and no fields, a struct fields and no cases.
pub struct Struct {
    pub name: String,
    pub pos: Pos,
    /// The type names declared in `< >` behind the name, like the `Key`
    /// and `Value` of `Table<Key, Value>`.
    pub types: Vec<Named>,
    /// The struct behind the `:`, like the `Animal` of `Dog: Animal { .. }`.
    pub parent: Option<TypeName>,
    pub fields: Vec<Binding>,
    pub cases: Vec<Case>,
    /// The bytes of the struct in its text, from its name to its `}`.
    pub whole: Range<usize>,
    /// The line of its `}`, from 1.
    pub last_line: usize,
}

/// A case of an enum, with the types of the values it holds, like
/// `Rect(R R)`.
pub struct Case {
    pub name: String,
    pub pos: Pos,
    pub data: Vec<TypeName>,
}

/// The methods of a type: a block with its name that holds functions,
/// like `Point { length { .. } }`.
pub struct Impl {
    pub target: TypeName,
    pub methods: Vec<Function>,
    /// The functions behind `static`, which are called on the name of the
    /// type, like `Point.origin`.
    pub statics: Vec<Function>,
}

pub struct Function {
    /// A method that says what an operator does has the operator as its name,
    /// like `+`.
    pub name: String,
    pub pos: Pos,
    /// The type names declared in `< >` behind the name, like the `First`
    /// and `Second` of `zip<First, Second>(..)`.
    pub types: Vec<Named>,
    pub params: Vec<Binding>,
    /// The type behind a `->`. With none the body says what the function
    /// gives.
    pub result: Option<TypeName>,
    pub body: Body,
    /// The bytes of the head in its text: from the name to the last piece
    /// in front of the body.
    pub head: Range<usize>,
    /// The bytes of the function in its text, from its name to the end of
    /// its body.
    pub whole: Range<usize>,
    /// The type a `static` function is called on, like the `Point` of
    /// `Point.origin`. None for any other function.
    pub on_type: Option<String>,
    /// The `self` the head of a method writes, like the `mut self: Point`
    /// of `fn shift(mut self: Point, a: R)`. None where the head leaves it
    /// to the block of methods.
    pub receiver: Option<Receiver>,
}

/// The `self` in the head of a method, with its type.
pub struct Receiver {
    pub pos: Pos,
    pub ty: TypeName,
    /// `mut self`: the method changes its value.
    pub mutable: bool,
}

/// What stands behind the head of a function.
pub enum Body {
    /// The code of the function.
    Code(Block),
    /// A function of an `import C` block.
    Foreign(Foreign),
    /// A body of `..`, in the export of a library: the code is in the
    /// library file. `changes` says the body is `self = ..`, which marks a
    /// method that changes its struct.
    Hidden { changes: bool },
    /// A body of `{ import C }`, in the standard library: the code is the
    /// C function its header declares under the name of the function.
    ImportC,
}

impl Body {
    /// The code of the body, None for a function that has none here.
    pub fn code(&self) -> Option<&Block> {
        match self {
            Self::Code(block) => Some(block),
            Self::Foreign(_) | Self::Hidden { .. } | Self::ImportC => None,
        }
    }
}

/// A name outside every function with its value, like `TAU = 2 * PI`. It
/// never changes.
pub struct Constant {
    pub name: String,
    pub pos: Pos,
    pub ty: Option<TypeName>,
    pub value: Expr,
    /// The bytes of the constant in its text, from its name to the end of
    /// its value.
    pub whole: Range<usize>,
    /// The line its value ends on, from 1.
    pub last_line: usize,
}

/// A name with its type: a field of a struct or a parameter of a function.
pub struct Binding {
    pub name: String,
    pub pos: Pos,
    pub ty: TypeName,
    /// A parameter written with `mut`, which the function changes.
    pub mutable: bool,
    /// A parameter written with `&` in front of its type, which the
    /// function only reads.
    pub lent: bool,
    /// The head writes only its type, and the language names it `a`, or
    /// `b` for the new element of `[]=`.
    pub unnamed: bool,
}

/// A type as the source names it: `R`, `T` or a struct. A template struct
/// can have its types in `< >` behind it, like `Pair<R>` or
/// `Table<Text, R>`. An array or a dictionary, like `[R]`, has `list`, and
/// its name is the type as written, for a message.
#[derive(Clone)]
pub struct TypeName {
    /// The library in front of the name, like the `geo` of `geo.Point`.
    pub library: Option<String>,
    pub name: String,
    pub pos: Pos,
    /// The types in `< >`, in their order.
    pub args: Vec<TypeName>,
    pub list: Option<List>,
}

/// What an array type holds, like the `R` of `[R]`, or the keys and the
/// values of a dictionary type, like `[Ip: R]`.
#[derive(Clone)]
pub enum List {
    Array(Box<TypeName>),
    Dict(Box<TypeName>, Box<TypeName>),
    /// The type of a function, like `R -> R` or `(R, Z) -> Bool`: the
    /// types of the values it takes and the type of what it gives.
    Function(Vec<TypeName>, Box<TypeName>),
}

/// The type of a function as the source writes it, like `R -> R` or
/// `(R, Z) -> Bool`. `takes` are the types of its values as written. `one`
/// says it takes 1 value that is no function, which needs no `( )`.
pub fn function_type(takes: &[String], one: bool, gives: &str) -> String {
    if one {
        format!("{} -> {gives}", takes.join(", "))
    } else {
        format!("({}) -> {gives}", takes.join(", "))
    }
}

/// The enum of the standard library that `get` of a dictionary gives, and
/// that a type like `R?` is.
pub const OPTION: &str = "Option";

/// The enum of the standard library that a call that can fail gives. A
/// bare `Result` is the one whose `Ok` holds no value.
pub const RESULT: &str = "Result";

/// The type of a value with 1 owner in a block of its own, made by
/// `Heap.new(x)`.
pub const HEAP: &str = "Heap";

/// The type of a value that points to a heap but does not own it, and
/// what makes an empty one, `Weak()`.
pub const WEAK: &str = "Weak";

/// The long name of an array type, like `Array<R>` for `[R]`, and the type
/// its values are made on, like `Array.new(1, 2)` for `[1 2]`.
pub const ARRAY: &str = "Array";

/// The long name of a dictionary type, like `Dictionary<Text, R>` for
/// `[Text: R]`, and the type its values are made on, like
/// `Dictionary.new("a": 1)` for `["a": 1]`.
pub const DICTIONARY: &str = "Dictionary";

/// The function called on a type that makes a value of it: a heap, like
/// `Heap.new(x)`, a `Weak` to a heap, and a list, like `Array.new(1, 2)`.
pub const NEW: &str = "new";

/// The function called on a type that makes an empty value of it, like
/// `Weak.empty()` or `Array.empty()`.
pub const EMPTY: &str = "empty";

/// The word behind a type that gives its `Type`, like `Point.type`.
pub const TYPE_OF: &str = "type";

/// The method of a struct that runs when a value of it is dropped.
pub const DROP: &str = "drop";

/// The method of a value that gives a copy of it, and the code of a struct
/// that runs on each such copy.
pub const CLONE: &str = "clone";

/// The method of a `Weak` that counts its block up for a copy of it.
pub const COPY: &str = "copy";

/// The method a dictionary hashes a key with, when the type of the key
/// has its own `==`.
pub const HASH: &str = "hash";

/// The member of a `Weak` that gives its value as an optional one.
pub const GET: &str = "get";

pub struct Block {
    pub statements: Vec<Statement>,
    pub tail: Option<Box<Expr>>,
    pub end: Pos,
}

pub enum Statement {
    /// A new name with its type written, like `total: R = 0`, or with
    /// `let` in front of it, like `let total = 0` and `let total: R = 0`.
    /// With `let` and no type the value says the type.
    Declare {
        name: String,
        pos: Pos,
        ty: Option<TypeName>,
        value: Expr,
    },
    /// A value for what stands in front of the `=`. A bare name that the
    /// function does not know yet is new by it, like `total = 0`.
    Assign { target: Expr, pos: Pos, value: Expr },
    /// A value for what stands in front of the `=` that unwraps an
    /// `Option` or a `Result`, like `next = cur.next else { break }`. On
    /// `None` or an `Err` the `else` block runs, which leaves or gives the
    /// value itself. `ty` is the type of a new name when it is written,
    /// like `x: Z = .. else { 0 }`.
    Guard {
        target: Expr,
        ty: Option<TypeName>,
        pos: Pos,
        value: Expr,
        otherwise: Block,
        /// The guard has `let` in front, so its name is new.
        fresh: bool,
    },
    /// A new value for what stands in front of the operator, made from its
    /// old one: `total += 2` adds the value, and `total++` adds 1. `pos`
    /// is the place of the operator.
    Update { target: Expr, pos: Pos, value: Expr },
    /// A value in the middle of a block. Nothing takes it.
    Expr(Expr),
    /// The last value of a block with a `;` behind it, which stands at
    /// `pos`: the block does not give that value.
    Drop { value: Expr, pos: Pos },
    /// `while not done { .. }`: the block runs again and again while the
    /// condition holds.
    While { condition: Expr, body: Block },
    /// `for i = 1..n { .. }`: the block runs once for each whole step from
    /// `from` up to `to`, both ends in. The counter `name` is new by it,
    /// with its type when one is written, like `for i: Z = 1..n`.
    For {
        name: String,
        pos: Pos,
        ty: Option<TypeName>,
        from: Expr,
        to: Expr,
        body: Block,
    },
    /// `for x in xs { .. }`: the block runs once for each element of the
    /// array, in its order. The name `name` is new by it, with its type
    /// when one is written, like `for x: R in xs`.
    Each {
        name: String,
        pos: Pos,
        ty: Option<TypeName>,
        list: Expr,
        body: Block,
    },
    /// `break`, which leaves the innermost loop around it.
    Break(Pos),
    /// `continue`, which goes on with the next step of the innermost loop
    /// around it.
    Continue(Pos),
    /// `return`, which leaves the function at once, with a value when
    /// the function gives one.
    Return { value: Option<Expr>, pos: Pos },
}

impl Block {
    /// The block ends with a word that leaves it, or with `exit`, which
    /// ends the program. So it gives no value to the code around it.
    pub fn leaves(&self) -> bool {
        match (&self.tail, self.statements.last()) {
            (Some(tail), _) => tail.leaves(),
            (
                None,
                Some(Statement::Return { .. } | Statement::Break(_) | Statement::Continue(_)),
            ) => true,
            (None, Some(Statement::Expr(value) | Statement::Drop { value, .. })) => value.leaves(),
            (None, _) => false,
        }
    }
}

impl Statement {
    /// Where the statement starts.
    pub fn pos(&self) -> Pos {
        match self {
            Statement::Declare { pos, .. }
            | Statement::For { pos, .. }
            | Statement::Each { pos, .. }
            | Statement::Return { pos, .. }
            | Statement::Break(pos)
            | Statement::Continue(pos) => *pos,
            Statement::Assign { target, .. }
            | Statement::Guard { target, .. }
            | Statement::Update { target, .. } => target.pos,
            Statement::Expr(value) | Statement::Drop { value, .. } => value.pos,
            Statement::While { condition, .. } => condition.pos,
        }
    }
}

impl Expr {
    /// The value is a name or a part of one, like `xs`, `p.name` or
    /// `xs[0]`, which stays after a call that is lent it.
    pub fn named(&self) -> bool {
        match &self.kind {
            ExprKind::Variable(_) | ExprKind::SelfValue => true,
            ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => base.named(),
            _ => false,
        }
    }

    /// A call of `exit`, which ends the program, or an `if` or a match
    /// whose every way leaves.
    fn leaves(&self) -> bool {
        match &self.kind {
            ExprKind::Call { name, args, .. } => name == EXIT && args.len() == 1,
            ExprKind::If {
                then,
                otherwise: Some(otherwise),
                ..
            } => then.leaves() && otherwise.leaves(),
            ExprKind::Match { arms, .. } => {
                !arms.is_empty() && arms.iter().all(|arm| arm.body.leaves())
            }
            _ => false,
        }
    }
}

pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

pub enum ExprKind {
    /// A number with a `.` or an exponent, like `0.5`.
    Number(f64),
    /// A number of digits alone, like `42`.
    Whole(u128),
    /// A number with `i` right behind it, like `4i`.
    Imaginary(f64),
    /// A letter of 1 byte in `'`, like `'{'`, as its byte.
    Byte(u8),
    /// A text in quotes with no value in braces.
    Text(String),
    /// A text in quotes with values in braces, like `"total {sum}"`.
    Format(Vec<Piece>),
    /// `true` or `false`.
    Bool(bool),
    Variable(String),
    /// The `Type` of a type, like `Point.type`, `T.type` or
    /// `Pair<R>.type`. A type name alone is no value.
    TypeOf(TypeName),
    /// The value a method is called on, as a whole.
    SelfValue,
    Negate(Box<Expr>),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `not done`.
    Not(Box<Expr>),
    /// `a and b`, `a or b` or `a xor b`. Between 2 `Bool` values the
    /// right one of `and` and `or` is read only when the left one does
    /// not tell the answer. Between 2 whole numbers each works bit by bit.
    Logic {
        op: Logic,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `value shl by` or `value shr by`: the bits of a whole number moved
    /// up, which `up` says, or down.
    Shift {
        up: bool,
        value: Box<Expr>,
        by: Box<Expr>,
    },
    /// 1 comparison, like `a < b`, or a chain of them, like `0 <= x < 1`,
    /// which holds when each pair of neighbors holds. Each value is
    /// computed once.
    Compare {
        first: Box<Expr>,
        links: Vec<Link>,
    },
    /// A call of a function. `types` are the types of a template written
    /// in the call, like the `Point` of `from_json<Point>(text)`, with None
    /// for a `_`.
    Call {
        name: String,
        args: Vec<Expr>,
        types: Vec<Option<TypeName>>,
    },
    /// An array value, like `[3 1 4]`, or `[]` with no elements.
    Array(Vec<Expr>),
    /// A dictionary value, like `[V4: 32 V6: 128]`, or `[:]` with no keys.
    Dict(Vec<(Expr, Expr)>),
    /// An element of an array, like `xs[0]`, or the value of a key of a
    /// dictionary, like `bits[V4]`.
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Field {
        base: Box<Expr>,
        name: String,
    },
    /// A call of a method. `types` are the types of a template written in
    /// the call, like the `Point` of `reader.next<Point>()`, with None for
    /// a `_`.
    MethodCall {
        base: Box<Expr>,
        name: String,
        args: Vec<Expr>,
        types: Vec<Option<TypeName>>,
    },
    /// A struct value, like `Point { x: 3 y: 4 }`. `library` is the
    /// library in front of the name, like the `geo` of `geo.Point { .. }`.
    /// `types` are the types of a template written behind the name, like
    /// the `Z` of `Pair<Z> { first: 1 second: 2 }`.
    Literal {
        library: Option<String>,
        name: String,
        types: Vec<TypeName>,
        fields: Vec<FieldInit>,
    },
    /// A function made in place with its head written, like
    /// `fn[step](a: R) -> R { return a + step }`.
    Lambda(Box<Lambda>),
    /// A new name that a C call gives a value to, behind `let`, like the
    /// `let found: SQLite3?` of `sqlite3_open(a, let found: SQLite3?)`.
    Fresh {
        name: String,
        ty: Option<TypeName>,
    },
    /// `if a < b { .. } else { .. }`. An `else if` is an `else` whose block
    /// holds only that `if`.
    If {
        condition: Box<Expr>,
        then: Block,
        otherwise: Option<Block>,
    },
    /// A case of an enum as a value, like `Shape.Rect(3 4)`, or `V4` with
    /// no enum in front where the type is known. `args` is None with no
    /// `()`.
    Case {
        ty: Option<TypeName>,
        name: String,
        args: Option<Vec<Expr>>,
    },
    /// `expect(condition)`, with the code of the condition as the source
    /// writes it.
    Expect {
        condition: Box<Expr>,
        code: String,
    },
    /// A value with a `?` right behind it, like `read_file(path)?`. An
    /// `Err` or a `None` leaves the function with it at once, any other
    /// value gives what its `Ok` or its `Some` holds.
    Try(Box<Expr>),
    /// A value with a `!` right behind it, like `from_json(text)!`. It
    /// gives what its `Ok` or its `Some` holds, any other case stops the
    /// program.
    Unwrap(Box<Expr>),
    /// A value of an enum with an arm for each case, like
    /// `ip { V4 4 V6 6 }`. Only the arm of its case runs. `open` is the
    /// place of the `{`.
    Match {
        value: Box<Expr>,
        arms: Vec<Arm>,
        open: Pos,
    },
}

/// A function made in place with its head written. `captures` are the
/// names of the code around it that it copies, None when no `[ ]` is
/// written. `result` is None when no `->` is written.
pub struct Lambda {
    pub captures: Option<Vec<Named>>,
    pub params: Vec<Binding>,
    pub result: Option<TypeName>,
    pub body: Block,
}

/// A piece of a text with values in braces: letters, or a value.
pub enum Piece {
    Letters(String),
    Value(Expr),
}

/// 1 arm of a match: a case with names for its values, or `_` for every
/// case that has no arm, and the code that runs for it.
pub struct Arm {
    /// None for `_`.
    pub case: Option<String>,
    /// The enum written in front of the case, like the `Shape` of
    /// `Shape.Circle(r)`.
    pub owner: Option<TypeName>,
    pub pos: Pos,
    pub binds: Vec<Bind>,
    pub body: Block,
}

/// The name an arm gives to a value of its case. None for `_`, which
/// leaves the value out.
pub struct Bind {
    pub name: Option<String>,
    pub pos: Pos,
    /// The type written behind the name, like the `R` of `Circle(r: R)`.
    pub ty: Option<TypeName>,
}

pub struct FieldInit {
    pub name: String,
    pub pos: Pos,
    pub value: Expr,
}

/// 1 comparison of a chain: the operator, which stands at `pos`, and the value
/// right of it. The value left of it is the one of the link before.
pub struct Link {
    pub op: Comparison,
    pub pos: Pos,
    pub right: Expr,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Comparison {
    /// The operator as the source writes it.
    pub fn written(self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
        }
    }

    /// `==` and `!=`, which also compare 2 `Bool` values. The others
    /// compare only numbers.
    pub fn equality(self) -> bool {
        matches!(self, Self::Equal | Self::NotEqual)
    }
}

/// The word between the 2 values of `a and b` and `a or b`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Logic {
    And,
    Or,
    Xor,
}

impl Logic {
    /// The word as the source writes it.
    pub fn word(self) -> &'static str {
        match self {
            Self::And => "and",
            Self::Or => "or",
            Self::Xor => "xor",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// `%`, the rest of a division.
    Remainder,
    Power,
}

impl BinaryOp {
    pub const ALL: [Self; 6] = [
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Divide,
        Self::Remainder,
        Self::Power,
    ];

    /// The operator as the source writes it.
    pub fn written(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Power => "^",
        }
    }

    /// The operator as a word, for a name in the object file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
            Self::Divide => "div",
            Self::Remainder => "rem",
            Self::Power => "pow",
        }
    }

    /// The operator a method is named by, None for a method with a name.
    pub fn of_operator(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.written() == name)
    }
}

/// An operator a method gives its meaning to that is no `BinaryOp`: a
/// comparison the others are built from, `+=`, and the read and the write
/// of an element.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Overload {
    Equal,
    Less,
    AddAssign,
    /// `[ ]`, the read of the element at an index.
    Index,
    /// `[ ]=`, the write of the element at an index.
    IndexMut,
}

impl Overload {
    pub const ALL: [Self; 5] = [
        Self::Equal,
        Self::Less,
        Self::AddAssign,
        Self::Index,
        Self::IndexMut,
    ];

    /// The operator as the head of its method writes it.
    pub fn written(self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::Less => "<",
            Self::AddAssign => "+=",
            Self::Index => "[]",
            Self::IndexMut => "[]=",
        }
    }

    /// The name of the Rust trait method of the operator, which the C name
    /// of its method ends with.
    pub fn word(self) -> &'static str {
        match self {
            Self::Equal => "eq",
            Self::Less => "lt",
            Self::AddAssign => "add_assign",
            Self::Index => "index",
            Self::IndexMut => "index_mut",
        }
    }

    pub fn of_operator(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.written() == name)
    }
}
