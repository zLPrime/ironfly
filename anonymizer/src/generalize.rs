//! `"$this>=0 and $this<20": "20"`: the comparisons with an integer that `generalize` can make.

pub struct Case {
    /// All must hold.
    conditions: Vec<(Operator, i32)>,
    pub result: i32,
}

type Operator = fn(&i32, &i32) -> bool;

// `>=` before `>`, as it also starts with it.
const OPERATORS: [(&str, Operator); 4] = [
    (">=", i32::ge),
    ("<=", i32::le),
    (">", i32::gt),
    ("<", i32::lt),
];

impl Case {
    /// `None` if it isn't supported.
    pub fn new(conditions: &str, result: i32) -> Option<Case> {
        let conditions = conditions.split(" and ").map(condition);
        let conditions = conditions.collect::<Option<_>>()?;
        Some(Case { conditions, result })
    }

    pub fn holds(&self, value: i32) -> bool {
        let mut conditions = self.conditions.iter();
        conditions.all(|(holds, limit)| holds(&value, limit))
    }
}

fn condition(text: &str) -> Option<(Operator, i32)> {
    let text = text.trim().strip_prefix("$this")?.trim();
    let mut found = OPERATORS.iter();
    let (rest, operator) = found.find_map(|(sign, o)| Some((text.strip_prefix(sign)?, *o)))?;
    Some((operator, rest.trim().parse().ok()?))
}
