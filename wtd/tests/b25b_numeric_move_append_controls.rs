//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.



use std::collections::HashMap;

use std::fs;

use std::path::PathBuf;

use std::process::{Command, Output};



use shahin::intern::{NodeId, SpanId, SymbolId};

use shahin::mir::{

    BorrowKind, Constant, InlineAsmOperand, Instruction, Location, MirFunction, MirMoveRecord,

    Mutability, Operand, Place, Projection, Rvalue, Terminator,

};

use shahin::ownership_gate::{

    CanonicalBorrowTable, CanonicalMoveTable, GateReport, MoveTransferClass, ObligationStatus,

    OwnershipForward, OwnershipInput, OGA_MOVE,

};

use shahin::semantic_arena::{FactId, MoveFact};

use shahin::type_id::{make_compiler_type_id, CompilerTypeId};

use shahin::type_properties::TypePropertyMap;



const BASIC: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    اطبع(مصفوفة_طول(م))

    أرجع 0

}

"#;



const FOLDED: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    مصفوفه_اضف_نقل(م, ق)

    اطبع(م[2])

    اطبع(مصفوفة_طول(م))

    أرجع 0

}

"#;



const REPEATED: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير أ = 30

    متغير ب = 40

    مصفوفة_أضف_نقل(م, أ)

    مصفوفة_أضف_نقل(م, ب)

    اطبع(م[2])

    اطبع(م[3])

    اطبع(مصفوفة_طول(م))

    أرجع 0

}

"#;



const PARAMETER: &str = r#"دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    مصفوفة_أضف_نقل(م, ق)

    أرجع م[2]

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const ONE_ARGUMENT: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    مصفوفة_أضف_نقل(م)

    أرجع 0

}

"#;



const THREE_ARGUMENTS: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    مصفوفة_أضف_نقل(م, ق, 8)

    أرجع 0

}

"#;



const STRING_SOURCE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = "30"

    مصفوفة_أضف_نقل(م, ق)

    أرجع 0

}

"#;



const STRING_ARRAY: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<نص> = ["أ"]

    متغير ق = 30

    مصفوفة_أضف_نقل(م, ق)

    أرجع 0

}

"#;



const LITERAL_SOURCE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    مصفوفة_أضف_نقل(م, 30)

    أرجع 0

}

"#;



const INDEXED_SOURCE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    مصفوفة_أضف_نقل(م, م[0])

    أرجع 0

}

"#;



const COMPUTED_SOURCE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    مصفوفة_أضف_نقل(م, ق + 1)

    أرجع 0

}

"#;



const SOURCE_REUSE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    مصفوفة_أضف_نقل(م, ق)

    اطبع(ق)

    أرجع 0

}

"#;



const PARAMETER_SOURCE_REUSE: &str = r#"دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    مصفوفة_أضف_نقل(م, ق)

    اطبع(ق)

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const DOUBLE_MOVE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    مصفوفة_أضف_نقل(م, ق)

    مصفوفة_أضف_نقل(م, ق)

    أرجع 0

}

"#;



const PARAMETER_DOUBLE_MOVE: &str = r#"دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    مصفوفة_أضف_نقل(م, ق)

    مصفوفة_أضف_نقل(م, ق)

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const LIVE_SOURCE_BORROW: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير س = &ق

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*س)

    أرجع 0

}

"#;



const BORROW_BEFORE_MOVE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير س = &ق

    اطبع(*س)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    أرجع 0

}

"#;



const DEAD_BORROW_ALIAS_BEFORE_MOVE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ر = &ق

    متغير س = ر

    اطبع(*ر)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    أرجع 0

}

"#;



const PARAMETER_LIVE_SOURCE_BORROW_ALIAS: &str = r#"دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ر = &ق

    متغير س = ر

    اطبع(*ر)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*س)

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const NESTED_SOURCE_BORROW: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ق = 30

    متغير ر = &ق

    متغير س = &ر

    مصفوفة_أضف_نقل(م, ق)

    اطبع(**س)

    أرجع 0

}

"#;



const PARAMETER_NESTED_SOURCE_BORROW: &str = r#"دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ر = &ق

    متغير س = &ر

    مصفوفة_أضف_نقل(م, ق)

    اطبع(**س)

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const DERIVED_NESTED_SOURCE_BORROW: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ق = 30

    متغير ر = &ق

    متغير س = *(&ر)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(**س)

    أرجع 0

}

"#;



const DEEP_NESTED_SOURCE_BORROW: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ق = 30

    متغير ر = &ق

    متغير س = &ر

    متغير ت = &س

    مصفوفة_أضف_نقل(م, ق)

    اطبع(***ت)

    أرجع 0

}

"#;



const RETURNED_SOURCE_BORROW: &str = r#"دالة هوية(س: &عدد) -> &عدد {

    أرجع س

}



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ق = 30

    متغير ر = هوية(&ق)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*ر)

    أرجع 0

}

"#;



const PARAMETER_RETURNED_SOURCE_BORROW: &str = r#"دالة هوية(س: &عدد) -> &عدد {

    أرجع س

}



دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ر = هوية(&ق)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*ر)

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const PROJECTED_SOURCE_BORROW: &str = r#"هيكل حامل { مرجع: &عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير ق = 30

    متغير آخر = 0

    متغير ح = حامل { مرجع: &آخر }

    ح.مرجع = &ق

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*ح.مرجع)

    أرجع 0

}

"#;



const RAW_POINTER_FIELD_SOURCE_BORROW: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ص: مؤشر<عدد>

    {

        متغير ح: حامل

        ح.ع = &ق

        ص = ح.ع

    }

    مصفوفة_أضف_نقل(م, ق)

    غير_آمن { اطبع(*ص) }

    أرجع 0

}

"#;



const PARAMETER_RAW_POINTER_FIELD_SOURCE_BORROW: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ص: مؤشر<عدد>

    {

        متغير ح: حامل

        ح.ع = &ق

        ص = ح.ع

    }

    مصفوفة_أضف_نقل(م, ق)

    غير_آمن { اطبع(*ص) }

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const RAW_POINTER_FIELD_BORROW_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ص: مؤشر<عدد>

    {

        متغير ح: حامل

        ح.ع = &ق

        ص = ح.ع

    }

    غير_آمن { اطبع(*ص) }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_NUMERIC_COPY_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ص: مؤشر<عدد>

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        ص = ح.ع

    }

    غير_آمن { نسخة = *ص }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_NUMERIC_FIELD_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد>, قيمة: عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ح: حامل

    ح.ع = &ق

    ح.قيمة = 7

    متغير نسخة = ح.قيمة

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد>, قيمة: عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        ح.قيمة = عنوان

        نسخة = ح.قيمة

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const PARAMETER_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد>, قيمة: عدد }



دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        ح.قيمة = عنوان

        نسخة = ح.قيمة

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}



دالة رئيسية() -> عدد {

    اطبع(احسب(30))

    أرجع 0

}

"#;



const NESTED_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING: &str = r#"هيكل داخلي { قيمة: عدد }

هيكل حامل { ع: مؤشر<عدد>, داخلي: داخلي }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        ح.داخلي = داخلي { قيمة: عنوان }

        نسخة = ح.داخلي.قيمة

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const COPIED_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد>, قيمة: عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        ح.قيمة = عنوان

        متغير ح2 = ح

        نسخة = ح2.قيمة

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const POINTER_BIT_NUMERIC_FIELD_OVERWRITTEN_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد>, قيمة: عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ح: حامل

    ح.ع = &ق

    متغير ص: مؤشر<عدد>

    ص = ح.ع

    متغير عنوان = 0

    عنوان = ص كـ_غير_آمن عدد

    ح.قيمة = عنوان

    ح.قيمة = 7

    متغير نسخة = ح.قيمة

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_FIELD_CALL_ESCAPE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة مرر_مؤشر(ص: مؤشر<عدد>) -> عدد {

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ص: مؤشر<عدد>

    {

        متغير ح: حامل

        ح.ع = &ق

        ص = ح.ع

    }

    مرر_مؤشر(ص)

    مصفوفة_أضف_نقل(م, ق)

    أرجع 0

}

"#;



const POINTER_BIT_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير عنوان = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        عنوان = ص كـ_غير_آمن عدد

    }

    ق = عنوان

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const PARAMETER_POINTER_BIT_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير عنوان = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        عنوان = ص كـ_غير_آمن عدد

    }

    ق = عنوان

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}



دالة رئيسية() -> عدد {

    اطبع(احسب(30))

    أرجع 0

}

"#;



const UNRELATED_POINTER_BIT_SOURCE_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير س = 7

    متغير عنوان = 0

    {

        متغير ح: حامل

        ح.ع = &س

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        عنوان = ص كـ_غير_آمن عدد

    }

    ق = عنوان

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const CALL_STORED_SOURCE_BORROW: &str = r#"هيكل حامل { مرجع: &عدد }



دالة خزن_مرجع(ح: &mut حامل, ر: &عدد) -> عدد {

    ح.مرجع = ر

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير آخر = 7

    متغير ح = حامل { مرجع: &آخر }

    متغير ق = 30

    متغير ر = &ق

    خزن_مرجع(&mut ح, ر)

    متغير س = ح.مرجع

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*س)

    أرجع 0

}

"#;



const VOID_CALL_STORED_SOURCE_BORROW: &str = r#"هيكل حامل { مرجع: &عدد }



دالة خزن_مرجع(ح: &mut حامل, ر: &عدد) {

    ح.مرجع = ر

}



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير آخر = 7

    متغير ح = حامل { مرجع: &آخر }

    متغير ق = 30

    متغير ر = &ق

    خزن_مرجع(&mut ح, ر)

    متغير س = ح.مرجع

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*س)

    أرجع 0

}

"#;



const PARAMETER_CALL_STORED_SOURCE_BORROW: &str = r#"هيكل حامل { مرجع: &عدد }



دالة خزن_مرجع(ح: &mut حامل, ر: &عدد) -> عدد {

    ح.مرجع = ر

    أرجع 0

}



دالة احسب(ق: عدد) -> عدد {

    متغير م: مصفوفة<عدد> = [10]

    متغير آخر = 7

    متغير ح = حامل { مرجع: &آخر }

    متغير ر = &ق

    خزن_مرجع(&mut ح, ر)

    متغير س = ح.مرجع

    مصفوفة_أضف_نقل(م, ق)

    اطبع(*س)

    أرجع 0

}



دالة رئيسية() -> عدد {

    متغير قيمة = 30

    اطبع(احسب(قيمة))

    أرجع 0

}

"#;



const DEREF_LOAD_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير س = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        متغير ر = &عنوان

        س = *ر

    }

    مصفوفة_أضف_نقل(م, ق)

    غير_آمن {

        متغير ص2: مؤشر<عدد>

        ص2 = س كـ_غير_آمن مؤشر<عدد>

        اطبع(*ص2)

    }

    أرجع 0

}

"#;



const DEREF_STORE_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير س = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        متغير ر = &متحرك س

        *ر = عنوان

    }

    مصفوفة_أضف_نقل(م, ق)

    غير_آمن {

        متغير ص2: مؤشر<عدد>

        ص2 = س كـ_غير_آمن مؤشر<عدد>

        اطبع(*ص2)

    }

    أرجع 0

}

"#;



const DEREF_MUTABLE_SOURCE_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد>, قيمة: عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير وسيط = 0

    متغير نسخة = 0

    {

        متغير ص = &متحرك وسيط

        متغير ح: حامل

        ح.ع = &ق

        متغير صق: مؤشر<عدد>

        صق = ح.ع

        متغير عنوان = 0

        عنوان = صق كـ_غير_آمن عدد;

        *ص = عنوان

        نسخة = *ص

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const REFERENCE_READ_BEFORE_MOVE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير س = 0

    {

        متغير ر = &ق

        س = *ر

    }

    اطبع(س)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    أرجع 0

}

"#;



const ALIAS_DESTINATION: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ن = مصفوفة_أضف(م, 30)

    متغير ق = 40

    مصفوفة_أضف_نقل(ن, ق)

    أرجع 0

}

"#;



const VOID_BINDING: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير ن = مصفوفة_أضف_نقل(م, ق)

    أرجع 0

}

"#;



const RAW_SYMBOL: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    shahin_array_push_move(م, ق, 8)

    أرجع 0

}

"#;



const CROSS_BLOCK_COPIED_REFERENCE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        متغير ر = &عنوان

        متغير س = ر

        إذا (مصفوفة_طول(م) > 0) {

            نسخة = *س

        }

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const DIVERGENT_REFERENCE_JOIN: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة: عدد = 0

    متغير نظيف = 40

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        متغير عنوان = 0

        عنوان = ص كـ_غير_آمن عدد

        متغير س = إذا (مصفوفة_طول(م) > 0) {

            &عنوان

        } غير {

            &نظيف

        }

        نسخة = *س ك عدد

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const RAW_POINTER_FIELD_TARGET_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ص: مؤشر<عدد>

        متغير عنوان = 0

        {

            متغير ح: حامل

            ح.ع = &ق

            ص = ح.ع

            عنوان = ص كـ_غير_آمن عدد

        }

        ق = عنوان

        غير_آمن {

            إذا (مصفوفة_طول(م) > 0) {

                نسخة = *ص

            }

        }

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const RAW_POINTER_FIELD_READ_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        غير_آمن { نسخة = *ص }

    }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_DISTINCT_FIELD_TARGET_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد>, آخر: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير آخر = 40

    متغير نسخة = 0

    {

        متغير ص: مؤشر<عدد>

        متغير عنوان = 0

        {

            متغير ح: حامل

            ح.ع = &ق

            ح.آخر = &آخر

            ص = ح.ع

            عنوان = ص كـ_غير_آمن عدد

        }

        ق = عنوان

        غير_آمن {

            إذا (مصفوفة_طول(م) > 0) {

                نسخة = *ص

            }

        }

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const RAW_POINTER_DISTINCT_FIELD_READ_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد>, آخر: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير آخر = 40

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        ح.آخر = &آخر

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        غير_آمن { نسخة = *ص }

    }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_FIELD_REASSIGNMENT_READ_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير آخر = 40

    متغير نسخة = 0

    {

        متغير ص: مؤشر<عدد>

        {

            متغير ح: حامل

            ح.ع = &ق

            ح.ع = &آخر

            ص = ح.ع

        }

        غير_آمن { نسخة = *ص }

    }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_STRUCT_CONSTRUCT_TARGET_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ص: مؤشر<عدد>

        متغير عنوان = 0

        {

            متغير ح: حامل

            ح.ع = &ق

            متغير صم = ح.ع

            ح = حامل { ع: صم }

            ص = ح.ع

            عنوان = ص كـ_غير_آمن عدد

        }

        ق = عنوان

        غير_آمن {

            إذا (مصفوفة_طول(م) > 0) {

                نسخة = *ص

            }

        }

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const RAW_POINTER_DIVERGENT_FIELD_JOIN: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير آخر = 40

    متغير نسخة = 0

    {

        متغير ص: مؤشر<عدد>

        متغير عنوان = 0

        {

            متغير ح: حامل

            ح.ع = &ق

            إذا (مصفوفة_طول(م) > 0) {

                ح.ع = &ق

            } وإلا {

                ح.ع = &آخر

            }

            ص = ح.ع

            عنوان = ص كـ_غير_آمن عدد

        }

        ق = عنوان

        غير_آمن {

            إذا (مصفوفة_طول(م) > 0) {

                نسخة = *ص

            }

        }

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const RAW_POINTER_SAME_FIELD_JOIN_READ_BEFORE_MOVE: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.ع = &ق

        إذا (مصفوفة_طول(م) > 0) {

            ح.ع = &ق

        } وإلا {

            ح.ع = &ق

        }

        متغير ص: مؤشر<عدد>

        ص = ح.ع

        غير_آمن { نسخة = *ص }

    }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const RAW_POINTER_CAST_COPY_TARGET_LAUNDERING: &str = r#"هيكل حامل { ع: مؤشر<عدد> }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ص: مؤشر<عدد>

        متغير س: مؤشر<عدد>

        متغير عنوان = 0

        {

            متغير ح: حامل

            ح.ع = &ق

            ص = ح.ع

            س = ص كـ_غير_آمن مؤشر<عدد>

            عنوان = س كـ_غير_آمن عدد

        }

        ق = عنوان

        غير_آمن {

            إذا (مصفوفة_طول(م) > 0) {

                نسخة = *س

            }

        }

    }

    ق = نسخة

    مصفوفة_أضف_نقل(م, ق)

    متغير عنوان2 = م[2]

    متغير ص2: مؤشر<عدد>

    ص2 = عنوان2 كـ_غير_آمن مؤشر<عدد>

    غير_آمن { اطبع(*ص2) }

    أرجع 0

}

"#;



const SAFE_REFERENCE_FIELD_READ_BEFORE_MOVE: &str = r#"هيكل حامل { مرجع: &عدد }



دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير ح: حامل

        ح.مرجع = &ق

        متغير س = ح.مرجع

        نسخة = *س

    }

    مصفوفة_أضف_نقل(م, ق)

    اطبع(نسخة)

    اطبع(م[2])

    أرجع 0

}

"#;



const SAME_REFERENCE_JOIN_READ_BEFORE_MOVE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير نسخة = 0

    {

        متغير س = &ق

        إذا (مصفوفة_طول(م) > 0) {

            نسخة = *س

        } وإلا {

            نسخة = *س

        }

    }

    اطبع(نسخة)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    أرجع 0

}

"#;



const UNRELATED_COPIED_REFERENCE_READ_BEFORE_MOVE: &str = r#"دالة رئيسية() -> عدد {

    متغير م: مصفوفة<عدد> = [10, 20]

    متغير ق = 30

    متغير آخر = 40

    متغير نسخة = 0

    {

        متغير ر = &آخر

        متغير س = ر

        نسخة = *س

    }

    اطبع(نسخة)

    مصفوفة_أضف_نقل(م, ق)

    اطبع(م[2])

    أرجع 0

}

"#;



struct Compilation {

    dir: tempfile::TempDir,

    code: i32,

    text: String,

    ir: String,

    mir: String,

}



impl Compilation {

    fn artifact(&self) -> PathBuf {

        self.dir.path().join("output.exe")

    }

}



fn compile(source: &str, name: &str, arena: bool, force: bool, dump_mir: bool) -> Compilation {

    let dir = tempfile::tempdir().expect("B25B workspace");

    let source_path = dir.path().join(name);

    let mir_path = dir.path().join("shipping.mir");

    fs::write(&source_path, source).expect("write B25B source");

    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));

    command

        .arg(&source_path)

        .arg("--dump-gate-report")

        .current_dir(dir.path())

        .env("TEMP", dir.path())

        .env("TMP", dir.path())

        .env("TMPDIR", dir.path());

    if arena {

        command.arg("--arena");

    }

    if force {

        command.arg("--force");

    }

    if dump_mir {

        command.arg("--dump-after").arg(&mir_path);

    }

    let output = command.output().expect("run Shahin");

    Compilation::from_output(output, dir, &mir_path)

}



impl Compilation {

    fn from_output(output: Output, dir: tempfile::TempDir, mir_path: &PathBuf) -> Self {

        let stdout = String::from_utf8_lossy(&output.stdout);

        let stderr = String::from_utf8_lossy(&output.stderr);

        let text = format!("{stdout}\n{stderr}");

        let ir =

            fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_else(|_| text.clone());

        let mir = fs::read_to_string(mir_path).unwrap_or_default();

        Self {

            dir,

            code: output.status.code().unwrap_or(-99),

            text,

            ir,

            mir,

        }

    }

}



fn assert_accept(compiled: &Compilation, arena: bool, control: &str) {

    assert_eq!(

        compiled.code,

        0,

        "{} {} compile: {}",

        control,

        route(arena),

        compiled.text

    );

    assert!(

        compiled.text.contains("[GATE-REPORT] verdict=Accept"),

        "{} {} accept: {}",

        control,

        route(arena),

        compiled.text

    );

    assert!(

        compiled.artifact().exists(),

        "{} {} artifact: {}",

        control,

        route(arena),

        compiled.text

    );

}



fn assert_program(compiled: &Compilation, arena: bool, control: &str, expected: &[&str]) {

    assert_accept(compiled, arena, control);

    let output = Command::new(compiled.artifact())

        .current_dir(compiled.dir.path())

        .output()

        .expect("run B25B artifact");

    assert_eq!(

        output.status.code(),

        Some(0),

        "{} {} execution: {}",

        control,

        route(arena),

        compiled.text

    );

    let stdout = String::from_utf8_lossy(&output.stdout);

    let lines: Vec<_> = stdout.lines().collect();

    assert_eq!(

        lines,

        expected,

        "{} {} stdout: {}",

        control,

        route(arena),

        stdout

    );

    assert!(

        output.stderr.is_empty(),

        "{} {} stderr: {:?}",

        control,

        route(arena),

        output.stderr

    );

}



fn route(arena: bool) -> &'static str {

    if arena {

        "arena"

    } else {

        "legacy"

    }

}



fn mir_instruction_end(text: &str, start: usize) -> usize {

    let open = text[start..].find('(').expect("MIR instruction call") + start;

    let mut depth = 0usize;

    for (offset, ch) in text[open..].char_indices() {

        match ch {

            '(' => depth += 1,

            ')' => {

                depth -= 1;

                if depth == 0 {

                    return open + offset + 1;

                }

            }

            _ => {}

        }

    }

    panic!("unterminated MIR instruction");

}



fn mir_operand_local(text: &str) -> Option<usize> {

    let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();

    let (_, tail) = compact.split_once("Local{")?;

    let (_, tail) = tail.split_once("local:")?;

    let digits: String = tail.chars().take_while(|ch| ch.is_ascii_digit()).collect();

    digits.parse().ok()

}



fn mir_has_cross_block_copied_reference_dereference(mir: &str) -> bool {

    let mut copied_references = Vec::new();

    let mut dereferences = Vec::new();

    for block in mir.split("BasicBlock {").skip(1) {

        let (_, tail) = block.split_once("id:").expect("MIR block id");

        let block_id: usize = tail

            .trim_start()

            .chars()

            .take_while(|ch| ch.is_ascii_digit())

            .collect::<String>()

            .parse()

            .expect("numeric MIR block id");

        for instruction in ["Use", "Dereference"] {

            let mut offset = 0;

            while let Some(relative) = block[offset..].find(&format!("{instruction}(")) {

                let start = offset + relative;

                let end = mir_instruction_end(block, start);

                let span = &block[start..end];

                if instruction == "Use" {

                    let compact: String = span.chars().filter(|ch| !ch.is_whitespace()).collect();

                    if compact.starts_with("Use(TypeId(") && compact.contains(",Copy(TypeId(") {

                        let assignment = block[..start]

                            .rfind("Assign(")

                            .expect("MIR copy assignment");

                        if let Some(local) = mir_operand_local(&block[assignment..end]) {

                            copied_references.push((block_id, local));

                        }

                    }

                } else if let Some(local) = mir_operand_local(span) {

                    dereferences.push((block_id, local));

                }

                offset = end;

            }

        }

    }

    dereferences.iter().any(|(deref_block, deref_local)| {

        copied_references

            .iter()

            .any(|(copy_block, copy_local)| copy_block != deref_block && copy_local == deref_local)

    })

}



fn free_calls(ir: &str) -> usize {

    ir.lines()

        .map(str::trim)

        .filter(|line| line.starts_with("call void @shahin_array_free("))

        .count()

}



fn has_numeric_move_status_trap(ir: &str) -> bool {

    let lines: Vec<_> = ir.lines().map(str::trim).collect();

    for (index, line) in lines.iter().enumerate() {

        let Some((status, _)) = line.split_once(" = call i64 @shahin_array_push_move(") else {

            continue;

        };

        let Some(condition_line) = lines.get(index + 1) else {

            continue;

        };

        let Some((condition, comparison)) = condition_line.split_once(" = icmp eq i64 ") else {

            continue;

        };

        if comparison != format!("{status}, 1") {

            continue;

        }

        let Some(branch_line) = lines.get(index + 2) else {

            continue;

        };

        let Some((ok, trap)) = branch_line

            .strip_prefix(&format!("br i1 {condition}, label "))

            .and_then(|rest| rest.split_once(", label "))

        else {

            continue;

        };

        let trap_label = format!("{}:", trap.trim_start_matches('%'));

        let ok_label = format!("{}:", ok.trim_start_matches('%'));

        if lines.get(index + 3).copied() == Some(trap_label.as_str())

            && lines.get(index + 4).copied() == Some("call void @llvm.trap()")

            && lines.get(index + 5).copied() == Some("unreachable")

            && lines.get(index + 6).copied() == Some(ok_label.as_str())

        {

            return true;

        }

    }

    false

}



fn assert_runs(source: &str, name: &str, expected: &[&str], one_free: bool) {

    for arena in [false, true] {

        let compiled = compile(source, name, arena, false, false);

        assert_program(&compiled, arena, name, expected);

        if one_free {

            assert_eq!(

                free_calls(&compiled.ir),

                1,

                "{} {} frees:\n{}",

                name,

                route(arena),

                compiled.ir

            );

        }

    }

}



fn assert_rejected(compiled: &Compilation, arena: bool, control: &str) {

    // A crash is not a rejection. Windows reports an access violation as

    // 0xC0000005; Rust usually exposes it as this signed i32. A clean

    // compiler rejection must exit 1 with a diagnostic and no artifact.

    const ACCESS_VIOLATION: i32 = -1073741819;

    assert_ne!(

        compiled.code, ACCESS_VIOLATION,

        "{} {} crashed with an access violation instead of rejecting: {}",

        control,

        route(arena),

        compiled.text

    );

    assert_eq!(

        compiled.code,

        1,

        "{} {} must reject cleanly with exit code 1, got {}: {}",

        control,

        route(arena),

        compiled.code,

        compiled.text

    );

    assert!(

        !compiled.artifact().exists(),

        "{} {} artifact after rejection: {}",

        control,

        route(arena),

        compiled.text

    );

}



fn assert_rejected_routes(source: &str, name: &str, force: bool) {

    for arena in [false, true] {

        let compiled = compile(source, name, arena, force, false);

        assert_rejected(&compiled, arena, name);

    }

}



fn assert_move_conflict_rejected_routes(source: &str, name: &str) {

    for arena in [false, true] {

        let compiled = compile(source, name, arena, false, false);

        assert_rejected(&compiled, arena, name);

        assert!(

            compiled.text.contains("[GATE-REPORT] verdict=Reject"),

            "{} {} must reject in the ownership gate: {}",

            name,

            route(arena),

            compiled.text

        );

        assert!(

            compiled.text.contains("[OGA-MOVE-FALSE-MOVE]"),

            "{} {} must reject the exact move obligation: {}",

            name,

            route(arena),

            compiled.text

        );

    }

}



fn assert_direct_source_rejected_routes(source: &str, name: &str, force: bool) {

    for arena in [false, true] {

        let compiled = compile(source, name, arena, force, false);

        assert_rejected(&compiled, arena, name);

        assert!(

            compiled.text.contains("تتطلب معرفين محليين مباشرين"),

            "{} {} must reject the source shape semantically: {}",

            name,

            route(arena),

            compiled.text

        );

    }

}



fn tid(raw: usize) -> CompilerTypeId {

    make_compiler_type_id(raw)

}



fn place(local: usize) -> Place {

    Place::Local {

        local,

        projection: vec![],

    }

}



fn copy(local: usize, ty: usize) -> Operand {

    Operand::Copy(tid(ty), place(local))

}



fn moved(local: usize, ty: usize) -> Operand {

    Operand::Move(tid(ty), place(local))

}



fn synthetic_move_obligation(

    mir: &MirFunction,

    props: TypePropertyMap,

    kind: MoveTransferClass,

) -> ObligationStatus {

    let number = tid(0);

    let canonical_move = CanonicalMoveTable {

        move_facts: vec![MoveFact {

            kind,

            source: NodeId(1),

            host: NodeId(2),

            ty: number,

            span: SpanId(0),

            root: SymbolId(0),

        }],

        move_fact_ids: HashMap::from([(NodeId(1), FactId(0))]),

        materialized: true,

    };

    let input = OwnershipInput {

        type_props: props,

        receiver_kinds: HashMap::new(),

        arena: None,

        root: None,

        symbol_strings: None,

        node_type_ids: None,

        spans: None,

        canonical: Some(CanonicalBorrowTable::default()),

        canonical_move: Some(canonical_move),
        front_end_ownership_error: false,

    };

    let report: GateReport = OwnershipForward::new(input).evaluate(std::slice::from_ref(mir));

    report

        .obligations

        .iter()

        .find(|obligation| obligation.code == OGA_MOVE)

        .expect("OGA-MOVE must be emitted")

        .status

}



fn synthetic_move_status(

    symbol: &str,

    kind: MoveTransferClass,

    wrong_position: bool,

    with_destination: bool,

) -> ObligationStatus {

    let number = tid(0);

    let array = tid(1);

    let void = tid(2);

    let mut props = TypePropertyMap::new();

    props.set(0, shahin::type_properties::TypeProperties::copy_type());

    props.set(1, shahin::type_properties::TypeProperties::move_type());



    let mut mir = MirFunction::new();

    mir.add_local(array, Mutability::Mutable, None);

    mir.add_local(void, Mutability::Mutable, None);

    mir.add_local(number, Mutability::Mutable, None);

    mir.add_block();

    mir.add_block();

    let args = if wrong_position {

        vec![

            moved(2, 0),

            copy(0, 1),

            Operand::Constant(number, Constant::Int(8)),

        ]

    } else {

        vec![

            copy(0, 1),

            moved(2, 0),

            Operand::Constant(number, Constant::Int(8)),

        ]

    };

    mir.blocks[0].terminator = Terminator::Call {

        func: Operand::Constant(number, Constant::String(symbol.to_string())),

        args,

        destination: with_destination.then(|| (place(1), 1)),

        target: 1,

        unwind: 1,

        return_type: Some(void),

    };

    mir.blocks[1].terminator = Terminator::Return { value: None };

    mir.add_move_record(MirMoveRecord {

        place: place(2),

        ty: number,

        location: Location {

            block: 0,

            statement: 0,

        },

        terminal: false,

        fact: Some(FactId(0)),

    });



    synthetic_move_obligation(&mir, props, kind)

}



#[derive(Clone, Copy)]

enum SyntheticReferenceCopy {

    Use,

    Cast,

    UnresolvedCast,

    UnresolvedPointer,

    CleanCast,

}



fn synthetic_copied_reference_status(kind: SyntheticReferenceCopy) -> ObligationStatus {

    let number = tid(0);

    let array = tid(1);

    let void = tid(2);

    let reference = tid(3);

    let pointer = tid(4);

    let aggregate = tid(5);

    let mut props = TypePropertyMap::new();

    props.set(0, shahin::type_properties::TypeProperties::copy_type());

    props.set(1, shahin::type_properties::TypeProperties::move_type());



    let mut mir = MirFunction::new();

    for ty in [

        array, number, aggregate, reference, pointer, number, reference, reference, number,

    ] {

        mir.add_local(ty, Mutability::Mutable, None);

    }

    mir.struct_layouts.insert(5, vec![("ع".to_string(), 4)]);

    mir.add_block();

    mir.add_block();

    for local in 0..9 {

        mir.blocks[0]

            .instructions

            .push(Instruction::StorageLive(local));

    }

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(3),

        Rvalue::Borrow(reference, BorrowKind::Shared, place(1)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        Place::Local {

            local: 2,

            projection: vec![Projection::Field(0)],

        },

        Rvalue::Use(pointer, copy(3, 3)),

    ));

    let pointer_source = if matches!(

        kind,

        SyntheticReferenceCopy::UnresolvedCast | SyntheticReferenceCopy::UnresolvedPointer

    ) {

        Rvalue::Dereference(pointer, place(3))

    } else {

        Rvalue::FieldAccess {

            result_ty: pointer,

            object: copy(2, 5),

            field: "ع".to_string(),

            struct_type: "حامل".to_string(),

        }

    };

    mir.blocks[0]

        .instructions

        .push(Instruction::Assign(place(4), pointer_source));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(5),

        Rvalue::Cast(number, copy(4, 4), number),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(6),

        Rvalue::Borrow(

            reference,

            BorrowKind::Shared,

            if matches!(kind, SyntheticReferenceCopy::CleanCast) {

                place(1)

            } else {

                place(5)

            },

        ),

    ));

    let copied_reference = match kind {

        SyntheticReferenceCopy::Use => Rvalue::Use(reference, copy(6, 3)),

        SyntheticReferenceCopy::Cast => Rvalue::Cast(reference, copy(6, 3), reference),

        SyntheticReferenceCopy::UnresolvedCast => Rvalue::Cast(reference, copy(4, 4), reference),

        SyntheticReferenceCopy::UnresolvedPointer => Rvalue::Use(pointer, copy(4, 4)),

        SyntheticReferenceCopy::CleanCast => Rvalue::Cast(reference, copy(6, 3), reference),

    };

    mir.blocks[0]

        .instructions

        .push(Instruction::Assign(place(7), copied_reference));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(8),

        Rvalue::Dereference(number, place(7)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(1),

        Rvalue::Use(number, copy(8, 0)),

    ));

    for local in (2..9).rev() {

        mir.blocks[0]

            .instructions

            .push(Instruction::StorageDead(local));

    }

    let move_location = Location {

        block: 0,

        statement: mir.blocks[0].instructions.len(),

    };

    mir.blocks[0].terminator = Terminator::Call {

        func: Operand::Constant(

            number,

            Constant::String("shahin_array_push_move".to_string()),

        ),

        args: vec![

            copy(0, 1),

            moved(1, 0),

            Operand::Constant(number, Constant::Int(8)),

        ],

        destination: None,

        target: 1,

        unwind: 1,

        return_type: Some(void),

    };

    mir.blocks[1].terminator = Terminator::Return { value: None };

    mir.add_move_record(MirMoveRecord {

        place: place(1),

        ty: number,

        location: move_location,

        terminal: false,

        fact: Some(FactId(0)),

    });



    synthetic_move_obligation(&mir, props, MoveTransferClass::CallArgument)

}



fn synthetic_reference_join_status(divergent: bool) -> ObligationStatus {

    let number = tid(0);

    let array = tid(1);

    let void = tid(2);

    let reference = tid(3);

    let pointer = tid(4);

    let aggregate = tid(5);

    let boolean = tid(6);

    let mut props = TypePropertyMap::new();

    props.set(0, shahin::type_properties::TypeProperties::copy_type());

    props.set(1, shahin::type_properties::TypeProperties::move_type());



    let mut mir = MirFunction::new();

    for ty in [

        array, number, aggregate, reference, pointer, number, reference, number, number,

    ] {

        mir.add_local(ty, Mutability::Mutable, None);

    }

    mir.struct_layouts.insert(5, vec![("ع".to_string(), 4)]);

    for _ in 0..5 {

        mir.add_block();

    }

    for local in 0..9 {

        mir.blocks[0]

            .instructions

            .push(Instruction::StorageLive(local));

    }

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(3),

        Rvalue::Borrow(reference, BorrowKind::Shared, place(1)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        Place::Local {

            local: 2,

            projection: vec![Projection::Field(0)],

        },

        Rvalue::Use(pointer, copy(3, 3)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(4),

        Rvalue::FieldAccess {

            result_ty: pointer,

            object: copy(2, 5),

            field: "ع".to_string(),

            struct_type: "حامل".to_string(),

        },

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(5),

        Rvalue::Cast(number, copy(4, 4), number),

    ));

    mir.blocks[0].terminator = Terminator::SwitchInt {

        discr: Operand::Constant(boolean, Constant::Bool(true)),

        targets: vec![(1, 1)],

        otherwise: 2,

    };

    mir.blocks[1].instructions.push(Instruction::Assign(

        place(6),

        Rvalue::Borrow(

            reference,

            BorrowKind::Shared,

            if divergent { place(5) } else { place(8) },

        ),

    ));

    mir.blocks[1].terminator = Terminator::Goto(3);

    mir.blocks[2].instructions.push(Instruction::Assign(

        place(6),

        Rvalue::Borrow(reference, BorrowKind::Shared, place(8)),

    ));

    mir.blocks[2].terminator = Terminator::Goto(3);

    mir.blocks[3].instructions.push(Instruction::Assign(

        place(7),

        Rvalue::Dereference(number, place(6)),

    ));

    mir.blocks[3].instructions.push(Instruction::Assign(

        place(1),

        Rvalue::Use(number, copy(7, 0)),

    ));

    for local in (2..9).rev() {

        mir.blocks[3]

            .instructions

            .push(Instruction::StorageDead(local));

    }

    let move_location = Location {

        block: 3,

        statement: mir.blocks[3].instructions.len(),

    };

    mir.blocks[3].terminator = Terminator::Call {

        func: Operand::Constant(

            number,

            Constant::String("shahin_array_push_move".to_string()),

        ),

        args: vec![

            copy(0, 1),

            moved(1, 0),

            Operand::Constant(number, Constant::Int(8)),

        ],

        destination: None,

        target: 4,

        unwind: 4,

        return_type: Some(void),

    };

    mir.blocks[4].terminator = Terminator::Return { value: None };

    mir.add_move_record(MirMoveRecord {

        place: place(1),

        ty: number,

        location: move_location,

        terminal: false,

        fact: Some(FactId(0)),

    });

    synthetic_move_obligation(&mir, props, MoveTransferClass::CallArgument)

}



fn finish_synthetic_numeric_move(mir: &mut MirFunction, block: usize, dead_locals: &[usize]) {

    let number = tid(0);

    let void = tid(2);

    for local in dead_locals.iter().rev() {

        mir.blocks[block]

            .instructions

            .push(Instruction::StorageDead(*local));

    }

    let move_location = Location {

        block,

        statement: mir.blocks[block].instructions.len(),

    };

    mir.blocks[block].terminator = Terminator::Call {

        func: Operand::Constant(

            number,

            Constant::String("shahin_array_push_move".to_string()),

        ),

        args: vec![

            copy(0, 1),

            moved(1, 0),

            Operand::Constant(number, Constant::Int(8)),

        ],

        destination: None,

        target: block + 1,

        unwind: block + 1,

        return_type: Some(void),

    };

    mir.add_block();

    mir.blocks[block + 1].terminator = Terminator::Return { value: None };

    mir.add_move_record(MirMoveRecord {

        place: place(1),

        ty: number,

        location: move_location,

        terminal: false,

        fact: Some(FactId(0)),

    });

}



#[derive(Clone, Copy)]

enum SyntheticPointerEscape {

    InlineAsm,

    CallUnwind,

    CallSharedUnwind,

    InlineAsmSharedUnwind,

}



fn synthetic_pointer_escape_status(kind: SyntheticPointerEscape) -> ObligationStatus {

    let number = tid(0);

    let array = tid(1);

    let reference = tid(3);

    let pointer = tid(4);

    let aggregate = tid(5);

    let mut props = TypePropertyMap::new();

    props.set(0, shahin::type_properties::TypeProperties::copy_type());

    props.set(1, shahin::type_properties::TypeProperties::move_type());



    let mut mir = MirFunction::new();

    for ty in [array, number, aggregate, reference, pointer] {

        mir.add_local(ty, Mutability::Mutable, None);

    }

    mir.struct_layouts.insert(5, vec![("ع".to_string(), 4)]);

    mir.add_block();

    for local in 0..5 {

        mir.blocks[0]

            .instructions

            .push(Instruction::StorageLive(local));

    }

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(3),

        Rvalue::Borrow(reference, BorrowKind::Shared, place(1)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        Place::Local {

            local: 2,

            projection: vec![Projection::Field(0)],

        },

        Rvalue::Use(pointer, copy(3, 3)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(4),

        Rvalue::FieldAccess {

            result_ty: pointer,

            object: copy(2, 5),

            field: "ع".to_string(),

            struct_type: "حامل".to_string(),

        },

    ));

    match kind {

        SyntheticPointerEscape::InlineAsm => {

            mir.add_block();

            mir.blocks[0].terminator = Terminator::InlineAsm {

                template: "mov {0}, {1}".to_string(),

                operands: vec![

                    InlineAsmOperand::In {

                        reg: "{0}".to_string(),

                        value: copy(4, 4),

                    },

                    InlineAsmOperand::Out {

                        reg: "{1}".to_string(),

                        place: Some(place(1)),

                        is_rw: false,

                    },

                ],

                is_volatile: true,

                target: 1,

                unwind: None,

            };

            finish_synthetic_numeric_move(&mut mir, 1, &[4, 2, 3]);

        }

        SyntheticPointerEscape::CallUnwind => {

            mir.add_block();

            mir.add_block();

            mir.blocks[0].terminator = Terminator::Call {

                func: Operand::Constant(

                    number,

                    Constant::String("unknown_pointer_source".to_string()),

                ),

                args: Vec::new(),

                destination: Some((place(4), 1)),

                target: 1,

                unwind: 2,

                return_type: Some(pointer),

            };

            mir.blocks[1].terminator = Terminator::Return { value: None };

            mir.blocks[2].instructions.push(Instruction::Assign(

                place(1),

                Rvalue::Cast(number, copy(4, 4), number),

            ));

            finish_synthetic_numeric_move(&mut mir, 2, &[4, 2, 3]);

        }

        SyntheticPointerEscape::CallSharedUnwind => {

            mir.add_block();

            mir.blocks[0].terminator = Terminator::Call {

                func: Operand::Constant(

                    number,

                    Constant::String("unknown_pointer_source".to_string()),

                ),

                args: Vec::new(),

                destination: Some((place(4), 1)),

                target: 1,

                unwind: 1,

                return_type: Some(pointer),

            };

            mir.blocks[1].instructions.push(Instruction::Assign(

                place(1),

                Rvalue::Cast(number, copy(4, 4), number),

            ));

            finish_synthetic_numeric_move(&mut mir, 1, &[4, 2, 3]);

        }

        SyntheticPointerEscape::InlineAsmSharedUnwind => {

            mir.add_block();

            mir.blocks[0].terminator = Terminator::InlineAsm {

                template: "mov {0}, {1}".to_string(),

                operands: vec![InlineAsmOperand::Out {

                    reg: "{0}".to_string(),

                    place: Some(place(4)),

                    is_rw: false,

                }],

                is_volatile: true,

                target: 1,

                unwind: Some(1),

            };

            mir.blocks[1].instructions.push(Instruction::Assign(

                place(1),

                Rvalue::Cast(number, copy(4, 4), number),

            ));

            finish_synthetic_numeric_move(&mut mir, 1, &[4, 2, 3]);

        }

    }



    synthetic_move_obligation(&mir, props, MoveTransferClass::CallArgument)

}



#[derive(Clone, Copy)]

enum SyntheticMissingJoin {

    LocalRead,

    LocalDead,

    FieldRead,

    FieldDead,

    LocalReadUnalias,

    FieldReadUnalias,

}



fn synthetic_missing_join_status(kind: SyntheticMissingJoin) -> ObligationStatus {

    let number = tid(0);

    let array = tid(1);

    let reference = tid(3);

    let pointer = tid(4);

    let aggregate = tid(5);

    let boolean = tid(6);

    let mut props = TypePropertyMap::new();

    props.set(0, shahin::type_properties::TypeProperties::copy_type());

    props.set(1, shahin::type_properties::TypeProperties::move_type());



    let mut mir = MirFunction::new();

    for ty in [

        array, number, aggregate, reference, pointer, reference, number, number, pointer,

    ] {

        mir.add_local(ty, Mutability::Mutable, None);

    }

    mir.struct_layouts.insert(5, vec![("ع".to_string(), 3)]);

    for _ in 0..4 {

        mir.add_block();

    }

    for local in 0..9 {

        mir.blocks[0]

            .instructions

            .push(Instruction::StorageLive(local));

    }

    let borrowed_target = match kind {

        SyntheticMissingJoin::LocalReadUnalias | SyntheticMissingJoin::FieldReadUnalias => 6,

        _ => 1,

    };

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(3),

        Rvalue::Borrow(reference, BorrowKind::Shared, place(borrowed_target)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        Place::Local {

            local: 2,

            projection: vec![Projection::Field(0)],

        },

        Rvalue::Use(reference, copy(3, 3)),

    ));

    mir.blocks[0].terminator = Terminator::SwitchInt {

        discr: Operand::Constant(boolean, Constant::Bool(true)),

        targets: vec![(1, 1)],

        otherwise: 2,

    };

    match kind {

        SyntheticMissingJoin::LocalRead

        | SyntheticMissingJoin::LocalDead

        | SyntheticMissingJoin::LocalReadUnalias => {

            mir.blocks[1].instructions.push(Instruction::Assign(

                place(5),

                Rvalue::Borrow(reference, BorrowKind::Shared, place(1)),

            ));

            mir.blocks[2].instructions.push(Instruction::Assign(

                place(5),

                Rvalue::Cast(reference, copy(8, 4), reference),

            ));

        }

        SyntheticMissingJoin::FieldRead

        | SyntheticMissingJoin::FieldDead

        | SyntheticMissingJoin::FieldReadUnalias => {

            mir.blocks[2].instructions.push(Instruction::Assign(

                Place::Local {

                    local: 2,

                    projection: vec![Projection::Field(0)],

                },

                Rvalue::Cast(reference, copy(8, 4), reference),

            ));

        }

    }

    mir.blocks[1].terminator = Terminator::Goto(3);

    mir.blocks[2].terminator = Terminator::Goto(3);

    let mut dead_locals = vec![4, 3, 2, 8];

    match kind {

        SyntheticMissingJoin::LocalRead | SyntheticMissingJoin::LocalReadUnalias => {

            mir.blocks[3].instructions.push(Instruction::Assign(

                place(1),

                Rvalue::Dereference(number, place(5)),

            ));

            dead_locals.push(5);

        }

        SyntheticMissingJoin::LocalDead => {

            mir.blocks[3].instructions.push(Instruction::StorageDead(5));

        }

        SyntheticMissingJoin::FieldRead | SyntheticMissingJoin::FieldReadUnalias => {

            mir.blocks[3].instructions.push(Instruction::Assign(

                place(4),

                Rvalue::FieldAccess {

                    result_ty: reference,

                    object: copy(2, 5),

                    field: "ع".to_string(),

                    struct_type: "حامل".to_string(),

                },

            ));

            mir.blocks[3].instructions.push(Instruction::Assign(

                place(1),

                Rvalue::Dereference(number, place(4)),

            ));

        }

        SyntheticMissingJoin::FieldDead => {

            mir.blocks[3].instructions.push(Instruction::StorageDead(2));

        }

    }

    finish_synthetic_numeric_move(&mut mir, 3, &dead_locals);



    synthetic_move_obligation(&mir, props, MoveTransferClass::CallArgument)

}



fn synthetic_struct_construct_fallback_status() -> ObligationStatus {

    let number = tid(0);

    let array = tid(1);

    let reference = tid(3);

    let pointer = tid(4);

    let _aggregate = tid(5);

    let mut props = TypePropertyMap::new();

    props.set(0, shahin::type_properties::TypeProperties::copy_type());

    props.set(1, shahin::type_properties::TypeProperties::move_type());



    let mut mir = MirFunction::new();

    for ty in [array, number, number, pointer, pointer, reference] {

        mir.add_local(ty, Mutability::Mutable, None);

    }

    mir.struct_layouts.insert(5, vec![("ع".to_string(), 4)]);

    mir.add_block();

    for local in 0..6 {

        mir.blocks[0]

            .instructions

            .push(Instruction::StorageLive(local));

    }

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(5),

        Rvalue::Borrow(reference, BorrowKind::Shared, place(1)),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(3),

        Rvalue::Cast(pointer, copy(5, reference.0), pointer),

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(2),

        Rvalue::StructConstruct {

            result_ty: number,

            fields: vec![("ع".to_string(), copy(3, pointer.0))],

            struct_type: "حامل".to_string(),

        },

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(4),

        Rvalue::FieldAccess {

            result_ty: pointer,

            object: copy(2, number.0),

            field: "ع".to_string(),

            struct_type: "حامل".to_string(),

        },

    ));

    mir.blocks[0].instructions.push(Instruction::Assign(

        place(1),

        Rvalue::Dereference(number, place(4)),

    ));

    finish_synthetic_numeric_move(&mut mir, 0, &[5, 3, 2, 4]);



    synthetic_move_obligation(&mir, props, MoveTransferClass::CallArgument)

}



#[test]

fn c01_basic_local_move_has_exact_mir_and_abi() {

    for arena in [false, true] {

        let compiled = compile(BASIC, "c01.sha", arena, false, true);

        assert!(

            compiled.mir.contains("shahin_array_push_move") && compiled.mir.contains("Move("),

            "c01 {} shipping MIR:\n{}",

            route(arena),

            compiled.mir

        );

        let status_call = compiled

            .ir

            .lines()

            .find(|line| line.contains("call i64 @shahin_array_push_move("))

            .unwrap_or("");

        assert!(

            status_call.contains("call i64 @shahin_array_push_move(i8* "),

            "c01 {} missing status call:\n{}",

            route(arena),

            compiled.ir

        );

        assert!(

            status_call.contains(", i64* %") && status_call.contains(", i64 8)"),

            "c01 {} missing writable source or size:\n{}",

            route(arena),

            compiled.ir

        );

        assert!(

            has_numeric_move_status_trap(&compiled.ir),

            "c01 {} missing linked status trap:\n{}",

            route(arena),

            compiled.ir

        );

        assert!(

            !compiled.ir.contains("call void @shahin_array_push_move"),

            "c01 {} emitted a void ABI call:\n{}",

            route(arena),

            compiled.ir

        );

        assert_program(&compiled, arena, "c01", &["30", "3"]);

    }

}



#[test]

fn c02_folded_spelling_runs() {

    assert_runs(FOLDED, "c02.sha", &["30", "3"], false);

}



#[test]

fn c03_repeated_moves_relocate_with_one_free() {

    assert_runs(REPEATED, "c03.sha", &["30", "40", "4"], true);

}



#[test]

fn c04_numeric_parameter_source_runs() {

    assert_runs(PARAMETER, "c04.sha", &["30"], false);

}



#[test]

fn c05_one_argument_is_rejected() {

    assert_rejected_routes(ONE_ARGUMENT, "c05.sha", false);

}



#[test]

fn c06_three_source_arguments_are_rejected() {

    assert_rejected_routes(THREE_ARGUMENTS, "c06.sha", false);

}



#[test]

fn c07_string_source_is_rejected() {

    assert_rejected_routes(STRING_SOURCE, "c07.sha", false);

}



#[test]

fn c08_string_array_destination_is_rejected() {

    assert_rejected_routes(STRING_ARRAY, "c08.sha", false);

}



#[test]

fn c09_literal_source_is_rejected() {

    assert_direct_source_rejected_routes(LITERAL_SOURCE, "c09.sha", true);

}



#[test]

fn c10_indexed_source_is_rejected() {

    assert_direct_source_rejected_routes(INDEXED_SOURCE, "c10.sha", true);

}



#[test]

fn c11_computed_source_is_rejected() {

    assert_direct_source_rejected_routes(COMPUTED_SOURCE, "c11.sha", true);

}



#[test]

fn c12_source_reuse_is_rejected() {

    assert_rejected_routes(SOURCE_REUSE, "c12-local.sha", false);

    assert_rejected_routes(PARAMETER_SOURCE_REUSE, "c12-parameter.sha", false);

}



#[test]

fn c13_second_move_of_same_source_is_rejected() {

    assert_rejected_routes(DOUBLE_MOVE, "c13-local.sha", false);

    assert_rejected_routes(PARAMETER_DOUBLE_MOVE, "c13-parameter.sha", false);

}



#[test]

fn c14_live_source_borrow_is_rejected() {

    assert_runs(

        BORROW_BEFORE_MOVE,

        "c14-borrow-before.sha",

        &["30", "30"],

        true,

    );

    assert_runs(

        DEAD_BORROW_ALIAS_BEFORE_MOVE,

        "c14-dead-alias.sha",

        &["30", "30"],

        true,

    );

    assert_runs(

        REFERENCE_READ_BEFORE_MOVE,

        "c14-reference-read-before.sha",

        &["30", "30"],

        true,

    );

    assert_rejected_routes(LIVE_SOURCE_BORROW, "c14-direct.sha", false);

    assert_move_conflict_rejected_routes(

        PARAMETER_LIVE_SOURCE_BORROW_ALIAS,

        "c14-parameter-alias.sha",

    );

    assert_move_conflict_rejected_routes(NESTED_SOURCE_BORROW, "c14-nested.sha");

    assert_move_conflict_rejected_routes(

        PARAMETER_NESTED_SOURCE_BORROW,

        "c14-parameter-nested.sha",

    );

    assert_move_conflict_rejected_routes(DERIVED_NESTED_SOURCE_BORROW, "c14-derived-nested.sha");

    assert_move_conflict_rejected_routes(DEEP_NESTED_SOURCE_BORROW, "c14-deep-nested.sha");

    assert_move_conflict_rejected_routes(RETURNED_SOURCE_BORROW, "c14-returned.sha");

    assert_move_conflict_rejected_routes(

        PARAMETER_RETURNED_SOURCE_BORROW,

        "c14-parameter-returned.sha",

    );

    assert_move_conflict_rejected_routes(PROJECTED_SOURCE_BORROW, "c14-projected.sha");

    // Arena raw-pointer drop scheduling is independently reject-only.

    let compiled = compile(

        RAW_POINTER_FIELD_BORROW_BEFORE_MOVE,

        "c14-pointer-field-before.sha",

        false,

        false,

        false,

    );

    assert_program(

        &compiled,

        false,

        "c14-pointer-field-before.sha",

        &["30", "30"],

    );

    let compiled = compile(

        RAW_POINTER_NUMERIC_COPY_BEFORE_MOVE,

        "c14-pointer-numeric-copy-before.sha",

        false,

        false,

        false,

    );

    assert_program(

        &compiled,

        false,

        "c14-pointer-numeric-copy-before.sha",

        &["30", "30"],

    );

    let compiled = compile(

        RAW_POINTER_NUMERIC_FIELD_BEFORE_MOVE,

        "c14-pointer-numeric-field-before.sha",

        false,

        false,

        false,

    );

    assert_program(

        &compiled,

        false,

        "c14-pointer-numeric-field-before.sha",

        &["7", "30"],

    );

    let compiled = compile(

        POINTER_BIT_NUMERIC_FIELD_OVERWRITTEN_BEFORE_MOVE,

        "c14-pointer-numeric-field-overwritten.sha",

        false,

        false,

        false,

    );

    assert_program(

        &compiled,

        false,

        "c14-pointer-numeric-field-overwritten.sha",

        &["7", "30"],

    );

    let compiled = compile(

        UNRELATED_POINTER_BIT_SOURCE_BEFORE_MOVE,

        "c14-unrelated-pointer-bit-before.sha",

        false,

        false,

        false,

    );

    assert_program(

        &compiled,

        false,

        "c14-unrelated-pointer-bit-before.sha",

        &["7"],

    );

    assert_move_conflict_rejected_routes(RAW_POINTER_FIELD_SOURCE_BORROW, "c14-pointer-field.sha");

    assert_move_conflict_rejected_routes(

        POINTER_BIT_SOURCE_LAUNDERING,

        "c14-pointer-bit-source.sha",

    );

    assert_move_conflict_rejected_routes(

        PARAMETER_POINTER_BIT_SOURCE_LAUNDERING,

        "c14-parameter-pointer-bit-source.sha",

    );

    assert_move_conflict_rejected_routes(

        POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING,

        "c14-pointer-numeric-field-source.sha",

    );

    assert_move_conflict_rejected_routes(

        PARAMETER_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING,

        "c14-parameter-pointer-numeric-field-source.sha",

    );

    assert_move_conflict_rejected_routes(

        NESTED_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING,

        "c14-nested-pointer-numeric-field-source.sha",

    );

    let compiled = compile(

        COPIED_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING,

        "c14-copied-pointer-numeric-field-source.sha",

        false,

        false,

        false,

    );

    assert_rejected(

        &compiled,

        false,

        "c14-copied-pointer-numeric-field-source.sha",

    );

    assert!(compiled.text.contains("[GATE-REPORT] verdict=Reject"));

    assert!(compiled.text.contains("[OGA-MOVE-FALSE-MOVE]"));

    let compiled = compile(

        COPIED_POINTER_BIT_NUMERIC_FIELD_SOURCE_LAUNDERING,

        "c14-copied-pointer-numeric-field-source.sha",

        true,

        false,

        false,

    );

    assert_rejected(

        &compiled,

        true,

        "c14-copied-pointer-numeric-field-source.sha",

    );

    assert_move_conflict_rejected_routes(DEREF_LOAD_SOURCE_LAUNDERING, "c14-deref-load-source.sha");

    assert_move_conflict_rejected_routes(

        DEREF_STORE_SOURCE_LAUNDERING,

        "c14-deref-store-source.sha",

    );

    assert_move_conflict_rejected_routes(

        DEREF_MUTABLE_SOURCE_LAUNDERING,

        "c14-deref-mutable-source.sha",

    );

    assert_move_conflict_rejected_routes(

        RAW_POINTER_FIELD_CALL_ESCAPE,

        "c14-pointer-call-escape.sha",

    );

    assert_move_conflict_rejected_routes(

        PARAMETER_RAW_POINTER_FIELD_SOURCE_BORROW,

        "c14-parameter-pointer-field.sha",

    );

    assert_move_conflict_rejected_routes(CALL_STORED_SOURCE_BORROW, "c14-call-stored.sha");

    assert_move_conflict_rejected_routes(

        VOID_CALL_STORED_SOURCE_BORROW,

        "c14-void-call-stored.sha",

    );

    assert_move_conflict_rejected_routes(

        PARAMETER_CALL_STORED_SOURCE_BORROW,

        "c14-parameter-call-stored.sha",

    );

    c19_cross_block_copied_reference_use_rejects_both_routes();

    c20_copied_reference_cast_preserves_taint_in_shipping_mir();

    c21_divergent_reference_join_fails_closed();

    c22_same_reference_join_identity_remains_legal();

    c23_unrelated_copied_reference_read_before_move_remains_legal();

    c24_unresolved_reference_dereference_fails_closed();

    c25_raw_pointer_field_target_laundering_is_rejected();

    c26_raw_pointer_field_read_before_move_remains_legal();

    c27_raw_pointer_distinct_field_target_laundering_is_rejected();

    c28_raw_pointer_distinct_field_read_before_move_remains_legal();

    c29_raw_pointer_field_reassignment_clears_old_target();

    c30_raw_pointer_struct_construct_target_laundering_is_rejected();

    c31_raw_pointer_divergent_field_join_fails_closed();

    c32_raw_pointer_same_field_join_remains_legal();

    c33_raw_pointer_cast_copy_target_laundering_is_rejected();

    c34_unresolved_pointer_dereference_fails_closed();

    c35_safe_reference_field_read_before_move_remains_legal();

    c37_inline_asm_pointer_input_fails_closed();

    c38_call_unwind_retains_old_pointer_identity();

    c39_missing_local_target_read_fails_closed();

    c40_missing_local_dead_target_remains_legal();

    c41_missing_field_target_read_fails_closed();

    c42_missing_field_dead_target_remains_legal();

    c43_call_shared_unwind_retains_old_pointer_identity();

    c44_inline_asm_shared_unwind_retains_old_pointer_identity();

    c45_struct_construct_fallback_target_laundering_is_rejected();

    c46_missing_untainted_local_target_read_fails_closed();

    c47_missing_untainted_field_target_read_fails_closed();

}



#[test]

fn c15_append_result_alias_destination_is_rejected() {

    for arena in [false, true] {

        let compiled = compile(ALIAS_DESTINATION, "c15.sha", arena, false, false);

        assert_rejected(&compiled, arena, "c15");

        assert!(

            compiled.text.contains("errorE40012"),

            "c15 {} must retain B25A alias rejection: {}",

            route(arena),

            compiled.text

        );

    }

}



#[test]

fn c16_void_result_binding_is_rejected_even_with_force() {

    assert_rejected_routes(VOID_BINDING, "c16.sha", true);

}



#[test]

fn c17_raw_runtime_symbol_remains_unsupported() {

    assert_rejected_routes(RAW_SYMBOL, "c17.sha", true);

}



#[test]

fn c18_gate_copy_exception_is_exact_call_only() {

    assert_eq!(

        synthetic_move_status(

            "shahin_array_push_move",

            MoveTransferClass::CallArgument,

            false,

            false,

        ),

        ObligationStatus::Satisfied

    );

    for (symbol, kind, wrong_position, with_destination) in [

        (

            "shahin_array_push",

            MoveTransferClass::CallArgument,

            false,

            false,

        ),

        (

            "shahin_array_push_move",

            MoveTransferClass::CallArgument,

            true,

            false,

        ),

        (

            "shahin_array_push_move",

            MoveTransferClass::Bind,

            false,

            false,

        ),

        (

            "shahin_array_push_move",

            MoveTransferClass::CallArgument,

            false,

            true,

        ),

    ] {

        assert_eq!(

            synthetic_move_status(symbol, kind, wrong_position, with_destination),

            ObligationStatus::Failed,

            "gate exception leaked to {symbol} {kind:?} wrong_position={wrong_position} destination={with_destination}"

        );

    }

}



fn c19_cross_block_copied_reference_use_rejects_both_routes() {

    for arena in [false, true] {

        let compiled = compile(

            CROSS_BLOCK_COPIED_REFERENCE,

            "c19-cross-block-copied-reference.sha",

            arena,

            false,

            true,

        );

        assert_rejected(&compiled, arena, "c19");

        assert!(

            compiled.text.contains("[GATE-REPORT] verdict=Reject"),

            "c19 {} gate: {}",

            route(arena),

            compiled.text

        );

        assert!(

            compiled.text.contains("[OGA-MOVE-FALSE-MOVE]"),

            "c19 {} exact move obligation: {}",

            route(arena),

            compiled.text

        );

        assert!(

            mir_has_cross_block_copied_reference_dereference(&compiled.mir)

                && compiled.mir.contains("shahin_array_push_move"),

            "c19 {} shipping MIR:\n{}",

            route(arena),

            compiled.mir

        );

    }

}



fn c20_copied_reference_cast_preserves_taint_in_shipping_mir() {

    assert_eq!(

        synthetic_copied_reference_status(SyntheticReferenceCopy::Use),

        ObligationStatus::Failed

    );

    assert_eq!(

        synthetic_copied_reference_status(SyntheticReferenceCopy::Cast),

        ObligationStatus::Failed

    );

    assert_eq!(

        synthetic_copied_reference_status(SyntheticReferenceCopy::CleanCast),

        ObligationStatus::Satisfied

    );

}



fn c21_divergent_reference_join_fails_closed() {

    let legacy = compile(

        DIVERGENT_REFERENCE_JOIN,

        "c21-divergent-reference-join.sha",

        false,

        false,

        false,

    );

    assert_rejected(&legacy, false, "c21");

    assert!(legacy.text.contains("[GATE-REPORT] verdict=Reject"));

    assert!(legacy.text.contains("[OGA-MOVE-FALSE-MOVE]"));



    let arena = compile(

        DIVERGENT_REFERENCE_JOIN,

        "c21-divergent-reference-join.sha",

        true,

        false,

        false,

    );

    assert_rejected(&arena, true, "c21");

    assert!(

        arena.text.contains("NLL validation failed")

            || (arena.text.contains("[GATE-REPORT] verdict=Reject")

                && arena.text.contains("[OGA-MOVE-FALSE-MOVE]")),

        "c21 arena must fail closed: {}",

        arena.text

    );

    assert_eq!(

        synthetic_reference_join_status(true),

        ObligationStatus::Failed

    );

    assert_eq!(

        synthetic_reference_join_status(false),

        ObligationStatus::Satisfied

    );

}



fn c22_same_reference_join_identity_remains_legal() {

    assert_runs(

        SAME_REFERENCE_JOIN_READ_BEFORE_MOVE,

        "c22-same-reference-join.sha",

        &["30", "30"],

        true,

    );

}



fn c23_unrelated_copied_reference_read_before_move_remains_legal() {

    assert_runs(

        UNRELATED_COPIED_REFERENCE_READ_BEFORE_MOVE,

        "c23-unrelated-copied-reference.sha",

        &["40", "30"],

        true,

    );

}



fn c24_unresolved_reference_dereference_fails_closed() {

    assert_eq!(

        synthetic_copied_reference_status(SyntheticReferenceCopy::UnresolvedCast),

        ObligationStatus::Failed

    );

}



fn assert_ninth_legacy_program(source: &str, name: &str, expected: &[&str]) {

    let compiled = compile(source, name, false, false, false);

    assert_program(&compiled, false, name, expected);

}



fn assert_ninth_target_rejected(source: &str, name: &str, arena_diagnostic: Option<&str>) {

    for arena in [false, true] {

        let compiled = compile(source, name, arena, false, true);

        assert_rejected(&compiled, arena, name);

        if !arena {

            assert!(

                compiled.mir.contains("shahin_array_push_move"),

                "{} must retain the shipping exact call: {}",

                name,

                compiled.text

            );

            assert!(

                compiled.text.contains("[GATE-REPORT] verdict=Reject")

                    && compiled.text.contains("[OGA-MOVE-FALSE-MOVE]"),

                "{} must reject the exact move obligation: {}",

                name,

                compiled.text

            );

        } else if let Some(diagnostic) = arena_diagnostic {

            assert!(

                compiled.text.contains(diagnostic),

                "{} must retain the independent Arena diagnostic {}: {}",

                name,

                diagnostic,

                compiled.text

            );

        }

    }

}



fn c25_raw_pointer_field_target_laundering_is_rejected() {

    assert_ninth_target_rejected(

        RAW_POINTER_FIELD_TARGET_LAUNDERING,

        "c25-raw-pointer-field-target.sha",

        Some("[ARENA BORROW CONFLICT]"),

    );

}



fn c26_raw_pointer_field_read_before_move_remains_legal() {

    assert_ninth_legacy_program(

        RAW_POINTER_FIELD_READ_BEFORE_MOVE,

        "c26-raw-pointer-field-read.sha",

        &["30", "30"],

    );

}



fn c27_raw_pointer_distinct_field_target_laundering_is_rejected() {

    assert_ninth_target_rejected(

        RAW_POINTER_DISTINCT_FIELD_TARGET_LAUNDERING,

        "c27-distinct-field-target.sha",

        None,

    );

}



fn c28_raw_pointer_distinct_field_read_before_move_remains_legal() {

    assert_ninth_legacy_program(

        RAW_POINTER_DISTINCT_FIELD_READ_BEFORE_MOVE,

        "c28-distinct-field-read.sha",

        &["30", "30"],

    );

}



fn c29_raw_pointer_field_reassignment_clears_old_target() {

    assert_ninth_legacy_program(

        RAW_POINTER_FIELD_REASSIGNMENT_READ_BEFORE_MOVE,

        "c29-field-reassignment.sha",

        &["40", "30"],

    );

}



fn c30_raw_pointer_struct_construct_target_laundering_is_rejected() {

    assert_ninth_target_rejected(

        RAW_POINTER_STRUCT_CONSTRUCT_TARGET_LAUNDERING,

        "c30-struct-construct-target.sha",

        None,

    );

}



fn c31_raw_pointer_divergent_field_join_fails_closed() {

    assert_ninth_target_rejected(

        RAW_POINTER_DIVERGENT_FIELD_JOIN,

        "c31-divergent-field-join.sha",

        None,

    );

}



fn c32_raw_pointer_same_field_join_remains_legal() {

    assert_ninth_legacy_program(

        RAW_POINTER_SAME_FIELD_JOIN_READ_BEFORE_MOVE,

        "c32-same-field-join.sha",

        &["30", "30"],

    );

}



fn c33_raw_pointer_cast_copy_target_laundering_is_rejected() {

    assert_ninth_target_rejected(

        RAW_POINTER_CAST_COPY_TARGET_LAUNDERING,

        "c33-cast-copy-target.sha",

        None,

    );

}



fn c34_unresolved_pointer_dereference_fails_closed() {

    assert_eq!(

        synthetic_copied_reference_status(SyntheticReferenceCopy::UnresolvedPointer),

        ObligationStatus::Failed

    );

}



fn c35_safe_reference_field_read_before_move_remains_legal() {

    assert_ninth_legacy_program(

        SAFE_REFERENCE_FIELD_READ_BEFORE_MOVE,

        "c35-safe-reference-field-read.sha",

        &["30", "30"],

    );

}



fn c37_inline_asm_pointer_input_fails_closed() {

    assert_eq!(

        synthetic_pointer_escape_status(SyntheticPointerEscape::InlineAsm),

        ObligationStatus::Failed,

        "c37 InlineAsm pointer input must taint its numeric output"

    );

}



fn c38_call_unwind_retains_old_pointer_identity() {

    assert_eq!(

        synthetic_pointer_escape_status(SyntheticPointerEscape::CallUnwind),

        ObligationStatus::Failed,

        "c38 call destination must not clear the old pointer on unwind"

    );

}



fn c39_missing_local_target_read_fails_closed() {

    assert_eq!(

        synthetic_missing_join_status(SyntheticMissingJoin::LocalRead),

        ObligationStatus::Failed

    );

}



fn c40_missing_local_dead_target_remains_legal() {

    assert_eq!(

        synthetic_missing_join_status(SyntheticMissingJoin::LocalDead),

        ObligationStatus::Satisfied

    );

}



fn c41_missing_field_target_read_fails_closed() {

    assert_eq!(

        synthetic_missing_join_status(SyntheticMissingJoin::FieldRead),

        ObligationStatus::Failed

    );

}



fn c42_missing_field_dead_target_remains_legal() {

    assert_eq!(

        synthetic_missing_join_status(SyntheticMissingJoin::FieldDead),

        ObligationStatus::Satisfied

    );

}



fn c43_call_shared_unwind_retains_old_pointer_identity() {

    assert_eq!(

        synthetic_pointer_escape_status(SyntheticPointerEscape::CallSharedUnwind),

        ObligationStatus::Failed,

        "c43 shared call destination must not clear the old pointer on unwind"

    );

}



fn c44_inline_asm_shared_unwind_retains_old_pointer_identity() {

    assert_eq!(

        synthetic_pointer_escape_status(SyntheticPointerEscape::InlineAsmSharedUnwind),

        ObligationStatus::Failed,

        "c44 shared InlineAsm output must not clear the old pointer on unwind"

    );

}



fn c45_struct_construct_fallback_target_laundering_is_rejected() {

    assert_eq!(

        synthetic_struct_construct_fallback_status(),

        ObligationStatus::Failed,

        "c45 StructConstruct fallback must preserve the raw-pointer field target"

    );

}



fn c46_missing_untainted_local_target_read_fails_closed() {

    assert_eq!(

        synthetic_missing_join_status(SyntheticMissingJoin::LocalReadUnalias),

        ObligationStatus::Failed,

        "c46 missing local target must fail closed without alias taint"

    );

}



fn c47_missing_untainted_field_target_read_fails_closed() {

    assert_eq!(

        synthetic_missing_join_status(SyntheticMissingJoin::FieldReadUnalias),

        ObligationStatus::Failed,

        "c47 missing field target must fail closed without alias taint"

    );

}


const STR_PUSH_POSITIVE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = مصفوفة_جديدة(4)
    متغير ن = "مرحبا"
    مصفوفة_أضف_نص(م, ن)
    متغير قيمة = مصفوفة_مرجع(م, 4)
    اطبع_نص(قيمة)
    أرجع 0
}
"#;

#[test]
fn str_push_move_positive_control() {
    assert_runs(STR_PUSH_POSITIVE, "str_push_positive.sha", &["مرحبا"], false);
}

#[derive(Clone, Copy)]
enum SyntheticMissingLayout {
    FieldRead,
    StructConstruct,
}

fn synthetic_missing_layout_status(kind: SyntheticMissingLayout) -> ObligationStatus {
    let number = tid(0);
    let array = tid(1);
    let reference = tid(3);
    let pointer = tid(4);
    let aggregate = tid(5);
    let mut props = TypePropertyMap::new();
    props.set(0, shahin::type_properties::TypeProperties::copy_type());
    props.set(1, shahin::type_properties::TypeProperties::move_type());

    let mut mir = MirFunction::new();
    for ty in [array, number, aggregate, reference, pointer, number] {
        mir.add_local(ty, Mutability::Mutable, None);
    }
    // Deliberately no struct_layouts entry for `aggregate`: field identity is
    // unknown to the walk, so it must fail closed when taint may be involved.
    mir.add_block();
    for local in 0..6 {
        mir.blocks[0]
            .instructions
            .push(Instruction::StorageLive(local));
    }
    mir.blocks[0].instructions.push(Instruction::Assign(
        place(3),
        Rvalue::Borrow(reference, BorrowKind::Shared, place(1)),
    ));
    match kind {
        SyntheticMissingLayout::FieldRead => {
            mir.blocks[0].instructions.push(Instruction::Assign(
                Place::Local {
                    local: 2,
                    projection: vec![Projection::Field(0)],
                },
                Rvalue::Use(pointer, copy(3, 3)),
            ));
            mir.blocks[0].instructions.push(Instruction::Assign(
                place(4),
                Rvalue::FieldAccess {
                    result_ty: pointer,
                    object: copy(2, 5),
                    field: "ع".to_string(),
                    struct_type: "حامل".to_string(),
                },
            ));
            mir.blocks[0].instructions.push(Instruction::Assign(
                place(5),
                Rvalue::Cast(number, copy(4, 4), number),
            ));
        }
        SyntheticMissingLayout::StructConstruct => {
            mir.blocks[0].instructions.push(Instruction::Assign(
                place(2),
                Rvalue::StructConstruct {
                    result_ty: aggregate,
                    fields: vec![("ع".to_string(), copy(3, 3))],
                    struct_type: "حامل".to_string(),
                },
            ));
        }
    }
    finish_synthetic_numeric_move(&mut mir, 0, &[5, 4, 3, 2]);
    synthetic_move_obligation(&mir, props, MoveTransferClass::CallArgument)
}

/// B25B closure control: numeric move-append fails closed.
///
/// - Unknown field identity (missing struct layout) with alias taint on a
///   field read or struct construction fails closed (OGA-MOVE Failed).
/// - Missing join targets fail closed for locals and fields, with or without
///   alias taint.
/// - Dead missing targets stay legal, so this is judgement, not blanket reject.
/// - Program level: laundering through an opaque pointer channel is rejected
///   in the gate on both routes.
#[test]
fn b25b_numeric_move_append_fail_closed_control() {
    for (label, kind) in [
        (
            "field read with unknown layout",
            SyntheticMissingLayout::FieldRead,
        ),
        (
            "struct construct with unknown layout",
            SyntheticMissingLayout::StructConstruct,
        ),
    ] {
        assert_eq!(
            synthetic_missing_layout_status(kind),
            ObligationStatus::Failed,
            "b25b closure: {label} must fail closed"
        );
    }
    for (label, kind) in [
        (
            "local join missing target",
            SyntheticMissingJoin::LocalRead,
        ),
        (
            "field join missing target",
            SyntheticMissingJoin::FieldRead,
        ),
        (
            "untainted local join missing target",
            SyntheticMissingJoin::LocalReadUnalias,
        ),
        (
            "untainted field join missing target",
            SyntheticMissingJoin::FieldReadUnalias,
        ),
    ] {
        assert_eq!(
            synthetic_missing_join_status(kind),
            ObligationStatus::Failed,
            "b25b closure: {label} must fail closed"
        );
    }
    assert_eq!(
        synthetic_missing_join_status(SyntheticMissingJoin::LocalDead),
        ObligationStatus::Satisfied,
        "b25b closure: dead missing local target must remain legal"
    );
    assert_eq!(
        synthetic_missing_join_status(SyntheticMissingJoin::FieldDead),
        ObligationStatus::Satisfied,
        "b25b closure: dead missing field target must remain legal"
    );
    assert_move_conflict_rejected_routes(
        POINTER_BIT_SOURCE_LAUNDERING,
        "b25b-fail-closed-pointer-bit.sha",
    );
    assert_move_conflict_rejected_routes(
        DEREF_STORE_SOURCE_LAUNDERING,
        "b25b-fail-closed-deref-store.sha",
    );
}
