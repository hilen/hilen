//! The heads of functions: what each takes and gives, with the type names
//! it can use.

use super::{
    EPRINT, PRINT, RECEIVER, REFUSE, Signature, Tables, not_small,
    template::{CopyOf, Generics, Grows, Pattern, Template, Told},
};
use crate::{
    ast::{
        self, ANY, ARRAY, BinaryOp, Body, DICTIONARY, EXPECT, HEAP, Overload, TEXT, TypeName, WEAK,
    },
    cdecl::{CType, declaration},
    error::{Error, Pos},
    library::{shared_method, shared_type},
    names::is_small_case,
    number::c_word_of,
    typed::Type,
};

impl<'a> Tables<'a> {
    /// What the head of a function says, with a type name where the head
    /// has one. `owner` is the type of a method, and `outer` the type names
    /// of its struct.
    pub(super) fn template(
        &self,
        function: &'a ast::Function,
        owner: Option<Pattern>,
        outer: Generics<'a>,
    ) -> Result<Template<'a>, Error> {
        let name = function.name.as_str();
        if [PRINT, EPRINT, EXPECT, REFUSE].contains(&name) {
            return Err(Error::at(
                function.pos,
                format!("`{}` is built in and cannot be defined", function.name),
            ));
        }
        let foreign = matches!(function.body, Body::Foreign(_));
        let mut generics = Generics {
            grows: Grows::Head,
            ..outer
        };
        self.declare(&function.types, &mut generics)?;
        let mut pattern = |ty: &TypeName| {
            if foreign {
                self.foreign_pattern(ty, &mut generics)
            } else {
                self.pattern(ty, &mut generics)
            }
        };
        let mut params = Vec::with_capacity(function.params.len());
        for (at, param) in function.params.iter().enumerate() {
            if !is_small_case(&param.name) {
                return Err(not_small("parameter", &param.name, param.pos));
            }
            let before = &function.params[..at];
            if before.iter().any(|known| known.name == param.name) {
                return Err(Error::at(
                    param.pos,
                    format!("parameter `{}` is used twice", param.name),
                ));
            }
            params.push(pattern(&param.ty)?);
        }
        let written = match &function.result {
            Some(ty) => Some(pattern(ty)?),
            None => None,
        };
        // A call writes the type of a `T` in `< >` when no head around
        // declares type names.
        if !generics.declared {
            generics.given = generics.find(ANY).into_iter().collect();
        }
        let found = Template {
            source: function,
            generics: generics.fixed(),
            owner,
            params,
            written,
        };
        Ok(found)
    }

    /// The head of a function with every type of it. `copy` says which
    /// copy of a template it is, None for a function that is no template.
    pub(super) fn signature(
        &mut self,
        found: &Template<'a>,
        copy: Option<CopyOf>,
    ) -> Result<Signature<'a>, Error> {
        let source = found.source;
        let told = copy.map_or_else(Told::default, |copy| {
            self.told(&found.generics.names, copy.of)
        });
        let pos = copy.map_or(source.pos, |copy| copy.asked);
        let owner = match &found.owner {
            Some(owner) => Some(self.make(owner, &told, pos)?),
            None => None,
        };
        let mut params = Vec::with_capacity(found.params.len());
        for pattern in &found.params {
            params.push(self.make(pattern, &told, pos)?);
        }
        let written = match &found.written {
            Some(written) => Some(self.make(written, &told, pos)?),
            None => None,
        };
        let mut takes = Vec::new();
        let mut mutates = Vec::new();
        let mut import_c = None;
        let (unread, changes) = match source.body {
            Body::Code(_) => (Type::Unknown, None),
            // A head with no body writes what it gives, so one with
            // nothing written gives no value.
            Body::Foreign(_) => (Type::Unit, None),
            Body::Hidden {
                changes,
                takes: ref names,
                mutates: ref changed,
            } => {
                for name in changed {
                    let Some(at) = source.params.iter().position(|p| p.name == *name) else {
                        return Err(Error::at(source.pos, format!("unknown parameter `{name}`")));
                    };
                    mutates.push(at);
                }
                for name in names {
                    if name == "self" && owner.is_some() {
                        takes.push(RECEIVER);
                    } else if let Some(at) = source.params.iter().position(|p| p.name == *name) {
                        takes.push(at);
                    } else {
                        return Err(Error::at(source.pos, format!("unknown parameter `{name}`")));
                    }
                }
                (Type::Unit, changes.then_some(source.pos))
            }
            Body::ImportC => {
                let class = owner.map(|owner| self.c_class(owner));
                let symbol = c_symbol(source, class);
                let facts = c_facts(&symbol, owner.is_some(), params.len(), source)?;
                if let Some(Type::Array(at)) = owner {
                    self.c_needs(&symbol, self.element(at), source, pos)?;
                }
                takes = facts.takes;
                import_c = Some(symbol);
                (Type::Unit, facts.changes.then_some(source.pos))
            }
        };
        Ok(Signature {
            name: &source.name,
            owner,
            changes,
            params,
            takes,
            mutates,
            projection: None,
            result: written.unwrap_or(unread),
            written,
            copy,
            test: false,
            known: None,
            import_c,
        })
    }
}

/// What a C declaration says a function does with its values.
struct CFacts {
    /// The method changes its `self`.
    changes: bool,
    /// The parameters it takes, by their places behind the `self`.
    takes: Vec<usize>,
}

/// The C types the compiler gives a C function on its own: the table of a
/// list type, and what it makes from the element type.
const ADDED: [&str; 3] = ["hilen_type", "hilen_key_same", "hilen_key_less"];

/// The facts of the C function `symbol`, which a function of the standard
/// library with a body of `{ import C }` calls.
fn c_facts(
    symbol: &str,
    method: bool,
    params: usize,
    source: &ast::Function,
) -> Result<CFacts, Error> {
    if shared_method(symbol) {
        return Ok(CFacts {
            changes: false,
            takes: Vec::new(),
        });
    }
    let Some(decl) = declaration(symbol) else {
        return Err(Error::at(
            source.pos,
            format!("the standard library has no C function `{symbol}`"),
        ));
    };
    let mut written = Vec::new();
    let mut at = 0;
    while at < decl.params.len() {
        let ty = &decl.params[at].ty;
        at += 1;
        if ADDED.contains(&ty.name.as_str()) {
            continue;
        }
        // A function value comes as the function the compiler makes for
        // it and the value itself.
        if matches!(ty.name.as_str(), "hilen_less" | "hilen_predicate") {
            at += 1;
        }
        written.push(ty);
    }
    if written.len() != params + usize::from(method) {
        return Err(Error::at(
            source.pos,
            format!(
                "`{symbol}` of C takes {} values, but `{}` takes {}",
                written.len(),
                source.name,
                params + usize::from(method)
            ),
        ));
    }
    if symbol == "Heap_take" {
        return Ok(CFacts {
            changes: false,
            takes: vec![RECEIVER],
        });
    }
    let owned = |ty: &CType| ty.pointers > 0 && !ty.constant && ty.name != "char";
    let (changes, rest) = if method {
        (owned(written[0]), &written[1..])
    } else {
        (false, &written[..])
    };
    let takes = rest
        .iter()
        .enumerate()
        .filter(|(_, ty)| {
            owned(ty) && !matches!(ty.name.as_str(), "hilen_less" | "hilen_predicate")
        })
        .map(|(at, _)| at)
        .collect();
    Ok(CFacts { changes, takes })
}

/// The C name of a function with a body of `{ import C }`: the class of a
/// method, a `_` and its name, where an operator has the name of its Rust
/// trait method, and `hilen_` in front of a function of no class. A
/// `static` function has the class of its type.
fn c_symbol(source: &ast::Function, class: Option<String>) -> String {
    let name = match BinaryOp::of_operator(&source.name) {
        Some(BinaryOp::Add) => "add",
        Some(BinaryOp::Subtract) if source.params.is_empty() => "neg",
        Some(BinaryOp::Subtract) => "sub",
        Some(BinaryOp::Multiply) => "mul",
        Some(BinaryOp::Divide) => "div",
        Some(BinaryOp::Remainder) => "rem",
        Some(BinaryOp::Power) => "pow",
        None => match Overload::of_operator(&source.name) {
            Some(op) => op.word(),
            None => source.name.as_str(),
        },
    };
    match class.or_else(|| source.on_type.clone()) {
        Some(class) => format!("{class}_{name}"),
        None => format!("hilen_{name}"),
    }
}

impl Tables<'_> {
    /// The class of the type of a method, as its C names it.
    fn c_class(&self, owner: Type) -> String {
        match owner {
            Type::Struct(at) if shared_type(&self.structs[at].name) => {
                self.structs[at].name.clone()
            }
            Type::Text => TEXT.to_string(),
            Type::Array(_) => ARRAY.to_string(),
            Type::Dict(_) => DICTIONARY.to_string(),
            Type::Heap(_) => HEAP.to_string(),
            Type::Weak(_) => WEAK.to_string(),
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Bool => {
                c_word_of(owner).unwrap_or_default()
            }
            ty => self.type_name(ty),
        }
    }

    /// Refuses an element type that the C function `symbol` cannot have:
    /// the compiler gives `hilen_key_same` the `==` of 2 elements, and
    /// `hilen_key_less` their `<`.
    fn c_needs(
        &self,
        symbol: &str,
        element: Type,
        source: &ast::Function,
        pos: Pos,
    ) -> Result<(), Error> {
        let Some(decl) = declaration(symbol) else {
            return Ok(());
        };
        // A try of a template has types that are not known yet.
        if !self.settled(element) {
            return Ok(());
        }
        let name = &source.name;
        for param in &decl.params {
            match param.ty.name.as_str() {
                "hilen_key_same"
                    if self.holds_list(element) && !self.has_overload(Overload::Equal, element) =>
                {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{name}` compares the elements, and an element that holds an array, a dictionary or a function cannot be compared"
                        ),
                    ));
                }
                "hilen_key_less"
                    if !element.is_number()
                        && element != Type::Text
                        && !self.has_overload(Overload::Less, element) =>
                {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{name}` puts in order numbers, texts and values whose type has its own `<`, but this is a `[{}]`. Say the order with `sorted_by`, like `xs.sorted_by(a.size < b.size)`",
                            self.type_name(element)
                        ),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The class of the type of a template method, as its C names it.
    fn pattern_class(&self, owner: &Pattern) -> Option<String> {
        Some(match owner {
            Pattern::Text => TEXT.to_string(),
            Pattern::Array(_) => ARRAY.to_string(),
            Pattern::Dict(..) => DICTIONARY.to_string(),
            Pattern::Heap(_) => HEAP.to_string(),
            Pattern::Weak(_) => WEAK.to_string(),
            Pattern::Struct(index) => self.type_name(Type::Struct(*index)),
            Pattern::Of(template, _) => self.struct_templates[*template].source.name.clone(),
            _ => return None,
        })
    }

    /// The parameters of a template with a body of `{ import C }` that its C
    /// function only reads, by their places behind the `self`. None of a
    /// template with another body.
    pub(super) fn lent_to_c(&self, found: &Template) -> Result<Vec<usize>, Error> {
        let source = found.source;
        if !matches!(source.body, Body::ImportC) {
            return Ok(Vec::new());
        }
        let class = found
            .owner
            .as_ref()
            .and_then(|owner| self.pattern_class(owner));
        let symbol = c_symbol(source, class);
        let method = found.owner.is_some();
        let facts = c_facts(&symbol, method, found.params.len(), source)?;
        Ok((0..found.params.len())
            .filter(|at| !facts.takes.contains(at))
            .collect())
    }
}
