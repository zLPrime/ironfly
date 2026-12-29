//! Reads a path into steps.

use crate::{
    Context, Error, Item, check_count, error, r4,
    token::{Token, Tokens},
    wrong_count,
};

/// Such as `name.given[0]`. Long paths and many operators make it longer, not deeper, so only brackets nest.
#[derive(Debug)]
pub struct Expression {
    pub start: (usize, Start),
    /// Each with where it is in the text.
    pub steps: Vec<(usize, Step)>,
}

#[derive(Debug)]
pub enum Start {
    This,
    /// The same, if it is of this type: `Patient.name`.
    Type(String),
    Value(Item<'static>),
    Constant(String),
    /// Each after what it works on: `1 + 2 * 3` is `1 2 3 * +`. So only brackets need more of the stack.
    Operators(Vec<(usize, Part)>),
}

#[derive(Debug)]
pub enum Part {
    Operand(Expression),
    /// Such as `-1`, where this is true.
    Sign(bool),
    Operator(Operator),
}

#[derive(Debug)]
pub enum Step {
    Name(String),
    Index(Expression),
    Where(Expression),
    Exists(Option<Expression>),
    Empty,
    Not,
    OfType(String),
    Extension(Expression),
    Join(Option<Expression>),
    /// The highest, where this is true, and how exact it should be.
    Boundary(bool, Option<Expression>),
    /// One of the context, with its arguments.
    Function(String, Vec<String>),
}

#[derive(Debug)]
pub enum Used {
    Constant(usize, String),
    /// With the number of its arguments.
    Function(usize, String, usize),
}

#[derive(Clone, Copy, Debug)]
pub enum Operator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
}

/// The weakest first.
const RANKS: [&[(&str, Operator)]; 6] = [
    &[("or", Operator::Or)],
    &[("and", Operator::And)],
    &[("=", Operator::Equal), ("!=", Operator::NotEqual)],
    &[
        ("<", Operator::Less),
        ("<=", Operator::LessOrEqual),
        (">", Operator::Greater),
        (">=", Operator::GreaterOrEqual),
    ],
    &[("+", Operator::Add), ("-", Operator::Subtract)],
    &[("*", Operator::Multiply), ("/", Operator::Divide)],
];

/// Those of computed values: <https://hl7.org/fhirpath/N1/#literals>. R4 has no types of these names.
const COMPUTED_TYPES: [&str; 7] = [
    "Boolean", "Integer", "String", "Decimal", "Date", "DateTime", "Time",
];

/// Those with paths as arguments, or without any.
const FUNCTIONS: [&str; 9] = [
    "where",
    "exists",
    "empty",
    "first",
    "not",
    "extension",
    "join",
    "lowBoundary",
    "highBoundary",
];

/// Names only in backticks: <https://hl7.org/fhirpath/N1/#keywords>.
const RESERVED: [&str; 8] = ["and", "or", "xor", "implies", "div", "mod", "true", "false"];

const MAX_DEPTH: usize = 100;

/// Also the constants and functions of `context` that it uses.
pub fn parse(text: &str, context: &Context) -> Result<(Expression, Vec<Used>), Error> {
    let mut tokens = Tokens::new(text);
    let (at, token) = tokens.next()?;
    let mut parser = Parser {
        tokens,
        at,
        token,
        context,
        used: Vec::new(),
        depth: 0,
    };
    let expression = parser.operators()?;
    match parser.token {
        Token::End => Ok((expression, parser.used)),
        token => Err(token.unexpected(parser.at)),
    }
}

struct Parser<'p> {
    tokens: Tokens<'p>,
    /// The next token, and where it is.
    token: Token,
    at: usize,
    context: &'p Context,
    used: Vec<Used>,
    depth: usize,
}

impl Parser<'_> {
    fn take(&mut self) -> Result<(usize, Token), Error> {
        let (at, token) = self.tokens.next()?;
        Ok((
            std::mem::replace(&mut self.at, at),
            std::mem::replace(&mut self.token, token),
        ))
    }

    /// Whether the next token is this symbol, or a name such as `and`.
    fn is(&self, text: &str) -> bool {
        match &self.token {
            Token::Symbol(symbol) => *symbol == text,
            Token::Name(name) => name == text,
            _ => false,
        }
    }

    fn expect(&mut self, symbol: &str) -> Result<(), Error> {
        match self.is(symbol) {
            true => self.take().map(|_| ()),
            false => Err(self.token.unexpected(self.at)),
        }
    }

    /// Operands with operators between them, or only one.
    fn operators(&mut self) -> Result<Expression, Error> {
        let start = self.at;
        let mut parts = Vec::new();
        // Those that wait for a stronger one after them, each with its rank. The last is the strongest.
        let mut waiting: Vec<(usize, usize, Operator)> = Vec::new();
        loop {
            self.signed(&mut parts)?;
            let next = self.operator();
            let is_done = |rank| next.is_none_or(|(next, _)| rank >= next);
            while let Some((_, at, operator)) = waiting.pop_if(|(rank, ..)| is_done(*rank)) {
                parts.push((at, Part::Operator(operator)));
            }
            let Some((rank, operator)) = next else { break };
            let (at, _) = self.take()?;
            waiting.push((rank, at, operator));
        }
        Ok(match parts.pop() {
            Some((_, Part::Operand(only))) if parts.is_empty() => only,
            last => {
                parts.extend(last);
                Expression {
                    start: (start, Start::Operators(parts)),
                    steps: Vec::new(),
                }
            }
        })
    }

    /// The next token's rank, if it is an operator.
    fn operator(&self) -> Option<(usize, Operator)> {
        let mut ranks = RANKS.iter().enumerate();
        ranks.find_map(|(rank, operators)| {
            let found = operators.iter().find(|(text, _)| self.is(text));
            found.map(|(_, operator)| (rank, *operator))
        })
    }

    /// Adds a path, and its sign if it has any.
    fn signed(&mut self, parts: &mut Vec<(usize, Part)>) -> Result<(), Error> {
        let sign_at = self.at;
        let mut sign = None;
        while self.is("+") || self.is("-") {
            sign = Some(sign.unwrap_or(false) != self.is("-"));
            self.take()?;
        }
        // It is too large without its sign.
        if sign == Some(true) && matches!(&self.token, Token::Number(n) if n == "2147483648") {
            self.take()?;
            let smallest = value(sign_at, Item::Integer(i32::MIN));
            parts.push((sign_at, Part::Operand(smallest)));
            return Ok(());
        }
        parts.push((self.at, Part::Operand(self.path()?)));
        parts.extend(sign.map(|is_negative| (sign_at, Part::Sign(is_negative))));
        Ok(())
    }

    fn path(&mut self) -> Result<Expression, Error> {
        let mut path = self.first()?;
        while self.is(".") || self.is("[") {
            path.steps.push(self.next_step()?);
        }
        Ok(path)
    }

    /// Up to the first `.` or `[`.
    fn first(&mut self) -> Result<Expression, Error> {
        let (at, token) = self.take()?;
        Ok(match token {
            Token::Symbol("(") => {
                let inside = self.nested(at)?;
                self.expect(")")?;
                inside
            }
            token => match self.start(at, &token)? {
                Some(start) => Expression {
                    start: (at, start),
                    steps: Vec::new(),
                },
                None => Expression {
                    start: (at, Start::This),
                    steps: vec![(at, self.step(at, token)?)],
                },
            },
        })
    }

    /// `.given` or `[0]`.
    fn next_step(&mut self) -> Result<(usize, Step), Error> {
        let (bracket, symbol) = self.take()?;
        if symbol == Token::Symbol("[") {
            let index = self.index(bracket)?;
            return self.expect("]").map(|()| (bracket, Step::Index(index)));
        }
        let (at, token) = self.take()?;
        self.step(at, token).map(|step| (at, step))
    }

    /// What a path starts with, or `None` if that is a step. Apart from `first`, which so needs less of the stack.
    fn start(&mut self, at: usize, token: &Token) -> Result<Option<Start>, Error> {
        Ok(Some(match token {
            Token::This => Start::This,
            Token::Text(text) => Start::Value(text.clone().into()),
            Token::Number(number) => Start::Value(literal(at, number)?),
            Token::Symbol("%") => match self.take()? {
                (_, Token::Name(name) | Token::Quoted(name) | Token::Text(name)) => {
                    self.context.constant_at(at, &name)?;
                    self.used.push(Used::Constant(at, name.clone()));
                    Start::Constant(name)
                }
                (at, token) => return Err(token.unexpected(at)),
            },
            Token::Name(name) if name == "true" || name == "false" => {
                Start::Value((name == "true").into())
            }
            Token::Name(name) | Token::Quoted(name)
                if name.starts_with(char::is_uppercase) && !self.is("(") =>
            {
                if r4::is_abstract(name).is_none() {
                    return Err(error(at, format!("R4 has no type {name}")));
                }
                Start::Type(name.clone())
            }
            _ => return Ok(None),
        }))
    }

    /// What is in the brackets that start at `at`.
    fn nested(&mut self, at: usize) -> Result<Expression, Error> {
        if self.depth == MAX_DEPTH {
            return Err(error(at, format!("over {MAX_DEPTH} brackets deep")));
        }
        self.depth += 1;
        let inside = self.operators();
        self.depth -= 1;
        inside
    }

    fn index(&mut self, bracket: usize) -> Result<Expression, Error> {
        match &self.token {
            Token::Number(number) if number.contains('.') => {
                Err(error(self.at, format!("{number} can't be an index")))
            }
            _ => self.nested(bracket),
        }
    }

    /// The name or function that starts with `token`.
    fn step(&mut self, at: usize, token: Token) -> Result<Step, Error> {
        let name = match token {
            Token::Name(name) if RESERVED.contains(&name.as_str()) => {
                return Err(error(at, format!("{name} needs backticks to be a name")));
            }
            Token::Name(name) | Token::Quoted(name) => name,
            token => return Err(token.unexpected(at)),
        };
        match self.is("(") {
            true => self.function(at, name),
            false if r4::has_element(&name) => Ok(Step::Name(name)),
            false => Err(error(at, format!("R4 has no element {name}"))),
        }
    }

    fn function(&mut self, at: usize, name: String) -> Result<Step, Error> {
        if name == "ofType" || self.context.function_at(at, &name).is_ok() {
            return self.function_of_names(at, name);
        }
        if !FUNCTIONS.contains(&name.as_str()) {
            return Err(error(at, format!("{name} isn't supported")));
        }
        let arguments = self.arguments(Self::nested)?;
        built_in(at, &name, arguments)
    }

    /// One of the context, or `ofType`. Their arguments are types and texts, which don't nest.
    fn function_of_names(&mut self, at: usize, name: String) -> Result<Step, Error> {
        if let Ok((allowed, _)) = self.context.function_at(at, &name) {
            let arguments = self.arguments(|parser, _| match &parser.token {
                Token::Text(text) => {
                    let text = text.clone();
                    parser.take().map(|_| text)
                }
                _ => parser.type_name(),
            })?;
            let count = arguments.len();
            check_count(allowed, at, &name, count)?;
            self.used.push(Used::Function(at, name.clone(), count));
            return Ok(Step::Function(name, arguments));
        }
        let mut types = self.arguments(|parser, _| parser.type_specifier())?;
        let count = types.len();
        match (types.pop(), count) {
            (Some(name), 1) => Ok(Step::OfType(name)),
            _ => Err(wrong_count(at, &name, count)),
        }
    }

    /// Everything in the brackets, where `read` reads one argument. It gets the place of the bracket.
    fn arguments<T>(
        &mut self,
        read: impl Fn(&mut Self, usize) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let (bracket, _) = self.take()?;
        let mut arguments = Vec::new();
        while !self.is(")") {
            if !arguments.is_empty() {
                self.expect(",")?;
            }
            arguments.push(read(self, bracket)?);
        }
        self.take()?;
        Ok(arguments)
    }

    /// `code`, `FHIR.code`, `String` or `System.String`. R4's come first: <https://hl7.org/fhirpath/N1/#models>.
    fn type_specifier(&mut self) -> Result<String, Error> {
        let (at, name) = self.identifier()?;
        let is_computed = |name: &str| COMPUTED_TYPES.contains(&name);
        if !self.is(".") {
            return match is_computed(&name) {
                true => Ok(name),
                false => check_type(at, name),
            };
        }
        self.take()?;
        let (type_at, type_name) = self.identifier()?;
        match name.as_str() {
            "FHIR" => check_type(type_at, type_name),
            "System" if is_computed(&type_name) => Ok(type_name),
            _ => Err(error(at, format!("{name}.{type_name} isn't supported"))),
        }
    }

    fn type_name(&mut self) -> Result<String, Error> {
        self.identifier()
            .and_then(|(at, name)| check_type(at, name))
    }

    fn identifier(&mut self) -> Result<(usize, String), Error> {
        match self.take()? {
            (at, Token::Name(name) | Token::Quoted(name)) => Ok((at, name)),
            (at, _) => Err(error(at, "not a type, such as HumanName")),
        }
    }
}

fn built_in(at: usize, name: &str, mut arguments: Vec<Expression>) -> Result<Step, Error> {
    let count = arguments.len();
    match (name, arguments.pop(), count) {
        ("where", Some(criteria), 1) => Ok(Step::Where(criteria)),
        ("exists", criteria, 0 | 1) => Ok(Step::Exists(criteria)),
        ("empty", None, _) => Ok(Step::Empty),
        ("first", None, _) => Ok(Step::Index(value(at, Item::Integer(0)))),
        ("not", None, _) => Ok(Step::Not),
        ("extension", Some(url), 1) => Ok(Step::Extension(url)),
        ("join", separator, 0 | 1) => Ok(Step::Join(separator)),
        ("lowBoundary" | "highBoundary", precision, 0 | 1) => {
            Ok(Step::Boundary(name == "highBoundary", precision))
        }
        _ => Err(wrong_count(at, name, count)),
    }
}

fn check_type(at: usize, name: String) -> Result<String, Error> {
    match r4::is_abstract(&name) {
        Some(false) => Ok(name),
        Some(true) => Err(error(at, format!("{name} is abstract"))),
        None => Err(error(at, format!("R4 has no type {name}"))),
    }
}

/// `1` is an integer, `1.0` a decimal.
fn literal(at: usize, number: &str) -> Result<Item<'static>, Error> {
    if !number.contains('.') {
        let too_large = |_| format!("{number} is too large for an integer, but {number}.0 works");
        let integer = number.parse().map_err(too_large);
        return integer.map(Item::Integer).map_err(|why| error(at, why));
    }
    // R4 has no `00.5`.
    let digits = number.trim_start_matches('0');
    let zero = if digits.starts_with('.') { "0" } else { "" };
    Ok(Item::Decimal(format!("{zero}{digits}")))
}

fn value(at: usize, item: Item<'static>) -> Expression {
    let start = (at, Start::Value(item));
    let steps = Vec::new();
    Expression { start, steps }
}
