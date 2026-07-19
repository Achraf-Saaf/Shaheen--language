import os

files = [
    "compiler/token.sha",
    "compiler/span.sha",
    "compiler/diagnostic.sha",
    "compiler/lexer_state.sha",
    "compiler/token_stream.sha",
    "compiler/lexer.sha",
    "compiler/ast.sha",
    "compiler/parser/precedence.sha",
    "compiler/parser/diagnostics.sha",
    "compiler/parser/type_parser.sha",
    "compiler/parser/pattern.sha",
    "compiler/parser/expression.sha",
    "compiler/parser/statement.sha",
    "compiler/parser/parser.sha",
    "compiler/ast_printer.sha",
    "compiler/ast_validator.sha",
    "compiler/self_host.sha"
]

output_lines = []
for f in files:
    with open(f, 'r', encoding='utf-8') as file:
        lines = file.readlines()
        for line in lines:
            if line.startswith("استورد "):
                continue
            if line.startswith("خارجي دالة "):
                if "قيمة_نص_المفردة" not in line:
                    continue
            output_lines.append(line.rstrip('\n'))
    output_lines.append("")

with open("compiler/combined_self_host.sha", 'w', encoding='utf-8') as f:
    f.write("\n".join(output_lines))

print("Regenerated combined_self_host.sha")
