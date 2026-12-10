//! Abstract syntax for rule programs.

/// A term in an atom or comparison.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Term {
    Var(String),
    Wild,
    Int(u64),
    Str(String),
}

/// `rel(t1, ..., tn)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atom {
    pub rel: String,
    pub args: Vec<Term>,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CmpOp {
    pub fn eval(self, a: u64, b: u64) -> bool {
        match self {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Lt => a < b,
            CmpOp::Le => a <= b,
            CmpOp::Gt => a > b,
            CmpOp::Ge => a >= b,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            CmpOp::Eq => "=",
            CmpOp::Ne => "!=",
            CmpOp::Lt => "<",
            CmpOp::Le => "<=",
            CmpOp::Gt => ">",
            CmpOp::Ge => ">=",
        }
    }
}

/// One element of a rule body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Pos(Atom),
    Neg(Atom),
    Cmp(Term, CmpOp, Term),
    /// `N = count : { body }` and friends. Parsed so programs can be written
    /// against the planned syntax; evaluation is pending (FM-801).
    Agg(Aggregate),
}

/// Aggregate literal, e.g. `N = count : { uses(T, _) }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    pub result: String,
    pub func: AggFunc,
    pub over: Option<String>,
    pub body: Vec<Atom>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggFunc {
    Count,
    Sum,
    Min,
    Max,
}

/// `head :- body.` A rule with an empty body and a ground head is a fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub head: Atom,
    pub body: Vec<Literal>,
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColType {
    U64,
    Sym,
}

/// `.decl name(col: type, ...)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub name: String,
    pub cols: Vec<(String, ColType)>,
    pub line: usize,
}

/// A parsed program, before checking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    pub decls: Vec<Decl>,
    pub inputs: Vec<(String, usize)>,
    pub outputs: Vec<(String, usize)>,
    pub rules: Vec<Rule>,
    pub facts: Vec<Atom>,
}
