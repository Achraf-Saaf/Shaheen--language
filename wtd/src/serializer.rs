// Serializer/Deserializer للشجرة النحوية (AST)
// يدعم التحويل إلى/from JSON للتخزين والنقل

use crate::ast::*;
use crate::semantic::{ShahinType, SemanticAnalyzer};

// ==================== JSON Serialization ====================

/// تحويل الشجرة إلى JSON
pub fn program_to_json(program: &Program) -> String {
    let mut json = String::from("{\n");
    json.push_str("  \"type\": \"Program\",\n");
    json.push_str("  \"statements\": [\n");
    
    for (i, stmt) in program.statements.iter().enumerate() {
        if i > 0 {
            json.push_str(",\n");
        }
        json.push_str(&indent(&statement_to_json(stmt.as_ref()), 2));
    }
    
    json.push_str("\n  ]\n");
    json.push_str("}");
    json
}

fn statement_to_json(stmt: &dyn Statement) -> String {
    let any = stmt.as_any();
    
    if let Some(vs) = any.downcast_ref::<VarStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"VarStatement\",\n");
        json.push_str(&format!("    \"name\": \"{}\",\n", vs.name.value));
        if let Some(ty) = &vs.var_type {
            json.push_str(&format!("    \"var_type\": \"{}\",\n", ty.value));
        }
        if let Some(val) = &vs.value {
            json.push_str("    \"value\": ");
            json.push_str(&expression_to_json(val.as_ref()));
        }
        json.push_str("\n  }");
        return json;
    }
    
    if let Some(es) = any.downcast_ref::<ExpressionStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"ExpressionStatement\",\n");
        if let Some(expr) = &es.expression {
            json.push_str("    \"expression\": ");
            json.push_str(&expression_to_json(expr.as_ref()));
        }
        json.push_str("\n  }");
        return json;
    }
    
    if let Some(fs) = any.downcast_ref::<FunctionStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"FunctionStatement\",\n");
        json.push_str(&format!("    \"name\": \"{}\",\n", fs.name.value));
        
        json.push_str("    \"parameters\": [");
        for (i, param) in fs.parameters.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            let mut p_json = format!("{{\"name\": \"{}\"", param.name.value);
            if let Some(ty) = &param.param_type {
                p_json.push_str(&format!(", \"type\": \"{}\"", ty.value));
            }
            p_json.push('}');
            json.push_str(&p_json);
        }
        json.push_str("],\n");
        if let Some(ret) = &fs.return_type {
            json.push_str(&format!("    \"return_type\": \"{}\",\n", ret.value));
        }
        
        json.push_str("    \"body\": ");
        json.push_str(&block_to_json(&fs.body));
        json.push_str("\n  }");
        return json;
    }
    
    if let Some(ps) = any.downcast_ref::<PrintStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"PrintStatement\",\n");
        json.push_str("    \"expression\": ");
        json.push_str(&expression_to_json(ps.expression.as_ref()));
        json.push_str("\n  }");
        return json;
    }
    
    if let Some(rs) = any.downcast_ref::<ReturnStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"ReturnStatement\",\n");
        if let Some(val) = &rs.return_value {
            json.push_str("    \"value\": ");
            json.push_str(&expression_to_json(val.as_ref()));
        }
        json.push_str("\n  }");
        return json;
    }
    
    if let Some(ss) = any.downcast_ref::<StructStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"StructStatement\",\n");
        json.push_str(&format!("    \"name\": \"{}\",\n", ss.name.value));
        json.push_str("    \"fields\": [\n");
        
        for (i, field) in ss.fields.iter().enumerate() {
            if i > 0 { json.push_str(",\n"); }
            json.push_str(&format!("      {{\"name\": \"{}\", \"type\": \"{}\"}}", 
                field.name.value, field.field_type.value));
        }
        json.push_str("\n    ]\n  }");
        return json;
    }
    
    if let Some(bs) = any.downcast_ref::<BlockStatement>() {
        return block_to_json(bs);
    }
    
    if let Some(for_stmt) = any.downcast_ref::<ForStatement>() {
        let mut json = String::from("{\n");
        json.push_str("    \"type\": \"ForStatement\",\n");
        json.push_str(&format!("    \"variable\": \"{}\",\n", for_stmt.variable.value));
        json.push_str("    \"start\": ");
        json.push_str(&expression_to_json(for_stmt.start.as_ref()));
        json.push_str(",\n    \"end\": ");
        json.push_str(&expression_to_json(for_stmt.end.as_ref()));
        json.push_str(",\n    \"body\": ");
        json.push_str(&block_to_json(&for_stmt.body));
        json.push_str("\n  }");
        return json;
    }
    
    format!("{{\"type\": \"{}\"}}", stmt.token_literal())
}

fn expression_to_json(expr: &dyn Expression) -> String {
    let any = expr.as_any();
    
    if let Some(id) = any.downcast_ref::<Identifier>() {
        return format!("{{\"type\": \"Identifier\", \"value\": \"{}\"}}", id.value);
    }
    
    if let Some(int) = any.downcast_ref::<IntegerLiteral>() {
        return format!("{{\"type\": \"IntegerLiteral\", \"value\": {}}}", int.value);
    }
    
    if let Some(float) = any.downcast_ref::<FloatLiteral>() {
        return format!("{{\"type\": \"FloatLiteral\", \"value\": {}}}", float.value);
    }
    
    if let Some(string) = any.downcast_ref::<StringLiteral>() {
        return format!("{{\"type\": \"StringLiteral\", \"value\": \"{}\"}}", 
            string.value.replace("\\", "\\\\").replace("\"", "\\\""));
    }
    
    if let Some(bool) = any.downcast_ref::<BooleanLiteral>() {
        return format!("{{\"type\": \"BooleanLiteral\", \"value\": {}}}", bool.value);
    }
    
    if let Some(infix) = any.downcast_ref::<InfixExpression>() {
        let left_json = expression_to_json(infix.left.as_ref());
        let right_json = expression_to_json(infix.right.as_ref());
        return format!(r#"{{"type": "InfixExpression", "operator": "{}", "left": {}, "right": {}}}"#, 
            infix.operator, left_json, right_json);
    }
    
    if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
        let right_json = expression_to_json(prefix.right.as_ref());
        return format!(r#"{{"type": "PrefixExpression", "operator": "{}", "right": {}}}"#, 
            prefix.operator, right_json);
    }
    
    if let Some(call) = any.downcast_ref::<CallExpression>() {
        let func_json = expression_to_json(call.function.as_ref());
        let mut json = format!(r#"{{"type": "CallExpression", "function": {},"#, func_json);
        json.push_str(" \"arguments\": [");
        for (i, arg) in call.arguments.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            json.push_str(&expression_to_json(arg.as_ref()));
        }
        json.push_str("]}");
        return json;
    }
    
    if let Some(arr) = any.downcast_ref::<ArrayLiteral>() {
        let mut json = String::from(r#"{"type": "ArrayLiteral", "#);
        json.push_str("\"elements\": [");
        for (i, elem) in arr.elements.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            json.push_str(&expression_to_json(elem.as_ref()));
        }
        json.push_str("]}");
        return json;
    }
    
    if let Some(sl) = any.downcast_ref::<StructLiteral>() {
        let mut json = format!(r#"{{"type": "StructLiteral", "struct_type": "{}","#, sl.struct_type.value);
        json.push_str(" \"fields\": [");
        for (i, field) in sl.fields.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            let val_json = expression_to_json(field.value.as_ref());
            json.push_str(&format!(r#"{{"name": "{}", "value": {}}}"#, field.name.value, val_json));
        }
        json.push_str("]}");
        return json;
    }
    
    if let Some(fa) = any.downcast_ref::<FieldAccess>() {
        let obj_json = expression_to_json(fa.object.as_ref());
        return format!(r#"{{"type": "FieldAccess", "object": {}, "field": "{}"}}"#, 
            obj_json, fa.field.value);
    }
    
    if let Some(idx) = any.downcast_ref::<IndexExpression>() {
        let left_json = expression_to_json(idx.left.as_ref());
        let index_json = expression_to_json(idx.index.as_ref());
        return format!(r#"{{"type": "IndexExpression", "left": {}, "index": {}}}"#, 
            left_json, index_json);
    }
    
    if let Some(slice) = any.downcast_ref::<SliceExpression>() {
        let array_json = expression_to_json(slice.array.as_ref());
        let mut json = format!(r#"{{"type": "SliceExpression", "array": {},"#, array_json);
        if let Some(start) = &slice.start {
            json.push_str(" \"start\": ");
            json.push_str(&expression_to_json(start.as_ref()));
        }
        if let Some(end) = &slice.end {
            json.push_str(", \"end\": ");
            json.push_str(&expression_to_json(end.as_ref()));
        }
        json.push_str("}");
        return json;
    }
    
    if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
        let cond_json = expression_to_json(if_expr.condition.as_ref());
        let cons_json = block_to_json(&if_expr.consequence);
        let mut json = format!(r#"{{"type": "IfExpression", "condition": {}, "consequence": {}"#,
            cond_json, cons_json);
        if let Some(alt) = &if_expr.alternative {
            json.push_str(", \"alternative\": ");
            json.push_str(&statement_to_json(alt.as_ref()));
        }
        json.push_str("}");
        return json;
    }
    
    if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
        let cond_json = expression_to_json(while_expr.condition.as_ref());
        let body_json = block_to_json(&while_expr.body);
        return format!(r#"{{"type": "WhileExpression", "condition": {}, "body": {}}}"#,
            cond_json, body_json);
    }
    
    if let Some(repeat_expr) = any.downcast_ref::<RepeatExpression>() {
        let count_json = expression_to_json(repeat_expr.count.as_ref());
        let body_json = block_to_json(&repeat_expr.body);
        return format!(r#"{{"type": "RepeatExpression", "count": {}, "body": {}}}"#,
            count_json, body_json);
    }
    
    if let Some(func) = any.downcast_ref::<FunctionLiteral>() {
        let mut json = String::from(r#"{"type": "FunctionLiteral", "#);
        json.push_str("\"parameters\": [");
        for (i, param) in func.parameters.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            // FunctionLiteral has Vec<Identifier> for parameters
            let p_json = format!("{{\"name\": \"{}\"}}", param.value);
            json.push_str(&p_json);
        }
        json.push_str("], ");
        json.push_str("\"return_type\": ");
        if let Some(rt) = &func.return_type {
            json.push_str(&format!("\"{}\"", rt.value));
        } else {
            json.push_str("null");
        }
        json.push_str(", ");
        json.push_str("\"body\": ");
        json.push_str(&block_to_json(&func.body));
        json.push_str("}");
        return json;
    }
    
    if let Some(mc) = any.downcast_ref::<MethodCall>() {
        let obj_json = expression_to_json(mc.object.as_ref());
        let mut json = format!(r#"{{"type": "MethodCall", "object": {},"#, obj_json);
        json.push_str(" \"method\": \"");
        json.push_str(&mc.method.value);
        json.push_str("\", \"arguments\": [");
        for (i, arg) in mc.arguments.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            json.push_str(&expression_to_json(arg.as_ref()));
        }
        json.push_str("]}");
        return json;
    }
    
    if let Some(try_catch) = any.downcast_ref::<TryCatchExpression>() {
        let try_json = block_to_json(&try_catch.try_block);
        let catch_json = block_to_json(&try_catch.catch_block);
        return format!(r#"{{"type": "TryCatchExpression", "try_block": {}, "catch_var": "{}", "catch_block": {}}}"#,
            try_json, try_catch.catch_var.value, catch_json);
    }
    
    if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
        let matched_json = expression_to_json(match_expr.expression.as_ref());
        let mut json = format!(r#"{{"type": "MatchExpression", "expression": {},"#, matched_json);
        json.push_str(" \"arms\": [");
        for (i, arm) in match_expr.arms.iter().enumerate() {
            if i > 0 { json.push_str(", "); }
            let pat_json = expression_to_json(arm.pattern.as_ref());
            let cons_json = expression_to_json(arm.consequence.as_ref());
            json.push_str(&format!(r#"{{"pattern": {}, "consequence": {}}}"#, pat_json, cons_json));
        }
        json.push_str("]}");
        return json;
    }
    
    if let Some(block_expr) = any.downcast_ref::<BlockExpression>() {
        return block_to_json(&block_expr.block);
    }
    
    // Fallback
    format!("{{\"type\": \"{}\"}}", expr.token_literal())
}

fn block_to_json(block: &BlockStatement) -> String {
    let mut json = String::from("{\n");
    json.push_str("      \"type\": \"BlockStatement\",\n");
    json.push_str("      \"statements\": [\n");
    
    for (i, stmt) in block.statements.iter().enumerate() {
        if i > 0 { json.push_str(",\n"); }
        json.push_str(&indent(&statement_to_json(stmt.as_ref()), 8));
    }
    
    json.push_str("\n      ]\n    }");
    json
}

fn indent(s: &str, spaces: usize) -> String {
    let prefix = " ".repeat(spaces);
    let mut result = String::new();
    for line in s.lines() {
        result.push_str(&prefix);
        result.push_str(line);
        result.push('\n');
    }
    result.trim_end().to_string()
}

// ==================== Type Information ====================

/// إضافة معلومات النوع إلى الشجرة
pub fn annotate_types(program: &Program) {
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(program);
}

/// تحويل نوع الشاهين إلى نص
pub fn type_to_string(ty: &ShahinType) -> String {
    ty.to_string()
}

// ==================== AST Statistics ====================

/// إحصائيات الشجرة
pub struct ASTStats {
    pub statement_count: usize,
    pub expression_count: usize,
    pub function_count: usize,
    pub struct_count: usize,
    pub variable_count: usize,
    pub depth: usize,
}

impl ASTStats {
    pub fn analyze(program: &Program) -> Self {
        let mut stats = Self {
            statement_count: 0,
            expression_count: 0,
            function_count: 0,
            struct_count: 0,
            variable_count: 0,
            depth: 0,
        };
        
        for stmt in &program.statements {
            count_statement(stmt.as_ref(), &mut stats, 1);
        }
        
        stats
    }
}

fn count_statement(stmt: &dyn Statement, stats: &mut ASTStats, depth: usize) {
    stats.statement_count = stats.statement_count.max(stats.statement_count.saturating_add(depth));
    stats.depth = stats.depth.max(depth);
    
    let any = stmt.as_any();
    
    if any.downcast_ref::<FunctionStatement>().is_some() {
        stats.function_count += 1;
    }
    
    if any.downcast_ref::<StructStatement>().is_some() {
        stats.struct_count += 1;
    }
    
    if any.downcast_ref::<VarStatement>().is_some() {
        stats.variable_count += 1;
    }
    
    if let Some(block) = any.downcast_ref::<BlockStatement>() {
        for s in &block.statements {
            count_statement(s.as_ref(), stats, depth + 1);
        }
    }
    
    if let Some(es) = any.downcast_ref::<ExpressionStatement>() {
        if let Some(expr) = &es.expression {
            count_expression(expr.as_ref(), stats, depth + 1);
        }
    }
}

fn count_expression(expr: &dyn Expression, stats: &mut ASTStats, depth: usize) {
    stats.expression_count += 1;
    stats.depth = stats.depth.max(depth);
    
    let any = expr.as_any();
    
    if let Some(infix) = any.downcast_ref::<InfixExpression>() {
        count_expression(infix.left.as_ref(), stats, depth + 1);
        count_expression(infix.right.as_ref(), stats, depth + 1);
    }
    
    if let Some(prefix) = any.downcast_ref::<PrefixExpression>() {
        count_expression(prefix.right.as_ref(), stats, depth + 1);
    }
    
    if let Some(call) = any.downcast_ref::<CallExpression>() {
        count_expression(call.function.as_ref(), stats, depth + 1);
        for arg in &call.arguments {
            count_expression(arg.as_ref(), stats, depth + 1);
        }
    }
    
    if let Some(arr) = any.downcast_ref::<ArrayLiteral>() {
        for elem in &arr.elements {
            count_expression(elem.as_ref(), stats, depth + 1);
        }
    }
    
    if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
        count_expression(if_expr.condition.as_ref(), stats, depth + 1);
        for s in &if_expr.consequence.statements {
            count_statement(s.as_ref(), stats, depth + 1);
        }
        if let Some(alt) = &if_expr.alternative {
            count_statement(alt.as_ref(), stats, depth + 1);
        }
    }
    
    if let Some(while_expr) = any.downcast_ref::<WhileExpression>() {
        count_expression(while_expr.condition.as_ref(), stats, depth + 1);
        for s in &while_expr.body.statements {
            count_statement(s.as_ref(), stats, depth + 1);
        }
    }
    
    // Handle Match and Block expressions
    if let Some(match_expr) = any.downcast_ref::<MatchExpression>() {
        count_expression(match_expr.expression.as_ref(), stats, depth + 1);
        for arm in &match_expr.arms {
            count_expression(arm.pattern.as_ref(), stats, depth + 1);
            count_expression(arm.consequence.as_ref(), stats, depth + 1);
        }
    }
    
    if let Some(block_expr) = any.downcast_ref::<BlockExpression>() {
        for s in &block_expr.block.statements {
            count_statement(s.as_ref(), stats, depth + 1);
        }
    }
}

// ==================== Validation ====================

/// التحقق من صحة الشجرة
pub fn validate_ast(program: &Program) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    
    for stmt in &program.statements {
        validate_statement(stmt.as_ref(), &mut errors);
    }
    
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn validate_statement(stmt: &dyn Statement, errors: &mut Vec<String>) {
    let any = stmt.as_any();
    
    // التحقق من المتغيرات
    if let Some(vs) = any.downcast_ref::<VarStatement>() {
        if vs.name.value.is_empty() {
            errors.push("متغير باسم فارغ".to_string());
        }
        if vs.value.is_none() {
            errors.push(format!("المتغير {} ليس له قيمة مخصصة", vs.name.value));
        }
    }
    
    // التحقق من الدوال
    if let Some(fs) = any.downcast_ref::<FunctionStatement>() {
        if fs.name.value.is_empty() {
            errors.push("دالة باسم فارغ".to_string());
        }
        if fs.body.statements.is_empty() {
            errors.push(format!("الدالة {} جسمها فارغ", fs.name.value));
        }
    }
    
    // التحقق من الهياكل
    if let Some(ss) = any.downcast_ref::<StructStatement>() {
        if ss.name.value.is_empty() {
            errors.push("هيكل باسم فارغ".to_string());
        }
        if ss.fields.is_empty() {
            errors.push(format!("الهيكل {} ليس له حقول", ss.name.value));
        }
    }
    
    // التحقق من التعبيرات
    if let Some(es) = any.downcast_ref::<ExpressionStatement>() {
        if let Some(expr) = &es.expression {
            validate_expression(expr.as_ref(), errors);
        }
    }
}

fn validate_expression(expr: &dyn Expression, errors: &mut Vec<String>) {
    let any = expr.as_any();
    
    if let Some(call) = any.downcast_ref::<CallExpression>() {
        let func_name = call.function.string();
        if func_name.is_empty() {
            errors.push("استدعاء دالة بدون اسم".to_string());
        }
    }
    
    if let Some(infix) = any.downcast_ref::<InfixExpression>() {
        if infix.operator.is_empty() {
            errors.push("تعبير ثنائي بدون عامل".to_string());
        }
        validate_expression(infix.left.as_ref(), errors);
        validate_expression(infix.right.as_ref(), errors);
    }
}
