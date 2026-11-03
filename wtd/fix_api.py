import sys

PATH = 'src/semantic_arena.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')


def replace_once(old, new, label):
    global text
    n = text.count(old)
    if n != 1:
        print(f'ABORT {label}: {n} matches')
        sys.exit(2)
    text = text.replace(old, new)
    print(f'ok {label}')


marker = '\u0646\u0633\u062e_\u0645\u0628\u0627\u0634\u0631'  # نسخ_مباشر

replace_once(
    '''    /// The opt-in Copy marker trait (spec 04_ownership.md \u00a74.1). Only a struct
    /// that implements it can ever be classified Copy.
    pub const COPY_MARKER_TRAIT: &'static str = "\\u{646}\\u{633}\\u{62e}_\\u{645}\\u{628}\\u{627}\\u{634}\\u{631}";

    fn is_copy_marker_trait(trait_name: &str) -> bool {
        crate::trait_checker::normalize_arabic_name(trait_name) == Self::COPY_MARKER_TRAIT
    }

    /// Struct symbols that implement the opt-in Copy marker `''' + marker + '''`.
    ///
    /// Kept separate from `trait_impls` because the arena only records impls
    /// that carry methods, while a marker impl is typically method-less. It is
    /// a registry, not an authority over type identity: it only decides whether
    /// the `Struct` Copy arm may fire.
    pub copy_marker_types: std::collections::HashSet<SymbolId>,

    /// Record (or re-assert) that `struct_name` implements `''' + marker + '''`.''',
    '''    fn is_copy_marker_trait(trait_name: &str) -> bool {
        crate::trait_checker::normalize_arabic_name(trait_name) == COPY_MARKER_TRAIT
    }

    /// Record (or re-assert) that `struct_name` implements `''' + marker + '''`.''',
    'api block cleanup',
)

replace_once(
    '''    /// ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): struct symbols that
    /// implement the opt-in Copy marker `''' + marker + '''`. A struct is Copy only if
    /// it is in this set AND all of its fields are Copy.
    pub copy_marker_types: std::collections::HashSet<SymbolId>,''',
    '''    /// ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): struct symbols that
    /// implement the opt-in Copy marker `''' + marker + '''`. A struct is Copy only if
    /// it is in this set AND all of its fields are Copy.
    ///
    /// Kept separate from `trait_impls` because the arena only records impls
    /// that carry methods, while a marker impl is typically method-less. It is
    /// a registry, not an authority over type identity: it only decides whether
    /// the `Struct` Copy arm may fire.
    pub copy_marker_types: std::collections::HashSet<SymbolId>,''',
    'field doc',
)

replace_once(
    'pub struct SemanticArena {',
    '''/// The opt-in Copy marker trait (spec 04_ownership.md \u00a74.1). Only a struct
/// that implements it can ever be classified Copy.
pub const COPY_MARKER_TRAIT: &str = "''' + marker + '''";

pub struct SemanticArena {''',
    'marker constant',
)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('written')
