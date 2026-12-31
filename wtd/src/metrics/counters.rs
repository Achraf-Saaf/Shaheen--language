use crate::ast::{
    ArrayLiteral, BlockExpression, BlockStatement, BooleanLiteral, CForStatement, CallExpression,
    EnumStatement, Expression, ExpressionStatement, FloatLiteral, ForStatement, FunctionLiteral,
    FunctionStatement, Identifier, IfExpression, IndexExpression, InfixExpression, IntegerLiteral,
    PrefixExpression, Program, ReturnStatement, Statement, StringLiteral, StructLiteral,
    StructStatement, VarStatement,
};
use crate::ast_arena::Node;
use crate::intern::Arena;
use crate::mir::MirFunction;

#[derive(Debug, Clone, Default)]
pub struct CompilerCounters {
    pub tokens: usize,
    pub ast_nodes: usize,
    pub arena_nodes: usize,
    pub functions: usize,
    pub structs: usize,
    pub enums: usize,
    pub variables: usize,
    pub symbols: usize,
    pub interned_strings: usize,
    pub basic_blocks: usize,
    pub mir_instructions: usize,
}

impl CompilerCounters {
    pub fn from_program(program: &Program) -> Self {
        let mut c = Self::default();
        for stmt in &program.statements {
            c.ast_nodes += 1;
            c.count_stmt(stmt.as_ref());
        }
        c
    }

    fn count_stmt(&mut self, stmt: &dyn Statement) {
        let any = stmt.as_any();
        if let Some(_) = any.downcast_ref::<FunctionStatement>() {
            self.functions += 1;
            self.variables += 1;
        } else if let Some(_) = any.downcast_ref::<VarStatement>() {
            self.variables += 1;
        } else if let Some(_) = any.downcast_ref::<StructStatement>() {
            self.structs += 1;
        } else if let Some(_) = any.downcast_ref::<EnumStatement>() {
            self.enums += 1;
        } else if let Some(fs) = any.downcast_ref::<ForStatement>() {
            self.variables += 1;
            self.count_expr_ref(&fs.start);
            self.count_expr_ref(&fs.end);
            self.count_block_stmt(&fs.body);
        } else if let Some(cf) = any.downcast_ref::<CForStatement>() {
            if let Some(init) = &cf.init {
                self.ast_nodes += 1;
                self.count_stmt(init.as_ref());
            }
            if let Some(cond) = &cf.condition {
                self.count_expr_ref(cond);
            }
            if let Some(upd) = &cf.update {
                self.count_expr_ref(upd);
            }
        } else if let Some(ret) = any.downcast_ref::<ReturnStatement>() {
            if let Some(val) = &ret.return_value {
                self.count_expr_ref(val);
            }
        } else if let Some(es) = any.downcast_ref::<ExpressionStatement>() {
            if let Some(expr) = &es.expression {
                self.count_expr_ref(expr);
            }
        } else if let Some(bs) = any.downcast_ref::<BlockStatement>() {
            self.count_block_stmt(bs);
        }
    }

    fn count_block_stmt(&mut self, bs: &BlockStatement) {
        for s in &bs.statements {
            self.ast_nodes += 1;
            self.count_stmt(s.as_ref());
        }
    }

    fn count_expr_ref(&mut self, expr: &Box<dyn Expression>) {
        self.count_expr(expr.as_ref());
    }

    fn count_expr(&mut self, expr: &dyn Expression) {
        self.ast_nodes += 1;
        let any = expr.as_any();
        if let Some(be) = any.downcast_ref::<BlockExpression>() {
            self.count_block_stmt(&be.block);
        } else if let Some(fl) = any.downcast_ref::<FunctionLiteral>() {
            self.functions += 1;
            self.count_block_stmt(&fl.body);
        } else if let Some(pe) = any.downcast_ref::<PrefixExpression>() {
            self.count_expr_ref(&pe.right);
        } else if let Some(ie) = any.downcast_ref::<InfixExpression>() {
            self.count_expr_ref(&ie.left);
            self.count_expr_ref(&ie.right);
        } else if let Some(ce) = any.downcast_ref::<CallExpression>() {
            self.count_expr_ref(&ce.function);
            for arg in &ce.arguments {
                self.count_expr_ref(arg);
            }
        } else if let Some(ie) = any.downcast_ref::<IfExpression>() {
            self.count_expr_ref(&ie.condition);
            self.count_block_stmt(&ie.consequence);
            if let Some(alt) = &ie.alternative {
                self.ast_nodes += 1;
                self.count_stmt(alt.as_ref());
            }
        } else if let Some(ae) = any.downcast_ref::<ArrayLiteral>() {
            for el in &ae.elements {
                self.count_expr_ref(el);
            }
        } else if let Some(ie) = any.downcast_ref::<IndexExpression>() {
            self.count_expr_ref(&ie.left);
            self.count_expr_ref(&ie.index);
        } else if let Some(sl) = any.downcast_ref::<StructLiteral>() {
            for fv in &sl.fields {
                self.count_expr_ref(&fv.value);
            }
        } else if let Some(_) = any.downcast_ref::<Identifier>() {
        } else if let Some(_) = any.downcast_ref::<IntegerLiteral>() {
        } else if let Some(_) = any.downcast_ref::<FloatLiteral>() {
        } else if let Some(_) = any.downcast_ref::<StringLiteral>() {
        } else if let Some(_) = any.downcast_ref::<BooleanLiteral>() {
        }
    }

    pub fn from_mir(functions: &[MirFunction]) -> Self {
        let mut c = Self::default();
        c.functions = functions.len();
        for f in functions {
            c.basic_blocks += f.blocks.len();
            for b in &f.blocks {
                c.mir_instructions += b.instructions.len();
            }
        }
        c
    }

    pub fn from_arena(arena: &Arena<Node>) -> Self {
        let mut c = Self::default();
        c.arena_nodes = arena.len();
        c
    }
}
