import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''            // Structs/Enums - check if they have heap fields
            ShahinType::Struct(name, fields) => {
                // Check if struct name indicates heap allocation
                // or has heap-allocated fields
                if name.contains("String") || name.contains("Vec") || name.contains("Box") {
                    return true;
                }
                // Check each field
                for (_, field_ty) in fields {
                    if needs_drop_field(&field_ty, semantic) {
                        return true;
                    }
                }
                false
            }'''
new = '''            // Structs/Enums - a type that owns anything needs a drop.
            //
            // The field list must come from the authority's registry: a
            // `Struct(name, [])` converted back from a TypeId carries the name
            // but no fields, so walking this `ShahinType` alone claims "owns
            // nothing" for a struct whose text field is heap data — and the
            // value is then never destroyed. A struct whose fields cannot be
            // reached at all fails closed (owns, so it is destroyed).
            ShahinType::Struct(name, fields) => {
                if name.contains("String") || name.contains("Vec") || name.contains("Box") {
                    return true;
                }
                let declared = semantic.get_struct(name);
                let registry_fields: Vec<ShahinType> = declared
                    .as_ref()
                    .map(|list| list.iter().map(|(_, ty)| ty.clone()).collect())
                    .unwrap_or_default();
                for field_ty in registry_fields.iter() {
                    if needs_drop_field(field_ty, semantic) {
                        return true;
                    }
                }
                if registry_fields.is_empty() && fields.is_empty() {
                    // No field list anywhere: treat as owning (fail closed).
                    return true;
                }
                // The copied list is authoritative when the registry is empty.
                fields
                    .iter()
                    .any(|(_, field_ty)| needs_drop_field(field_ty, semantic))
            }'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
