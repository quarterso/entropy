//! Text that a question compares with a number. The engine turns the number into text and compares letter by letter, so 9 is
//! more than 50 and 100 is less. PostgreSQL refuses such a question, and so does this: [`by_size`] finds what is asked by size
//! that way, and [`uses`] where the letters of a column decide an answer, whichever way they came there. Whether a text is the same as
//! a number is answered, and said.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use datafusion::arrow::datatypes::DataType;
use datafusion::common::tree_node::{Transformed, TreeNode, TreeNodeRecursion};
use datafusion::common::{Column, DFSchema, JoinType, ScalarValue, TableReference};
use datafusion::execution::SessionState;
use datafusion::logical_expr::utils::grouping_set_to_exprlist;
use datafusion::logical_expr::{Distinct, Expr, ExprSchemable, LogicalPlan, Operator, TryCast};

/// Whether cells of this type are text. A column of categories is text that is kept once for each category.
fn letters(t: &DataType) -> bool {
    match t {
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => true,
        DataType::Dictionary(_, v) => letters(v),
        _ => false,
    }
}

/// The same, also for a list of texts.
fn holds_letters(t: &DataType) -> bool {
    match t {
        DataType::List(f) | DataType::LargeList(f) | DataType::FixedSizeList(f, _) | DataType::ListView(f) | DataType::LargeListView(f) => holds_letters(f.data_type()),
        t => letters(t),
    }
}

/// The two ways in which a question is looked at: as it was written, and after the engine has made one type of what stands together.
/// "select 0 as amps union all select amps from a" is a column of numbers in the first, and one of text in the second. So that a cast of
/// the engine is told from one that the person wrote, those of the person are TRY_CAST in both.
pub fn looks(plan: LogicalPlan, state: &SessionState) -> Vec<LogicalPlan> {
    let mine = |x: Expr| Ok(match x {
        Expr::Cast(c) => Transformed::yes(Expr::TryCast(TryCast::new(c.expr, c.data_type))),
        x => Transformed::no(x),
    });
    // What cannot be marked is looked at as it is: then every cast is taken for one of the engine, and more is refused.
    let first = plan.clone().transform_up_with_subqueries(|node| node.map_expressions(|e| e.transform_up(mine))).map_or(plan, |t| t.data);
    // A question that the engine refuses here is refused when it is asked, too.
    let second = state.analyzer().execute_and_check(first.clone(), state.config_options(), |_, _| {}).ok();
    std::iter::once(first).chain(second).collect()
}

/// The type of a value before the engine made text of it.
fn kind(x: &Expr, schema: &DFSchema) -> Option<DataType> {
    match x {
        Expr::Cast(c) if letters(&c.data_type) => kind(&c.expr, schema),
        x => x.get_type(schema).ok(),
    }
}

/// Which of the two is the text, when the other one is a number.
fn text<'a>(a: &'a Expr, b: &'a Expr, schema: &DFSchema) -> Option<&'a Expr> {
    match (kind(a, schema)?, kind(b, schema)?) {
        (x, y) if letters(&x) && y.is_numeric() => Some(a),
        (x, y) if x.is_numeric() && letters(&y) => Some(b),
        _ => None,
    }
}

fn order(op: Operator) -> bool {
    matches!(op, Operator::Eq | Operator::NotEq | Operator::Lt | Operator::LtEq | Operator::Gt | Operator::GtEq | Operator::IsDistinctFrom | Operator::IsNotDistinctFrom)
}

fn size(op: Operator) -> bool {
    matches!(op, Operator::Lt | Operator::LtEq | Operator::Gt | Operator::GtEq)
}

/// The name of a column as it is written in SQL.
pub fn written(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit());
    if plain { name.into() } else { format!("\"{}\"", name.replace('"', "\"\"")) }
}

/// The text of a question that is compared with a number, each once: the name of the column, when it is one, and how to write it
/// in SQL. `looks` are those of [`looks`].
pub fn compared(looks: &[LogicalPlan]) -> Vec<(Option<String>, String)> {
    found_in(looks, false)
}

/// Of those, the ones that are asked by size, where the answer by letters is wrong and not only narrow.
pub fn by_size(looks: &[LogicalPlan]) -> Vec<(Option<String>, String)> {
    found_in(looks, true)
}

fn found_in(looks: &[LogicalPlan], only_size: bool) -> Vec<(Option<String>, String)> {
    let mut out: Vec<(Option<String>, String)> = vec![];
    for plan in looks {
        // The engine writes a longer expression in another way the second time, and it is not said twice.
        let first = out.is_empty();
        for one in found(plan, only_size) {
            if !out.contains(&one) && (first || one.0.is_some()) {
                out.push(one);
            }
        }
    }
    out
}

fn found(plan: &LogicalPlan, only_size: bool) -> Vec<(Option<String>, String)> {
    let mut out: Vec<(Option<String>, String)> = vec![];
    let mut found = |x: &Expr| {
        let mut x = x;
        while let Expr::Cast(c) = x {
            x = &c.expr;
        }
        let one = match x {
            Expr::Column(c) => (Some(c.name.clone()), written(&c.name)),
            Expr::Literal(ScalarValue::Utf8(Some(s)) | ScalarValue::LargeUtf8(Some(s)) | ScalarValue::Utf8View(Some(s)), _) => (None, format!("'{}'", s.replace('\'', "''"))),
            x => (None, x.human_display().to_string()),
        };
        if !out.contains(&one) {
            out.push(one);
        }
    };
    // A part that cannot be looked at is one that the engine itself will refuse.
    let _ = plan.apply_with_subqueries(|node| {
        let schema = under(node);
        if let (LogicalPlan::Join(j), false) = (node, only_size) {
            j.on.iter().filter_map(|(a, b)| text(a, b, &schema)).for_each(&mut found);
        }
        node.apply_expressions(|e| {
            e.apply(|x| {
                match x {
                    Expr::BinaryExpr(b) if if only_size { size(b.op) } else { order(b.op) } => text(&b.left, &b.right, &schema).into_iter().for_each(&mut found),
                    Expr::Between(b) => [&b.low, &b.high].into_iter().filter_map(|y| text(&b.expr, y, &schema)).for_each(&mut found),
                    Expr::InList(l) if !only_size => l.list.iter().filter_map(|y| text(&l.expr, y, &schema)).for_each(&mut found),
                    // "rev in (select rev from old)" does too, for each number of the other table.
                    Expr::InSubquery(s) if !only_size => {
                        let inner = s.subquery.subquery.schema();
                        let numbers = inner.field(0).data_type().is_numeric();
                        match kind(&s.expr, &schema) {
                            Some(t) if letters(&t) && numbers => found(&s.expr),
                            Some(t) if t.is_numeric() && letters(inner.field(0).data_type()) => found(&Expr::Column(Column::from(inner.qualified_field(0)))),
                            _ => {}
                        }
                    }
                    // "case amps when 100 then" asks whether amps is the same as 100.
                    Expr::Case(c) if !only_size => {
                        if let Some(of) = &c.expr {
                            c.when_then_expr.iter().filter_map(|(y, _)| text(of, y, &schema)).for_each(&mut found);
                        }
                    }
                    _ => {}
                }
                Ok(TreeNodeRecursion::Continue)
            })
        })
    });
    out
}

/// The columns that the expressions of a node are written in.
fn under(node: &LogicalPlan) -> DFSchema {
    let mut schema = DFSchema::empty();
    node.inputs().iter().for_each(|i| schema.merge(i.schema()));
    schema
}

/// The names of the tables that a question reads.
pub fn tables(plan: &LogicalPlan) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let _ = plan.apply_with_subqueries(|node| {
        if let LogicalPlan::TableScan(t) = node {
            out.insert(t.table_name.table().to_string());
        }
        Ok(TreeNodeRecursion::Continue)
    });
    out
}

/// What the text of an expression comes from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// A column of a table that the question reads. `as_is`: its cells were not joined with other text, as `concat` and `lpad` do.
    Cells { table: TableReference, column: String, kind: Kind, as_is: bool },
    /// A text or a number that stands in the question.
    Word(String),
}

/// What is in the cells of a column, as far as it can hold numbers that stand as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Text, or numbers that the engine may make text of.
    Plain,
    /// Lists of texts.
    List,
    /// A struct, a date and all else. Its cells are not looked at.
    Other,
}

impl Kind {
    fn of(t: &DataType) -> Kind {
        match t {
            DataType::List(f) | DataType::LargeList(f) | DataType::FixedSizeList(f, _) if letters(f.data_type()) => Kind::List,
            t if letters(t) || t.is_numeric() => Kind::Plain,
            _ => Kind::Other,
        }
    }
}

type Sources = BTreeSet<Source>;

/// What the letters of a text decide in an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Whether it is more or less than another text.
    Size,
    /// Whether it is the same as a number.
    Same,
    /// Its place among the others: a sort, the smallest or the largest.
    Order,
    /// Whether it is the same as another text. Only [`held`] looks for these.
    Text,
}

/// One place where letters decide.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub how: How,
    pub of: Sources,
}

/// Every place where letters decide an answer. A column that is only shown, counted or looked for is not among them, nor is one that the
/// person cast: that is their word, for numbers or for letters.
pub fn uses(looks: &[LogicalPlan]) -> Vec<Use> {
    walked(looks, false)
}

/// Every place where two texts have to be the same (=, IN, a join, INTERSECT and EXCEPT), as the columns that stand on both sides of it. A cast to
/// text that the person wrote is looked through here: cast(2.0 as varchar) is 2.0, and not 2.
pub fn held(looks: &[LogicalPlan]) -> Vec<BTreeSet<Source>> {
    walked(looks, true).into_iter().filter(|u| u.how == How::Text).map(|u| u.of).collect()
}

fn walked(looks: &[LogicalPlan], texts: bool) -> Vec<Use> {
    let mut walk = Walk { texts, ..Walk::default() };
    for plan in looks {
        walk.node(plan, None);
    }
    // The second look finds most of the first again, at times with one more source. What holds for all sources holds for a part of them.
    let all = walk.uses.clone();
    walk.uses.retain(|u| !all.iter().any(|v| v.how == u.how && v.of.len() > u.of.len() && u.of.is_subset(&v.of)));
    walk.uses
}

/// The columns of one input of a node, and what each comes from.
struct Input<'a> {
    schema: &'a DFSchema,
    /// The places of the columns of each name. A table can have 15000 columns, and each is looked for once.
    places: HashMap<&'a str, Vec<usize>>,
    from: Vec<Sources>,
}

impl<'a> Input<'a> {
    fn new(schema: &'a DFSchema, from: Vec<Sources>) -> Input<'a> {
        let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, f) in schema.fields().iter().enumerate() {
            places.entry(f.name().as_str()).or_default().push(i);
        }
        Input { schema, places, from }
    }

    fn of(&self, c: &Column) -> Option<&Sources> {
        let fits = |i: usize| match (&c.relation, self.schema.qualified_field(i).0) {
            (Some(a), Some(b)) => a.resolved_eq(b),
            (Some(_), None) => false,
            (None, _) => true,
        };
        self.places.get(c.name.as_str())?.iter().find(|i| fits(**i)).and_then(|i| self.from.get(*i))
    }
}

/// What the names in an expression stand for: the columns of the inputs of its node, and those of the queries around it.
struct Around<'a> {
    inputs: Vec<Rc<Input<'a>>>,
    schema: DFSchema,
    outer: Option<&'a Around<'a>>,
}

impl Around<'_> {
    fn of(&self, c: &Column) -> Option<&Sources> {
        self.inputs.iter().find_map(|i| i.of(c))
    }

    /// A column of a query around this one.
    fn beyond(&self, c: &Column) -> Sources {
        let mut at = self.outer;
        while let Some(a) = at {
            if let Some(s) = a.of(c) {
                return s.clone();
            }
            at = a.outer;
        }
        Sources::new()
    }

    /// Whether this is text, or a list of texts.
    fn text(&self, x: &Expr) -> bool {
        x.get_type(&self.schema).is_ok_and(|t| holds_letters(&t))
    }

    fn number(&self, x: &Expr) -> bool {
        kind(x, &self.schema).is_some_and(|t| t.is_numeric())
    }
}

/// Goes through a question from its tables to its answer.
#[derive(Default)]
struct Walk {
    uses: Vec<Use>,
    /// What the columns of the tables come from that a recursive query makes of itself, by their name.
    own: Vec<(String, Vec<Sources>)>,
    /// Whether the texts are looked for that have to be the same, see [`held`], and not what is the same as a number.
    texts: bool,
}

impl Walk {
    fn put(&mut self, how: How, of: Sources) {
        let one = Use { how, of };
        if one.of.iter().any(|s| matches!(s, Source::Cells { .. })) && !self.uses.contains(&one) {
            self.uses.push(one);
        }
    }

    /// Finds the uses in a part of a question, and says what each of its columns comes from.
    fn node(&mut self, plan: &LogicalPlan, outer: Option<&Around<'_>>) -> Vec<Sources> {
        let wide = plan.schema().fields().len();
        if let LogicalPlan::RecursiveQuery(r) = plan {
            let first = self.node(&r.static_term, outer);
            self.own.push((r.name.clone(), first.clone()));
            let more = self.node(&r.recursive_term, outer);
            self.own.pop();
            return together(vec![first, more], wide);
        }
        let mut inputs: Vec<Rc<Input<'_>>> = vec![];
        for i in plan.inputs() {
            // A LATERAL query on the right names columns of the left.
            let beside = Around { inputs: inputs.clone(), schema: DFSchema::empty(), outer };
            let from = self.node(i, Some(&beside));
            inputs.push(Rc::new(Input::new(i.schema(), from)));
        }
        let around = Around { inputs, schema: under(plan), outer };
        self.asked(plan, &around);
        let from = |x: &Expr| self.from(x, &around);
        let input = |i: usize| around.inputs.get(i).map(|i| i.from.clone()).unwrap_or_default();
        let mut out = match plan {
            LogicalPlan::TableScan(t) => match self.own.iter().rev().find(|o| o.0 == t.table_name.table() && o.1.len() == wide) {
                Some(o) => o.1.clone(),
                None => plan.schema().fields().iter().map(|f| Sources::from([Source::Cells { table: t.table_name.clone(), column: f.name().clone(), kind: Kind::of(f.data_type()), as_is: true }])).collect(),
            },
            LogicalPlan::Projection(p) => p.expr.iter().map(from).collect(),
            LogicalPlan::Distinct(Distinct::On(d)) => d.select_expr.iter().map(from).collect(),
            LogicalPlan::Aggregate(a) => {
                let mut v: Vec<Sources> = grouping_set_to_exprlist(&a.group_expr).unwrap_or_default().into_iter().map(from).collect();
                // With grouping sets, a column that tells them apart stands before what is counted.
                v.resize(wide.saturating_sub(a.aggr_expr.len()), Sources::new());
                v.extend(a.aggr_expr.iter().map(from));
                v
            }
            LogicalPlan::Window(w) => input(0).into_iter().chain(w.window_expr.iter().map(from)).collect(),
            LogicalPlan::Union(_) => together(around.inputs.iter().map(|i| i.from.clone()).collect(), wide),
            LogicalPlan::Join(j) => match j.join_type {
                JoinType::LeftSemi | JoinType::LeftAnti | JoinType::LeftMark => input(0),
                JoinType::RightSemi | JoinType::RightAnti | JoinType::RightMark => input(1),
                _ => input(0).into_iter().chain(input(1)).collect(),
            },
            LogicalPlan::Unnest(u) => {
                let all = input(0);
                u.dependency_indices.iter().map(|i| all.get(*i).cloned().unwrap_or_default()).collect()
            }
            _ if around.inputs.len() == 1 && around.inputs[0].from.len() == wide => input(0),
            _ => vec![],
        };
        out.resize(wide, Sources::new());
        out
    }

    /// Finds the uses in the expressions of one node.
    fn asked(&mut self, plan: &LogicalPlan, a: &Around<'_>) {
        match plan {
            LogicalPlan::Sort(s) => s.expr.iter().for_each(|x| self.ordered(&x.expr, a)),
            // DISTINCT ON has the order that says which row stays.
            LogicalPlan::Distinct(Distinct::On(d)) => d.sort_expr.iter().flatten().for_each(|x| self.ordered(&x.expr, a)),
            LogicalPlan::Join(j) => j.on.iter().for_each(|(x, y)| {
                self.same(x, y, a);
                // After INTERSECT the columns of both sides can have one name and no table. Each is one of its own side.
                if let (true, Expr::Column(x), Expr::Column(y), [left, right]) = (self.texts, x, y, a.inputs.as_slice()) {
                    let of: Sources = [left.of(x), right.of(y)].into_iter().flatten().flatten().cloned().collect();
                    self.put(How::Text, of);
                }
            }),
            _ => {}
        }
        let _ = plan.apply_expressions(|e| {
            e.apply(|x| {
                self.one(x, a);
                Ok(TreeNodeRecursion::Continue)
            })
        });
    }

    fn one(&mut self, x: &Expr, a: &Around<'_>) {
        match x {
            Expr::BinaryExpr(b) if size(b.op) => self.sized(&[&b.left, &b.right], a),
            Expr::BinaryExpr(b) if order(b.op) => self.same(&b.left, &b.right, a),
            Expr::Between(b) => self.sized(&[&b.expr, &b.low, &b.high], a),
            Expr::InList(l) => l.list.iter().for_each(|y| self.same(&l.expr, y, a)),
            // "case amps when 100 then" asks whether amps is the same as 100.
            Expr::Case(c) => {
                if let Some(of) = &c.expr {
                    c.when_then_expr.iter().for_each(|(y, _)| self.same(of, y, a));
                }
            }
            Expr::AggregateFunction(f) => {
                f.params.order_by.iter().for_each(|s| self.ordered(&s.expr, a));
                if matches!(f.func.name(), "min" | "max") {
                    f.params.args.iter().for_each(|y| self.ordered(y, a));
                }
            }
            Expr::WindowFunction(f) => {
                f.params.order_by.iter().for_each(|s| self.ordered(&s.expr, a));
                if matches!(f.fun.name(), "min" | "max") {
                    f.params.args.iter().for_each(|y| self.ordered(y, a));
                }
            }
            Expr::ScalarFunction(f) => match f.name() {
                // The arguments are put in order among each other.
                "greatest" | "least" => {
                    let of = self.all(&f.args, a);
                    self.put(How::Order, of);
                }
                "array_max" | "array_min" | "array_sort" => f.args.iter().take(1).for_each(|y| self.ordered(y, a)),
                _ => {}
            },
            Expr::Exists(e) => drop(self.node(&e.subquery.subquery, Some(a))),
            Expr::InSubquery(e) => {
                let inner = self.node(&e.subquery.subquery, Some(a));
                if self.texts {
                    let mut of = self.from(&e.expr, a);
                    of.extend(inner.into_iter().next().unwrap_or_default());
                    self.put(How::Text, of);
                }
            }
            Expr::ScalarSubquery(q) => drop(self.node(&q.subquery, Some(a))),
            _ => {}
        }
    }

    fn ordered(&mut self, x: &Expr, a: &Around<'_>) {
        let of = self.text_from(x, a);
        self.put(How::Order, of);
    }

    fn sized(&mut self, all: &[&Expr], a: &Around<'_>) {
        let of = self.all(all.iter().copied(), a);
        self.put(How::Size, of);
    }

    fn same(&mut self, x: &Expr, y: &Expr, a: &Around<'_>) {
        if self.texts {
            let of = self.all([x, y], a);
            return self.put(How::Text, of);
        }
        for (x, y) in [(x, y), (y, x)] {
            if a.number(y) && !a.number(x) {
                let of = self.text_from(x, a);
                self.put(How::Same, of);
            }
        }
    }

    /// What this comes from, when it is text.
    fn text_from(&self, x: &Expr, a: &Around<'_>) -> Sources {
        if a.text(x) { self.from(x, a) } else { Sources::new() }
    }

    fn all<'e>(&self, of: impl IntoIterator<Item = &'e Expr>, a: &Around<'_>) -> Sources {
        of.into_iter().flat_map(|x| self.text_from(x, a)).collect()
    }

    /// What this comes from. A number is followed only where it is taken as it is: the engine may make text of it further on.
    fn from(&self, x: &Expr, a: &Around<'_>) -> Sources {
        match x {
            Expr::Alias(y) => return self.from(&y.expr, a),
            Expr::Column(c) => return a.of(c).cloned().unwrap_or_default(),
            Expr::OuterReferenceColumn(_, c) => return a.beyond(c),
            Expr::Literal(v, _) => return word(v).map(Source::Word).into_iter().collect(),
            Expr::TryCast(c) if self.texts && holds_letters(&c.data_type) => return self.from(&c.expr, a),
            // The person's own, see `looks`.
            Expr::TryCast(_) => return Sources::new(),
            // One of the engine. Text that it reads as a number or a date is no text any more.
            Expr::Cast(c) => return if holds_letters(&c.data_type) || !a.text(&c.expr) { self.from(&c.expr, a) } else { Sources::new() },
            _ => {}
        }
        if !a.text(x) {
            return Sources::new();
        }
        match x {
            // It is what stands behind THEN and ELSE, and not what is compared.
            Expr::Case(c) => self.all(c.when_then_expr.iter().map(|(_, y)| &**y).chain(c.else_expr.as_deref()), a),
            Expr::ScalarSubquery(q) => {
                let mut inside = Walk { uses: vec![], own: self.own.clone(), texts: self.texts };
                inside.node(&q.subquery, Some(a)).into_iter().next().unwrap_or_default()
            }
            Expr::ScalarFunction(f) => match f.name() {
                "nullif" => self.all(f.args.iter().take(1), a),
                "nvl2" => self.all(f.args.iter().skip(1), a),
                "coalesce" | "nvl" | "ifnull" | "greatest" | "least" | "make_array" => self.all(&f.args, a),
                "concat" | "concat_ws" | "lpad" | "rpad" | "array_to_string" => joined(self.all(&f.args, a)),
                // The other words in it say how: which letters to take away, and which part to keep.
                _ => only_cells(self.all(&f.args, a)),
            },
            Expr::AggregateFunction(f) if f.func.name() == "string_agg" => joined(self.all(&f.params.args, a)),
            Expr::AggregateFunction(f) => self.all(&f.params.args, a),
            Expr::WindowFunction(f) if f.fun.name() == "string_agg" => joined(self.all(&f.params.args, a)),
            Expr::WindowFunction(f) => self.all(&f.params.args, a),
            Expr::BinaryExpr(b) => joined(self.all([&*b.left, &*b.right], a)),
            x => {
                let mut out = Sources::new();
                let _ = x.apply_children(|y| {
                    out.extend(self.text_from(y, a));
                    Ok(TreeNodeRecursion::Continue)
                });
                out
            }
        }
    }
}

/// Column by column, what the rows of several inputs come from.
fn together(of: Vec<Vec<Sources>>, wide: usize) -> Vec<Sources> {
    let mut out = vec![Sources::new(); wide];
    for one in of {
        out.iter_mut().zip(one).for_each(|(a, b)| a.extend(b));
    }
    out
}

/// A text or a number of the question, as text.
fn word(v: &ScalarValue) -> Option<String> {
    match v.try_as_str() {
        Some(s) => s.map(String::from),
        None => (v.data_type().is_numeric() && !v.is_null()).then(|| v.to_string()),
    }
}

fn only_cells(of: Sources) -> Sources {
    of.into_iter().filter(|s| matches!(s, Source::Cells { .. })).collect()
}

/// Text that is made of several texts is none of them.
fn joined(of: Sources) -> Sources {
    only_cells(of).into_iter().map(|s| match s {
        Source::Cells { table, column, kind, .. } => Source::Cells { table, column, kind, as_is: false },
        s => s,
    }).collect()
}

// ---------- the cells themselves, asked in SQL

/// The number that x is, and nothing where its commas or points leave none. x is the number that a cell begins with, without its spaces.
const NUMBER: &str = "try_cast(x as double)";

/// The number that x is when its comma is the decimal sign: 9,5 and 1.234,5.
const DECIMAL: &str = "case when regexp_like(x, '^[-+]?([0-9]*|[0-9]{1,3}([.][0-9]{3})+),[0-9]+([eE][-+]?[0-9]+)?$') then try_cast(replace(replace(x, '.', ''), ',', '.') as double) end";

/// The number that x is when its commas stand between the thousands: 1,000 and 1,234.5. 1,250 is a number in both ways, and 0,250 only in the other.
const THOUSANDS: &str = "case when regexp_like(x, '^[-+]?[1-9][0-9]{0,2}(,[0-9]{2,3})*,[0-9]{3}([.][0-9]+)?$') then try_cast(replace(x, ',', '') as double) end";

/// The number that x is when it is none of these: 1.234.567 has nothing but points between its thousands.
const DIGITS: &str = "try_cast(regexp_replace(x, '[^-0-9]', '', 'g') as double)";

/// Whether a cell begins with a number.
const BEGINS: &str = "^\\s*[-+]?[.,]?[0-9]";

/// A letter in the place of the decimal point: 4k7 is 4.7 k, and 1R0 is 1.0 R.
const INSIDE: &str = "^\\s*([-+]?[0-9]+)([RkKMmunp\u{b5}\u{3bc}GV])([0-9]{1,3})\\s*$";

/// A cell that begins with a number, in two ways of which one fits: the number is in group 1 or 3, and its tail in 2 or 4. The first has spaces,
/// commas or points between its thousands, and no digit behind them: 10.100.200.1 is 10.1 with a tail.
const PARTS: &str = "(?s)^\\s*(?:([-+]?(?:[0-9]{1,3}(?:\\s[0-9]{3})+(?:[.,][0-9]+)?|[1-9][0-9]{0,2}(?:,[0-9]{2,3})*,[0-9]{3}(?:[.][0-9]+)?|[0-9]{1,3}(?:[.][0-9]{3})+(?:,[0-9]+)?))[.]?\\s*((?:[^0-9.,\\s].*?)?)|([-+]?(?:[0-9]+(?:[.,][0-9]+)?|[.,][0-9]+)(?:[eE][-+]?[0-9]+)?)[.]?\\s*(.*?))\\s*$";

/// A cell that is a date with its year behind, one of 1900 to 2199: 9/2/2026, 08.12.2026, 01. 12. 2026 and 31-01-2026, with or without a time. Its first two
/// numbers are in group 1, the year in 2 and the time in 3, and one of the two numbers can be a month. Or it is a month and a year, 12/2025, in 4 and 5.
fn year_behind() -> String {
    let (month, day, year) = ("(?:0?[1-9]|1[0-2])", "(?:0?[1-9]|[12][0-9]|3[01])", "((?:19|2[01])[0-9]{2})");
    let both = ["/", "[.]", "-"].map(|sign| format!("{month}\\s*{sign}\\s*{day}\\s*{sign}\\s*|{day}\\s*{sign}\\s*{month}\\s*{sign}\\s*")).join("|");
    format!("(?s)^\\s*(?:({both}){year}([.]?(?:[^-0-9./].*)?|[-/][0-9]{{1,2}}:.*)|({month})\\s*[-/]\\s*{year})\\s*$")
}

/// A month with a sign and four digits behind it. It is a month and a year, or else a part number such as 05-1001, but for a blank such as 12/9999 or 12/2999.
const PAIR: &str = "^\\s*(?:0?[1-9]|1[0-2])\\s*[-/]\\s*[0-9]{4}\\s*$";

/// A cell whose first number has two or more points or commas in it: 1.10.0 and 10.0.0.9. Where they stand between thousands there is no digit in the tail.
const POINTS: &str = "^\\s*[0-9]+(?:[.][0-9]+[.][0-9]|,[0-9]+,[0-9])";

/// How many digits each run of digits is made to have, see [`by_groups`].
const WIDE: usize = 20;

/// The most letters of a cell that is looked at behind its first number. With the zeros that [`by_groups`] writes, a longer one would fill the memory.
const LONG: usize = 200;

/// The text x with zeros before each run of digits, so that its letters stand in the order of its numbers: -2 and -10 are -02 and -10. A run that is longer
/// than [`WIDE`] stays whole. Digits behind one point or comma are a fraction and stay as they are, for .25 is less than .5. Where more than one point
/// stands between digits, as in 1.10.0, or more than one comma, or a comma before a number with a point, as in 1.5,2.25, a number begins there: the first
/// two steps write those signs twice, and the third knows them by it.
fn by_groups(x: &str) -> String {
    let zeros = "0".repeat(WIDE);
    // "\1" with a zero behind it would be group 10 to the engine, so the third step has the braces of its regex crate.
    format!(
        "regexp_replace(regexp_replace(regexp_replace(regexp_replace({x}, \
         '([.])([0-9]+)([.])|(,)([0-9]+)(,)|(,)([0-9]+[.])', '\\1\\1\\2\\3\\3\\4\\4\\5\\6\\6\\7\\7\\8', 'g'), \
         '([.][.][0-9]+)([.])([0-9])|(,,[0-9]+)(,)([0-9])', '\\1\\2\\2\\3\\4\\5\\5\\6', 'g'), \
         '(^|[^0-9.,]|[.][.]|,,)([0-9]+)', '${{1}}{zeros}${{2}}', 'g'), \
         '0*([0-9]{{{WIDE},}})', '\\1', 'g')"
    )
}

/// The cells of these sources: the cell as it is, x and what it is as a number, the tail behind it, and s, the tail where 0 stands for each run of digits.
/// A cell that does not begin with a number has none of these.
fn parted<'a>(of: impl IntoIterator<Item = &'a Source>) -> String {
    format!(
        "select cell, x, tail, regexp_replace(tail, '[0-9]+', '0', 'g') as s, {NUMBER} as n, {DECIMAL} as d, {THOUSANDS} as t, {DIGITS} as w from (\
         select cell, regexp_replace(regexp_replace(y, '{PARTS}', '\\1\\3'), '\\s', '', 'g') as x, regexp_replace(y, '{PARTS}', '\\2\\4') as tail from (\
         select x as cell, case when regexp_like(x, '{BEGINS}') then regexp_replace(x, '{INSIDE}', '\\1.\\3\\2') end as y from ({}) as c) as c) as c",
        cells(of)
    )
}

/// Units that a prefix stands before, only to tell the u of 10uF from the n of "3 nuts". One unit with two prefixes, such as mVDC and VDC, is found without this list.
const UNITS: [&str; 30] = ["A", "V", "W", "F", "H", "\u{3a9}", "\u{2126}", "ohm", "ohms", "Ohm", "Ohms", "R", "S", "s", "g", "m", "N", "Nm", "Pa", "bar", "J", "C", "T", "L", "l", "Hz", "eV", "Ah", "Wh", "B"];

/// The prefix that a tail may begin with, and the unit behind it. c, d, f and h are prefixes only before a unit.
fn prefix(tail: &str) -> Option<(char, &str)> {
    let mega = ["Meg", "meg", "MEG"].into_iter().find_map(|m| tail.strip_prefix(m));
    let (sign, unit) = match mega {
        Some(unit) => ('M', unit),
        None => {
            let sign = tail.chars().next()?;
            (sign, &tail[sign.len_utf8()..])
        }
    };
    let unit = unit.trim_start();
    let known = "pnu\u{b5}\u{3bc}mkKMGT".contains(sign) || (!unit.is_empty() && "cdfh".contains(sign));
    let sign = match sign {
        'K' => 'k',
        '\u{b5}' | '\u{3bc}' => 'u',
        c => c,
    };
    known.then_some((sign, unit))
}

/// What the comma of a number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comma {
    Decimal,
    Thousands,
}

/// How many cells of a column are what, as [`count_numbers`] counts them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// With a letter or a digit. A dash and a blank have neither.
    filled: i64,
    /// Cells that begin with a number.
    begun: i64,
    /// Of these, those with no digit in the tail. 9:30 and 9/1/2026 have one.
    plain: i64,
    /// The tails of the plain ones. That of a number without a unit is empty.
    tails: BTreeSet<String>,
    /// Numbers whose comma can only be the decimal sign.
    decimal: i64,
    /// Numbers with a decimal comma, and points between their thousands.
    points: i64,
    /// Numbers whose commas can only stand between the thousands.
    thousands: i64,
    /// Numbers such as 1,250, whose comma can be either.
    unsure: i64,
    /// Numbers that try_cast does not read when the tail is taken off: 4k7, 1 500 and 1.234.567.
    unread: i64,
}

impl Found {
    /// From the rows of [`count_numbers`].
    pub fn of(rows: Vec<(String, Vec<i64>)>) -> Option<Found> {
        let mut all = Found::default();
        for (tail, counts) in rows {
            let &[filled, begun, decimal, points, thousands, unsure, unread] = counts.as_slice() else { return None };
            let plain = if tail.contains('0') { 0 } else { begun };
            let tails = if plain > 0 { BTreeSet::from([tail]) } else { BTreeSet::new() };
            all.and(&Found { filled, begun, plain, tails, decimal, points, thousands, unsure, unread });
        }
        Some(all)
    }

    pub fn and(&mut self, o: &Found) {
        self.filled += o.filled;
        self.begun += o.begun;
        self.plain += o.plain;
        self.tails.extend(o.tails.iter().cloned());
        self.decimal += o.decimal;
        self.points += o.points;
        self.thousands += o.thousands;
        self.unsure += o.unsure;
        self.unread += o.unread;
    }

    pub fn any(&self) -> bool {
        self.begun > 0
    }

    /// Whether the order of these cells is looked at: two or more begin with a number, and at least half of those that have something in them.
    pub fn begin(&self) -> bool {
        self.begun >= 2 && self.begun * 2 >= self.filled
    }

    /// Whether this is a column of numbers: the same, of the cells with no digit in the tail.
    pub fn enough(&self) -> bool {
        self.plain >= 2 && self.plain * 2 >= self.filled
    }

    /// Whether prefixes make the leading numbers say nothing of the size: one unit with two prefixes, or with and without one (1M and 22k, 900 mV and
    /// 1 V), two prefixes on two units, or a prefix beside a number without a unit (1k and 22).
    pub fn prefixes(&self) -> bool {
        // 1k and 900 ohm are one unit: the ohm is left away.
        let unit = |u: &str| {
            let u = u.to_lowercase();
            if matches!(u.as_str(), "r" | "\u{3c9}" | "ohm" | "ohms") { String::new() } else { u }
        };
        let mut units: HashMap<String, BTreeSet<Option<char>>> = HashMap::new();
        let mut scaled: BTreeSet<String> = BTreeSet::new();
        for tail in &self.tails {
            units.entry(unit(tail)).or_default().insert(None);
            if let Some((sign, of)) = prefix(tail) {
                units.entry(unit(of)).or_default().insert(Some(sign));
                if of.is_empty() || UNITS.contains(&of) {
                    scaled.insert(tail.to_lowercase());
                }
            }
        }
        units.values().any(|p| p.len() > 1) || scaled.len() > 1 || (!scaled.is_empty() && self.tails.contains(""))
    }

    /// What the commas are here: both when nothing tells, and none when no number has one.
    pub fn commas(&self) -> &'static [Comma] {
        match (self.decimal > 0, self.thousands > 0) {
            (true, false) => &[Comma::Decimal],
            (false, true) => &[Comma::Thousands],
            (false, false) if self.unsure == 0 => &[],
            _ => &[Comma::Decimal, Comma::Thousands],
        }
    }

    /// The unit to take off: the tail that all numbers have. 22k is 22000, so a prefix alone is none. "m" and "T" are units too.
    fn unit(&self) -> Option<&str> {
        let one = self.tails.first().filter(|_| self.tails.len() == 1 && self.unread == 0)?;
        let word = !one.is_empty() && one.chars().all(|c| c.is_alphabetic() || matches!(c, '%' | '\u{b0}' | '/' | ' '));
        let alone = matches!(one.as_str(), "p" | "n" | "u" | "\u{b5}" | "\u{3bc}" | "k" | "K" | "M" | "G" | "Meg" | "meg" | "MEG");
        (word && !alone).then_some(one.as_str())
    }
}

/// The name of a column as it is written in SQL. Of lists, their cells.
pub fn named(of: &Source) -> String {
    match of {
        Source::Cells { column, kind: Kind::List, .. } => format!("unnest({})", written(column)),
        Source::Cells { column, .. } => written(column),
        Source::Word(w) => format!("'{}'", w.replace('\'', "''")),
    }
}

/// What to write for the numbers in `x`, and what for its letters.
pub fn ways(x: &str, found: &Found) -> String {
    let letters = format!("cast({x} as varchar)");
    let unit = found.unit();
    let bare = found.tails.contains("");
    if found.unread > 0 || (!found.tails.is_empty() && !bare && unit.is_none()) {
        return format!("try_cast({x} as double) finds no number in such a cell. A unit can be taken off in the query only where all cells have the same one, and a prefix such as k or M cannot be taken off so simply: 1M is more than 22k. Write the numbers in the file in one unit, without its letters and without spaces between the digits, or write {letters} in the query to go by the letters");
    }
    let taken = unit.map(|u| format!("regexp_replace(trim({x}), ' *{u}$', '')"));
    let x = taken.as_deref().unwrap_or(x);
    let point = if found.points > 0 { format!("replace({x}, '.', '')") } else { x.to_string() };
    let decimal = format!("try_cast(replace({point}, ',', '.') as double)");
    let thousands = format!("try_cast(replace({x}, ',', '') as double)");
    let numbers = match found.commas() {
        [] => format!("try_cast({x} as double) for the numbers in it"),
        [Comma::Decimal] => format!("{decimal} for the numbers in it, whose comma is the decimal sign"),
        [Comma::Thousands] => format!("{thousands} for the numbers in it, whose commas stand between the thousands"),
        _ => format!("{decimal} for the numbers in it if the comma is the decimal sign, {thousands} if it stands between the thousands"),
    };
    let (first, left_out) = match unit {
        Some(u) => ("The unit has to be taken off first. ", format!(". The numbers are then in {u}, and a cell with another unit or prefix is left out")),
        None if found.tails.len() > 1 => ("", ". That leaves out each cell with a unit or a prefix, such as 12 A or 1k".into()),
        None => ("", String::new()),
    };
    format!("{first}In the query, write {numbers}, or {letters} for its letters{left_out}")
}

/// Whether a text of the question counts as a cell: '12' does, and 'OVER' does not.
pub fn begins(word: &str) -> bool {
    word.trim_start().trim_start_matches(['-', '+', '.', ',']).starts_with(|c: char| c.is_ascii_digit())
}

/// The cells of these sources in one column x. Every name is in quotes, whatever letters it has.
fn cells<'a>(of: impl IntoIterator<Item = &'a Source>) -> String {
    let quoted = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    of.into_iter().map(|s| match s {
        Source::Cells { table, column, kind, .. } => {
            let table = table.to_vec().iter().map(|p| quoted(p)).collect::<Vec<_>>().join(".");
            match kind {
                Kind::List => format!("select cast(x as varchar) as x from (select unnest({}) as x from {table}) as c", quoted(column)),
                _ => format!("select cast({} as varchar) as x from {table}", quoted(column)),
            }
        }
        Source::Word(w) => format!("select cast('{}' as varchar) as x", w.replace('\'', "''")),
    }).collect::<Vec<_>>().join(" union all ")
}

/// A whole version that stands in two ways in these cells, such as 2 and 2.0, and in how many. No row when there is none.
pub fn count_two_ways<'a>(of: impl IntoIterator<Item = &'a Source>) -> String {
    format!(
        "select w, count(distinct x) as n from (\
         select x, regexp_replace(x, '^([0-9]+)[.]0+$', '\\1') as w from ({}) as c where regexp_like(x, '^[0-9]+([.]0+)?$')) as c \
         group by w having count(distinct x) > 1 order by w limit 1",
        cells(of)
    )
}

/// Counts the cells for a [`Found`], for each tail in one row.
pub fn count_numbers(of: &Source) -> String {
    format!(
        "select s, count(*) filter (where regexp_like(cell, '[\\p{{L}}\\p{{N}}]')) as filled, count(x) as begun, \
         count(d) filter (where t is null) as decimals, count(d) filter (where x like '%.%') as points, count(t) filter (where d is null) as thousands, count(d) filter (where t is not null) as unsure, \
         count(x) filter (where coalesce(n, d, t) is null or strpos(cell, x) = 0 or regexp_like(cell, '[\\t\\r\\n\u{a0}\u{202f}]')) as unread \
         from ({}) as c group by s",
        parted([of])
    )
}

/// How many numbers stand behind a larger one when the cells are put in order by their letters: first beside those with the same tail, capitals or not,
/// and no digit in it, then beside all others. Among the others are cells with digits in the tail that are written the same way and have the same leading
/// number: they are held against each other by the numbers in the tail, from left to right. 1.10.0 is no 1.1 with a tail, so all of its numbers count so.
/// Otherwise only the leading number counts where a letter stands before a digit in the tail, as in 74HC00, where a number behind it has a minus of its own, as in
/// 48.1,-10, and in a cell longer than [`LONG`].
/// Each is counted twice, for a comma in a cell such as 1,250 that is the decimal sign, and for one that stands between the thousands.
///
/// The last count is how many dates with the year behind stand behind a later one, see [`year_behind`]. A first number over 12 anywhere says that the day
/// is in front, and a second one that the month is. With neither, both readings are counted, and with both of them no order is right, which counts as one.
/// The time comes last, with its hours from 12 AM to 11 PM. A month and a year count only when no part number with the same sign is among the
/// cells, see [`PAIR`]: beside 05-1001, 05-2001 is one too.
pub fn count_misplaced<'a>(of: impl IntoIterator<Item = &'a Source>) -> String {
    let date = year_behind();
    let clock = "case when regexp_like(clock, '(?i)[0-9]\\s*p[.]?m') then '1 ' else '0 ' end || regexp_replace(regexp_replace(clock, '^[^0-9]*', ''), '(?i)^12((?:.*[0-9])?\\s*[ap][.]?m)', '0\\1')";
    let groups = by_groups(&format!(
        "case when d1 is not null then {clock} when points then trim(cell) \
         when short and s like '%0%' and not regexp_like(tail, '(?s)\\p{{L}}.*[0-9]') and not regexp_like(cell, '[^0-9]-[0-9]') then tail end"
    ));
    // How many dates are behind a later one, when `key` is the date in one of the two readings and `most` the latest before it.
    let behind = |key: &str, most: &str| {
        let months = ["-", "/"].map(|sign| {
            let shape = format!("pair and s like '{sign}%'");
            format!("case when count(*) filter (where {shape} and dm is null) = 0 then count(*) filter (where {shape} and {key} < {most}) else 0 end")
        }).join(" + ");
        format!("count(*) filter (where d1 is not null and {key} < {most}) + {months}")
    };
    let (day_first, month_first) = (behind("dm", "pdm"), behind("md", "pmd"));
    format!(
        "select '' as word, count(*) filter (where s not like '%0%' and a < pa) as same_a, count(*) filter (where s not like '%0%' and b < pb) as same_b, \
         count(*) filter (where a < qa or (d1 is null and k < pk and (points or a = pa))) as any_a, count(*) filter (where b < qb or (d1 is null and k < pk and (points or b = pb))) as any_b, \
         case when max(d1) > 12 and max(d2) > 12 then 1 when max(d1) > 12 then {day_first} when max(d2) > 12 then {month_first} else {day_first} + {month_first} end as late from (\
         select s, points, pair, a, b, k, d1, d2, dm, md, lag(a) over (partition by points, s order by cell) as pa, lag(b) over (partition by points, s order by cell) as pb, \
         lag(k) over (partition by points, s order by cell) as pk, lag(a) over (order by cell) as qa, lag(b) over (order by cell) as qb, \
         max(dm) over (order by cell rows between unbounded preceding and 1 preceding) as pdm, max(md) over (order by cell rows between unbounded preceding and 1 preceding) as pmd from (\
         select cell, points, pair, s, a, b, k, d1, d2, cast(y * 10000 + coalesce(m, d2) * 100 + coalesce(d1, 0) as varchar) || case when d1 is null then '' else k end as dm, \
         cast(y * 10000 + coalesce(m, d1) * 100 + coalesce(d2, 0) as varchar) || case when d1 is null then '' else k end as md from (\
         select cell, points, pair, a, b, d1, d2, y, m, case when d1 is not null then 'date 0' when points then lower(regexp_replace(trim(cell), '[0-9]+', '0', 'g')) else s end as s, {groups} as k from (\
         select cell, tail, s, a, b, short, day, split_part(day, '|', 4) as clock, short and day is null and s like '%0%' and regexp_like(cell, '{POINTS}') as points, \
         short and regexp_like(cell, '{PAIR}') and not regexp_like(cell, '(0000|2999|3000|9999)\\s*$') as pair, \
         try_cast(split_part(regexp_replace(split_part(day, '|', 1), '[^0-9]+', '/', 'g'), '/', 1) as bigint) as d1, \
         try_cast(split_part(regexp_replace(split_part(day, '|', 1), '[^0-9]+', '/', 'g'), '/', 2) as bigint) as d2, \
         try_cast(split_part(day, '|', 2) as bigint) as y, try_cast(split_part(day, '|', 3) as bigint) as m from (\
         select cell, tail, s, a, b, character_length(cell) <= {LONG} as short, \
         case when character_length(cell) <= {LONG} and regexp_like(cell, '{date}') then regexp_replace(cell, '{date}', '\\1|\\2\\5|\\4|\\3') end as day from (\
         select distinct cell, tail, lower(s) as s, coalesce(n, d, t, w) as a, coalesce(n, t, d, w) as b from ({}) as c where x is not null) as c) as c) as c) as c) as c) as c",
        parted(of)
    )
}
