// I7.2 — Const Expression System (compile-time constants)

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstValue {
    Int(u64),
    Bool(bool),
    Char(char),
    Str(String),
    Type(String),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConstBinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstExpr {
    Literal(ConstValue),
    Name(String),
    Binary {
        op: ConstBinaryOp,
        left: Box<ConstExpr>,
        right: Box<ConstExpr>,
    },
}

pub struct ConstEnvironment {
    values: std::collections::HashMap<String, ConstValue>,
}

impl ConstEnvironment {
    pub fn new() -> Self {
        Self {
            values: std::collections::HashMap::new(),
        }
    }

    pub fn insert(&mut self, name: String, value: ConstValue) {
        self.values.insert(name, value);
    }

    pub fn lookup(&self, name: &str) -> Option<&ConstValue> {
        self.values.get(name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConstError {
    UnknownConstant(String),
    InvalidOperation,
    /// C2 (D6): division or remainder by zero — distinct from `InvalidOperation`
    /// so the E20015 / E20017 diagnostic contract can be precise.
    DivisionByZero,
    Overflow,
    NotConstExpression,
    TypeMismatch,
}

pub fn evaluate(expr: &ConstExpr, env: &ConstEnvironment) -> Result<ConstValue, ConstError> {
    match expr {
        ConstExpr::Literal(val) => Ok(clone_value(val)),
        ConstExpr::Name(name) => env
            .lookup(name)
            .cloned()
            .ok_or_else(|| ConstError::UnknownConstant(name.clone())),
        ConstExpr::Binary { op, left, right } => {
            let l = evaluate(left, env)?;
            let r = evaluate(right, env)?;
            eval_binary(*op, &l, &r)
        }
    }
}

fn clone_value(val: &ConstValue) -> ConstValue {
    use ConstValue::*;
    match val {
        Int(v) => Int(*v),
        Bool(v) => Bool(*v),
        Char(v) => Char(*v),
        Str(v) => Str(v.clone()),
        Type(v) => Type(v.clone()),
        Unknown => Unknown,
    }
}

fn eval_binary(
    op: ConstBinaryOp,
    left: &ConstValue,
    right: &ConstValue,
) -> Result<ConstValue, ConstError> {
    use ConstValue::*;
    match (left, right) {
        (Int(a), Int(b)) => match op {
            ConstBinaryOp::Add => Ok(Int(a.checked_add(*b).ok_or(ConstError::Overflow)?)),
            ConstBinaryOp::Sub => Ok(Int(a.checked_sub(*b).ok_or(ConstError::Overflow)?)),
            ConstBinaryOp::Mul => Ok(Int(a.checked_mul(*b).ok_or(ConstError::Overflow)?)),
            ConstBinaryOp::Div => {
                if *b == 0 {
                    Err(ConstError::DivisionByZero)
                } else {
                    Ok(Int(a / b))
                }
            }
            ConstBinaryOp::Rem => {
                if *b == 0 {
                    Err(ConstError::DivisionByZero)
                } else {
                    Ok(Int(a % b))
                }
            }
            ConstBinaryOp::Eq => Ok(Bool(a == b)),
            ConstBinaryOp::Ne => Ok(Bool(a != b)),
            ConstBinaryOp::Lt => Ok(Bool(a < b)),
            ConstBinaryOp::Le => Ok(Bool(a <= b)),
            ConstBinaryOp::Gt => Ok(Bool(a > b)),
            ConstBinaryOp::Ge => Ok(Bool(a >= b)),
            _ => Err(ConstError::InvalidOperation),
        },
        (Bool(a), Bool(b)) => match op {
            ConstBinaryOp::And => Ok(Bool(*a && *b)),
            ConstBinaryOp::Or => Ok(Bool(*a || *b)),
            ConstBinaryOp::Eq => Ok(Bool(a == b)),
            ConstBinaryOp::Ne => Ok(Bool(a != b)),
            _ => Err(ConstError::InvalidOperation),
        },
        (Str(a), Str(b)) => match op {
            ConstBinaryOp::Add => Ok(Str(format!("{}{}", a, b))),
            ConstBinaryOp::Eq => Ok(Bool(a == b)),
            ConstBinaryOp::Ne => Ok(Bool(a != b)),
            _ => Err(ConstError::InvalidOperation),
        },
        (Char(a), Char(b)) => match op {
            ConstBinaryOp::Eq => Ok(Bool(a == b)),
            ConstBinaryOp::Ne => Ok(Bool(a != b)),
            ConstBinaryOp::Lt => Ok(Bool(a < b)),
            ConstBinaryOp::Le => Ok(Bool(a <= b)),
            ConstBinaryOp::Gt => Ok(Bool(a > b)),
            ConstBinaryOp::Ge => Ok(Bool(a >= b)),
            _ => Err(ConstError::InvalidOperation),
        },
        (Unknown, _) | (_, Unknown) => Ok(Unknown),
        (Type(_), _) | (_, Type(_)) => Err(ConstError::InvalidOperation),
        _ => Err(ConstError::TypeMismatch),
    }
}

/// Substitute const param names with concrete values in a ConstExpr.
/// Used during monomorphization (I7.4).
pub fn substitute_const_expr(
    expr: &ConstExpr,
    const_args: &std::collections::HashMap<String, ConstExpr>,
) -> ConstExpr {
    match expr {
        ConstExpr::Literal(val) => ConstExpr::Literal(val.clone()),
        ConstExpr::Name(name) => const_args
            .get(name)
            .cloned()
            .unwrap_or_else(|| ConstExpr::Name(name.clone())),
        ConstExpr::Binary { op, left, right } => ConstExpr::Binary {
            op: *op,
            left: Box::new(substitute_const_expr(left, const_args)),
            right: Box::new(substitute_const_expr(right, const_args)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_env() -> ConstEnvironment {
        ConstEnvironment::new()
    }

    #[test]
    fn test_literal_int() {
        let expr = ConstExpr::Literal(ConstValue::Int(10));
        assert_eq!(evaluate(&expr, &empty_env()), Ok(ConstValue::Int(10)));
    }

    #[test]
    fn test_literal_bool() {
        let expr = ConstExpr::Literal(ConstValue::Bool(true));
        assert_eq!(evaluate(&expr, &empty_env()), Ok(ConstValue::Bool(true)));
    }

    #[test]
    fn test_arithmetic() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(20))),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Ok(ConstValue::Int(30)));
    }

    #[test]
    fn test_const_reference() {
        let mut env = ConstEnvironment::new();
        env.insert("A".to_string(), ConstValue::Int(5));
        let expr = ConstExpr::Name("A".to_string());
        assert_eq!(evaluate(&expr, &env), Ok(ConstValue::Int(5)));
    }

    #[test]
    fn test_chain_reference() {
        let mut env = ConstEnvironment::new();
        env.insert("حجم".to_string(), ConstValue::Int(100));
        env.insert("حد".to_string(), ConstValue::Int(50));
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Sub,
            left: Box::new(ConstExpr::Name("حجم".to_string())),
            right: Box::new(ConstExpr::Name("حد".to_string())),
        };
        assert_eq!(evaluate(&expr, &env), Ok(ConstValue::Int(50)));
    }

    #[test]
    fn test_unknown_constant_error() {
        let expr = ConstExpr::Name("X".to_string());
        assert_eq!(
            evaluate(&expr, &empty_env()),
            Err(ConstError::UnknownConstant("X".to_string()))
        );
    }

    #[test]
    fn test_env_insert_and_lookup() {
        let mut env = ConstEnvironment::new();
        env.insert("حجم".to_string(), ConstValue::Int(10));
        assert_eq!(env.lookup("حجم"), Some(&ConstValue::Int(10)));
        assert_eq!(env.lookup("غير_موجود"), None);
    }

    #[test]
    fn test_bool_ops() {
        let env = empty_env();
        let and_expr = ConstExpr::Binary {
            op: ConstBinaryOp::And,
            left: Box::new(ConstExpr::Literal(ConstValue::Bool(true))),
            right: Box::new(ConstExpr::Literal(ConstValue::Bool(false))),
        };
        assert_eq!(evaluate(&and_expr, &env), Ok(ConstValue::Bool(false)));

        let or_expr = ConstExpr::Binary {
            op: ConstBinaryOp::Or,
            left: Box::new(ConstExpr::Literal(ConstValue::Bool(true))),
            right: Box::new(ConstExpr::Literal(ConstValue::Bool(false))),
        };
        assert_eq!(evaluate(&or_expr, &env), Ok(ConstValue::Bool(true)));
    }

    #[test]
    fn test_type_mismatch() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(5))),
            right: Box::new(ConstExpr::Literal(ConstValue::Bool(true))),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Err(ConstError::TypeMismatch));
    }

    #[test]
    fn test_unknown_propagation() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Unknown)),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(5))),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Ok(ConstValue::Unknown));
    }

    #[test]
    fn test_both_unknown_propagation() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Mul,
            left: Box::new(ConstExpr::Literal(ConstValue::Unknown)),
            right: Box::new(ConstExpr::Literal(ConstValue::Unknown)),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Ok(ConstValue::Unknown));
    }

    #[test]
    fn test_comparison_ops() {
        let env = empty_env();
        let lt = ConstExpr::Binary {
            op: ConstBinaryOp::Lt,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(20))),
        };
        assert_eq!(evaluate(&lt, &env), Ok(ConstValue::Bool(true)));

        let eq = ConstExpr::Binary {
            op: ConstBinaryOp::Eq,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
        };
        assert_eq!(evaluate(&eq, &env), Ok(ConstValue::Bool(true)));

        let ne = ConstExpr::Binary {
            op: ConstBinaryOp::Ne,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(20))),
        };
        assert_eq!(evaluate(&ne, &env), Ok(ConstValue::Bool(true)));
    }

    #[test]
    fn test_division_by_zero() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Div,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(0))),
        };
        assert_eq!(
            evaluate(&expr, &empty_env()),
            Err(ConstError::DivisionByZero)
        );
    }

    #[test]
    fn test_rem_by_zero() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Rem,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(0))),
        };
        assert_eq!(
            evaluate(&expr, &empty_env()),
            Err(ConstError::DivisionByZero)
        );
    }

    #[test]
    fn test_overflow_returns_error() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Mul,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(u64::MAX))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(2))),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Err(ConstError::Overflow));
    }

    #[test]
    fn test_sub_overflow() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Sub,
            left: Box::new(ConstExpr::Literal(ConstValue::Int(0))),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(1))),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Err(ConstError::Overflow));
    }

    #[test]
    fn test_type_value_invalid_op() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Type("عدد".to_string()))),
            right: Box::new(ConstExpr::Literal(ConstValue::Type("نص".to_string()))),
        };
        assert_eq!(
            evaluate(&expr, &empty_env()),
            Err(ConstError::InvalidOperation)
        );
    }

    #[test]
    fn test_str_concat() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Literal(ConstValue::Str("مرحبا ".to_string()))),
            right: Box::new(ConstExpr::Literal(ConstValue::Str("بالعالم".to_string()))),
        };
        assert_eq!(
            evaluate(&expr, &empty_env()),
            Ok(ConstValue::Str("مرحبا بالعالم".to_string()))
        );
    }

    #[test]
    fn test_char_comparison() {
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Lt,
            left: Box::new(ConstExpr::Literal(ConstValue::Char('أ'))),
            right: Box::new(ConstExpr::Literal(ConstValue::Char('ب'))),
        };
        assert_eq!(evaluate(&expr, &empty_env()), Ok(ConstValue::Bool(true)));
    }

    #[test]
    fn test_env_default_is_empty() {
        let env = ConstEnvironment::new();
        assert_eq!(env.lookup("أي"), None);
    }

    #[test]
    fn test_substitute_name_found() {
        let mut args = std::collections::HashMap::new();
        args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(10)));
        let expr = ConstExpr::Name("ن".to_string());
        let result = substitute_const_expr(&expr, &args);
        assert_eq!(result, ConstExpr::Literal(ConstValue::Int(10)));
    }

    #[test]
    fn test_substitute_name_not_found() {
        let args = std::collections::HashMap::new();
        let expr = ConstExpr::Name("ن".to_string());
        let result = substitute_const_expr(&expr, &args);
        assert_eq!(result, ConstExpr::Name("ن".to_string()));
    }

    #[test]
    fn test_substitute_literal_unchanged() {
        let args = std::collections::HashMap::new();
        let expr = ConstExpr::Literal(ConstValue::Int(42));
        let result = substitute_const_expr(&expr, &args);
        assert_eq!(result, ConstExpr::Literal(ConstValue::Int(42)));
    }

    #[test]
    fn test_substitute_nested_binary() {
        let mut args = std::collections::HashMap::new();
        args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(5)));
        // ن + 3
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Name("ن".to_string())),
            right: Box::new(ConstExpr::Literal(ConstValue::Int(3))),
        };
        let result = substitute_const_expr(&expr, &args);
        assert_eq!(
            result,
            ConstExpr::Binary {
                op: ConstBinaryOp::Add,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(5))),
                right: Box::new(ConstExpr::Literal(ConstValue::Int(3))),
            }
        );
    }

    // ── I7.5.1: Regression — complex nested binary substitution ──

    #[test]
    fn test_substitute_nested_binary_complex() {
        let mut args = std::collections::HashMap::new();
        args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(10)));
        args.insert("م".to_string(), ConstExpr::Literal(ConstValue::Int(3)));
        // (ن + 4) * م  →  (10 + 4) * 3
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Mul,
            left: Box::new(ConstExpr::Binary {
                op: ConstBinaryOp::Add,
                left: Box::new(ConstExpr::Name("ن".to_string())),
                right: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
            }),
            right: Box::new(ConstExpr::Name("م".to_string())),
        };
        let result = substitute_const_expr(&expr, &args);
        assert_eq!(
            result,
            ConstExpr::Binary {
                op: ConstBinaryOp::Mul,
                left: Box::new(ConstExpr::Binary {
                    op: ConstBinaryOp::Add,
                    left: Box::new(ConstExpr::Literal(ConstValue::Int(10))),
                    right: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
                }),
                right: Box::new(ConstExpr::Literal(ConstValue::Int(3))),
            }
        );
    }

    #[test]
    fn test_substitute_nested_binary_multi_name() {
        let mut args = std::collections::HashMap::new();
        args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(2)));
        args.insert("م".to_string(), ConstExpr::Literal(ConstValue::Int(5)));
        // ن + 4 * م  →  2 + 4 * 5
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Name("ن".to_string())),
            right: Box::new(ConstExpr::Binary {
                op: ConstBinaryOp::Mul,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
                right: Box::new(ConstExpr::Name("م".to_string())),
            }),
        };
        let result = substitute_const_expr(&expr, &args);
        assert_eq!(
            result,
            ConstExpr::Binary {
                op: ConstBinaryOp::Add,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(2))),
                right: Box::new(ConstExpr::Binary {
                    op: ConstBinaryOp::Mul,
                    left: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
                    right: Box::new(ConstExpr::Literal(ConstValue::Int(5))),
                }),
            }
        );
    }

    #[test]
    fn test_substitute_empty_args_preserves_all() {
        let args = std::collections::HashMap::new();
        // N + 4 * M (all names preserved)
        let expr = ConstExpr::Binary {
            op: ConstBinaryOp::Add,
            left: Box::new(ConstExpr::Name("ن".to_string())),
            right: Box::new(ConstExpr::Binary {
                op: ConstBinaryOp::Mul,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(4))),
                right: Box::new(ConstExpr::Name("م".to_string())),
            }),
        };
        let result = substitute_const_expr(&expr, &args);
        // All names preserved unchanged
        match &result {
            ConstExpr::Binary {
                op: ConstBinaryOp::Add,
                left,
                right,
            } => {
                assert_eq!(**left, ConstExpr::Name("ن".to_string()));
                match right.as_ref() {
                    ConstExpr::Binary {
                        op: ConstBinaryOp::Mul,
                        left: rl,
                        right: rr,
                    } => {
                        assert_eq!(**rl, ConstExpr::Literal(ConstValue::Int(4)));
                        assert_eq!(**rr, ConstExpr::Name("م".to_string()));
                    }
                    other => panic!("Expected Mul binary, got {:?}", other),
                }
            }
            other => panic!("Expected Add binary, got {:?}", other),
        }
    }
}
