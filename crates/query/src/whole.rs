//! Whole numbers in a question. The engine divides 3 by 100 to 0 and takes 1 for the median of 1 and 2, because it keeps the
//! answer whole. The window hands over the numbers of a text file as decimals, so the same question gave 0.03 there and 0 on
//! the command line. Both are worked out with decimals here, wherever the numbers come from.

use std::sync::Arc;

use datafusion::arrow::datatypes::DataType;
use datafusion::common::DFSchema;
use datafusion::common::tree_node::{TreeNode, TreeNodeRecursion};
use datafusion::error::Result;
use datafusion::logical_expr::planner::{ExprPlanner, PlannerResult, RawAggregateExpr, RawBinaryExpr, RawWindowExpr};
use datafusion::logical_expr::registry::FunctionRegistry;
use datafusion::logical_expr::sqlparser::ast::BinaryOperator;
use datafusion::logical_expr::{Distinct, Expr, ExprSchemable, LogicalPlan, Operator, cast};
use datafusion::prelude::SessionContext;

#[derive(Debug)]
struct Decimals;

/// The values that a median or a percentile is taken of, as decimals. The type of their column is not known here; these functions
/// only take numbers. They stand first, also when they are written as `within group (order by x)`.
fn between(name: &str, args: Vec<Expr>) -> Vec<Expr> {
    if !matches!(name, "median" | "approx_median" | "approx_percentile_cont" | "approx_percentile_cont_with_weight") {
        return args;
    }
    args.into_iter().enumerate().map(|(i, x)| if i == 0 { cast(x, DataType::Float64) } else { x }).collect()
}

impl ExprPlanner for Decimals {
    /// A whole number divided by a whole number. A cast is not shown in the name of a column, so the names stay.
    fn plan_binary_op(&self, e: RawBinaryExpr, schema: &DFSchema) -> Result<PlannerResult<RawBinaryExpr>> {
        let whole = |x: &Expr| x.get_type(schema).is_ok_and(|t| t.is_integer());
        if e.op != BinaryOperator::Divide || !whole(&e.left) || !whole(&e.right) {
            return Ok(PlannerResult::Original(e));
        }
        // The second cast of the divisor changes nothing. It tells this quotient from one that the person cast, see `quotient`.
        Ok(PlannerResult::Planned(cast(e.left, DataType::Float64) / cast(cast(e.right, DataType::Float64), DataType::Float64)))
    }

    /// The median lies between two numbers when there is an even count of them, and a percentile most of the time.
    fn plan_aggregate(&self, mut e: RawAggregateExpr) -> Result<PlannerResult<RawAggregateExpr>> {
        e.args = between(e.func.name(), e.args);
        Ok(PlannerResult::Original(e))
    }

    /// The same for `median(x) over (...)`.
    fn plan_window(&self, mut e: RawWindowExpr) -> Result<PlannerResult<RawWindowExpr>> {
        e.args = between(e.func_def.name(), e.args);
        Ok(PlannerResult::Original(e))
    }
}

/// Whether the value is, or is worked out from, a whole number divided by a whole number as planned above. Not what a function
/// makes of one: `floor(a / b)` is the whole part, as the person asked.
fn quotient(x: &Expr) -> bool {
    let double = |x: &Expr| if let Expr::Cast(c) = x && c.data_type == DataType::Float64 { Some(c.expr.clone()) } else { None };
    match x {
        Expr::BinaryExpr(b) if b.op == Operator::Divide && double(&b.right).is_some_and(|y| double(&y).is_some()) => true,
        Expr::BinaryExpr(b) if matches!(b.op, Operator::Plus | Operator::Minus | Operator::Multiply | Operator::Divide | Operator::Modulo) => quotient(&b.left) || quotient(&b.right),
        Expr::Alias(a) => quotient(&a.expr),
        Expr::Negative(e) => quotient(e),
        _ => false,
    }
}

/// Whether a question groups by such a quotient, or asks whether one equals something. There the answer is another one than that
/// of a database that keeps the whole part: 100 / 100 and 101 / 100 are two groups here, and one in PostgreSQL.
pub fn told_apart(plan: &LogicalPlan) -> bool {
    let mut found = false;
    // A part that cannot be looked at is one that the engine itself will refuse.
    let _ = plan.apply_with_subqueries(|node| {
        found |= match node {
            LogicalPlan::Aggregate(a) => a.group_expr.iter().any(quotient),
            LogicalPlan::Distinct(Distinct::All(from)) => matches!(from.as_ref(), LogicalPlan::Projection(p) if p.expr.iter().any(quotient)),
            LogicalPlan::Join(j) => j.on.iter().any(|(a, b)| quotient(a) || quotient(b)),
            _ => false,
        };
        node.apply_expressions(|e| {
            e.apply(|x| {
                found |= match x {
                    Expr::BinaryExpr(b) if matches!(b.op, Operator::Eq | Operator::NotEq | Operator::IsDistinctFrom | Operator::IsNotDistinctFrom) => quotient(&b.left) || quotient(&b.right),
                    Expr::InList(l) => quotient(&l.expr) || l.list.iter().any(quotient),
                    _ => false,
                };
                Ok(TreeNodeRecursion::Continue)
            })
        })
    });
    found
}

pub fn as_decimals(ctx: &mut SessionContext) -> Result<()> {
    ctx.register_expr_planner(Arc::new(Decimals))
}
