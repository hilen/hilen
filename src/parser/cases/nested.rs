use crate::{
    ast::{Arm, Bind, Block, Expr, ExprKind, Statement, TypeName},
    error::{Error, Pos},
};

#[derive(Clone)]
pub(in crate::parser) enum Pattern {
    Name(Bind),
    Head {
        case: Option<String>,
        owner: Option<TypeName>,
        pos: Pos,
        binds: Vec<Pattern>,
    },
}

impl Pattern {
    fn covers(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Name(_) | Self::Head { case: None, .. }, _) => true,
            (
                Self::Head { case, binds, .. },
                Self::Head {
                    case: next,
                    binds: parts,
                    ..
                },
            ) => {
                case == next
                    && binds.len() == parts.len()
                    && binds.iter().zip(parts).all(|(a, b)| a.covers(b))
            }
            _ => false,
        }
    }

    pub(in crate::parser) fn pos(&self) -> Pos {
        match self {
            Self::Name(bind) => bind.pos,
            Self::Head { pos, .. } => *pos,
        }
    }
}

#[derive(Clone)]
pub(in crate::parser) struct Row {
    tests: Vec<(String, Pattern)>,
    body: Block,
}

impl Row {
    pub(in crate::parser) fn new(pattern: Pattern, body: Block) -> Self {
        Self {
            tests: vec![(String::new(), pattern)],
            body,
        }
    }

    fn at(&self, slot: &str) -> Option<usize> {
        self.tests.iter().position(|(name, _)| name == slot)
    }

    fn finish(mut self) -> Block {
        let mut declarations = Vec::new();
        for (slot, pattern) in self.tests {
            if let Pattern::Name(Bind {
                name: Some(name),
                pos,
                ty,
            }) = pattern
            {
                declarations.push(Statement::Declare {
                    name,
                    pos,
                    ty,
                    value: Expr {
                        kind: ExprKind::Variable(slot),
                        pos,
                    },
                });
            }
        }
        self.body.statements.splice(0..0, declarations);
        self.body
    }
}

pub(in crate::parser) fn expand(rows: Vec<Row>, text: &str) -> Result<Vec<Arm>, Error> {
    if rows.iter().all(|row| {
        matches!(&row.tests[0].1,
        Pattern::Head { binds, .. } if binds.iter().all(|p| matches!(p, Pattern::Name(_))))
    }) {
        return Ok(rows
            .into_iter()
            .map(|mut row| {
                let Pattern::Head {
                    case,
                    owner,
                    pos,
                    binds,
                } = row.tests.remove(0).1
                else {
                    unreachable!()
                };
                let binds = binds
                    .into_iter()
                    .map(|p| {
                        let Pattern::Name(bind) = p else {
                            unreachable!()
                        };
                        bind
                    })
                    .collect();
                Arm {
                    case,
                    owner,
                    pos,
                    binds,
                    body: row.body,
                }
            })
            .collect());
    }
    for (i, row) in rows.iter().enumerate() {
        let pattern = &row.tests[0].1;
        if rows[..i]
            .iter()
            .any(|prior| prior.tests[0].1.covers(pattern))
        {
            return Err(Error::at(
                pattern.pos(),
                "an earlier arm already covers this pattern",
            ));
        }
    }
    let mut prefix = "pattern_".to_string();
    while text.contains(&prefix) {
        prefix.push('_');
    }
    split(&rows, "", rows[0].tests[0].1.pos(), &prefix)
}

fn choose(mut rows: Vec<Row>, prefix: &str) -> Result<Block, Error> {
    let Some((slot, pattern)) = rows[0]
        .tests
        .iter()
        .find(|(_, p)| matches!(p, Pattern::Head { .. }))
    else {
        return Ok(rows.remove(0).finish());
    };
    let pos = pattern.pos();
    let value = Box::new(Expr {
        kind: ExprKind::Variable(slot.clone()),
        pos,
    });
    let arms = split(&rows, slot, pos, prefix)?;
    Ok(Block {
        statements: Vec::new(),
        tail: Some(Box::new(Expr {
            kind: ExprKind::Match {
                value,
                arms,
                open: pos,
            },
            pos,
        })),
        end: pos,
    })
}

// A row that ignores this slot can still match after a deeper test fails.
fn split(rows: &[Row], slot: &str, open: Pos, prefix: &str) -> Result<Vec<Arm>, Error> {
    let mut arms: Vec<Arm> = Vec::new();
    let mut defaults = Vec::new();
    for row in rows {
        let Some(Pattern::Head {
            case: Some(case),
            owner,
            pos,
            binds,
        }) = row.at(slot).map(|i| &row.tests[i].1)
        else {
            let mut other = row.clone();
            if let Some(i) = other.at(slot)
                && matches!(other.tests[i].1, Pattern::Head { case: None, .. })
            {
                other.tests.remove(i);
            }
            defaults.push(other);
            continue;
        };
        if arms.iter().any(|arm| arm.case.as_ref() == Some(case)) {
            continue;
        }
        let fields: Vec<_> = binds
            .iter()
            .enumerate()
            .map(|(i, part)| Bind {
                name: Some(format!("{prefix}{}_{}_{}", pos.line, pos.column, i)),
                pos: part.pos(),
                ty: None,
            })
            .collect();
        let mut matching = Vec::new();
        for candidate in rows {
            let mut next = candidate.clone();
            if let Some(i) = next.at(slot)
                && matches!(next.tests[i].1, Pattern::Head { .. })
            {
                let Pattern::Head {
                    case: wanted,
                    binds,
                    pos,
                    ..
                } = next.tests.remove(i).1
                else {
                    unreachable!()
                };
                if let Some(wanted) = wanted {
                    if wanted != *case {
                        continue;
                    }
                    if fields.len() != binds.len() {
                        return Err(Error::at(
                            pos,
                            format!("wrong number of values for `{case}`"),
                        ));
                    }
                    for (field, part) in fields.iter().zip(binds) {
                        next.tests.push((field.name.clone().unwrap(), part));
                    }
                }
            }
            matching.push(next);
        }
        arms.push(Arm {
            case: Some(case.clone()),
            owner: owner.clone(),
            pos: *pos,
            binds: fields,
            body: choose(matching, prefix)?,
        });
    }
    if !defaults.is_empty() {
        arms.push(Arm {
            case: None,
            owner: None,
            pos: open,
            binds: Vec::new(),
            body: choose(defaults, prefix)?,
        });
    }
    Ok(arms)
}
