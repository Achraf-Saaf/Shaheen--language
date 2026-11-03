import sys

PATH = 'src/semantic_arena.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('    fn collect_borrow_facts_ast(&mut self, stmt: &dyn crate::ast::Statement) {')
end = text.find('    /// Path B: canonical `FactId` for a transfer-host source expression, looked', start)
if start < 0 or end < 0:
    print('ABORT', start, end)
    sys.exit(2)

block = '''    fn collect_borrow_facts_ast(&mut self, stmt: &dyn crate::ast::Statement) {
        use crate::ast::*;
        let any = stmt.as_any();
        if let Some(b) = any.downcast_ref::<BlockStatement>() {
            for s in &b.statements {
                self.collect_borrow_facts_ast(s.as_ref());
            }
            return;
        }
        if let Some(v) = any.downcast_ref::<VarStatement>() {
            if let Some(value) = &v.value {
                self.collect_borrow_facts_expr(value.as_ref());
            }
            return;
        }
        if let Some(c) = any.downcast_ref::<ConstStatement>() {
            if let Some(value) = &c.value {
                self.collect_borrow_facts_expr(value.as_ref());
            }
            return;
        }
        if let Some(r) = any.downcast_ref::<ReturnStatement>() {
            if let Some(value) = r.return_value.as_ref() {
                self.collect_borrow_facts_expr(value.as_ref());
            }
            return;
        }
        if let Some(e) = any.downcast_ref::<ExpressionStatement>() {
            if let Some(expr) = &e.expression {
                self.collect_borrow_facts_expr(expr.as_ref());
            }
            return;
        }
        if let Some(f) = any.downcast_ref::<FunctionDeclaration>() {
            self.collect_borrow_facts_ast(f.body.as_ref());
            return;
        }
        if let Some(f) = any.downcast_ref::<FunctionStatement>() {
            self.collect_borrow_facts_ast(&f.body);
            return;
        }
        if let Some(if_stmt) = any.downcast_ref::<IfStatement>() {
            self.collect_borrow_facts_expr(if_stmt.condition.as_ref());
            self.collect_borrow_facts_ast(&if_stmt.consequence);
            if let Some(alt) = &if_stmt.alternative {
                self.collect_borrow_facts_ast(alt.as_ref());
            }
            return;
        }
        if let Some(w) = any.downcast_ref::<WhileStatement>() {
            self.collect_borrow_facts_expr(w.condition.as_ref());
            self.collect_borrow_facts_ast(&w.body);
            return;
        }
        if let Some(f) = any.downcast_ref::<ForStatement>() {
            self.collect_borrow_facts_expr(f.start.as_ref());
            self.collect_borrow_facts_expr(f.end.as_ref());
            self.collect_borrow_facts_ast(&f.body);
            return;
        }
        if let Some(l) = any.downcast_ref::<LoopExpression>() {
            self.collect_borrow_facts_ast(&l.body);
            return;
        }
        if let Some(p) = any.downcast_ref::<PrintStatement>() {
            self.collect_borrow_facts_expr(p.expression.as_ref());
        }
    }

    fn collect_borrow_facts_expr(&mut self, expr: &dyn crate::ast::Expression) {
        use crate::ast::*;
        let any = expr.as_any();
        if let Some(reference) = any.downcast_ref::<ReferenceExpression>() {
            let target = reference.expression.as_ref();
            let target_is_place = target.as_any().is::<Identifier>()
                || target.as_any().is::<FieldAccess>();
            if target_is_place {
                if let Some(span) = Self::place_ast_span(target) {
                    // One fact per source borrow; the carrier asks by span.
                    let already = self.borrow_facts.iter().any(|fact| {
                        let recorded = self.source_spans.get(fact.span);
                        recorded.start_line == span.start.0 as usize
                            && recorded.end_line == span.end.0 as usize
                            && recorded.file_id.0 == span.file.0 as usize
                    });
                    if !already {
                        let kind = if reference.is_mutable {
                            crate::mir::BorrowKind::Mutable
                        } else {
                            crate::mir::BorrowKind::Shared
                        };
                        let span_id = self.source_spans.alloc(crate::intern::Span::new(
                            span.start.0 as usize,
                            0,
                            span.end.0 as usize,
                            0,
                            span.file,
                        ));
                        let types = std::mem::take(&mut self.ast_local_type_scopes);
                        let ty = self
                            .resolve_place_type_id_ast(target, &types)
                            .unwrap_or(TypeId(0));
                        self.ast_local_type_scopes = types;
                        self.borrow_facts.push(BorrowFact {
                            source: NodeId(0),
                            target: NodeId(0),
                            kind,
                            span: span_id,
                            ty,
                        });
                    }
                }
            }
            self.collect_borrow_facts_expr(target);
            return;
        }
        if let Some(inf) = any.downcast_ref::<InfixExpression>() {
            self.collect_borrow_facts_expr(inf.left.as_ref());
            self.collect_borrow_facts_expr(inf.right.as_ref());
            return;
        }
        if let Some(call) = any.downcast_ref::<CallExpression>() {
            self.collect_borrow_facts_expr(call.function.as_ref());
            for a in &call.arguments {
                self.collect_borrow_facts_expr(a.as_ref());
            }
            return;
        }
        if let Some(fa) = any.downcast_ref::<FieldAccess>() {
            self.collect_borrow_facts_expr(fa.object.as_ref());
            return;
        }
        if let Some(p) = any.downcast_ref::<PrefixExpression>() {
            self.collect_borrow_facts_expr(p.right.as_ref());
            return;
        }
        if let Some(sl) = any.downcast_ref::<StructLiteral>() {
            for f in &sl.fields {
                self.collect_borrow_facts_expr(f.value.as_ref());
            }
            return;
        }
        if let Some(ix) = any.downcast_ref::<IndexExpression>() {
            self.collect_borrow_facts_expr(ix.left.as_ref());
            self.collect_borrow_facts_expr(ix.index.as_ref());
            return;
        }
        if let Some(ie) = any.downcast_ref::<IfExpression>() {
            self.collect_borrow_facts_expr(ie.condition.as_ref());
            self.collect_borrow_facts_ast(&ie.consequence);
            if let Some(alt) = &ie.alternative {
                self.collect_borrow_facts_ast(alt.as_ref());
            }
        }
    }

'''
text = text[:start] + block + text[end:]

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('rewrote borrow walk')
