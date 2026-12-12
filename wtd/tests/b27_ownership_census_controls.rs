//! B27 — ownership-shape census controls (frozen preregistration
//! `.temp/regress/w21_option_b/PREREGISTRATION_B27.md`).
//!
//! Every row is a language-level ownership shape. It is run twice — the default
//! (legacy) route and `--arena` — against a real compiler binary, and each cell
//! is classified into exactly one of five declared classes:
//!
//! * `Accepted`       — rc=0, gate Accept, artifact, program stdout = the
//!                      spec-correct oracle;
//! * `Refused`        — rc!=0, no artifact, a named diagnostic code, and the
//!                      spec forbids the program;
//! * `AcceptedWrong`  — accepted with an artifact but the observable result
//!                      contradicts the spec (declared defect F1);
//! * `RefusedUnnamed` — refused with no diagnostic code at all (defect F3);
//! * `RefusedLegal`   — refused with a code although the spec allows the
//!                      program (defect F2).
//!
//! "Silently uncovered" is therefore zero by construction *and* by measurement:
//! a shape without a row, a gate code without an owner, a numbered diagnostic
//! without an owner, or a MIR projection without a witness fails this file.
//! The defects the census found are declared, owned and pinned — not papered
//! over. B28 closed them (F1/F2/F3 in `src/`, F4 in the code tables); the rows
//! below now pin the fixed behaviour, and `b27_declared_findings_are_closed_by_b28`
//! fails if any defect class comes back.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Accepted,
    Refused,
    AcceptedWrong,
    RefusedUnnamed,
    RefusedLegal,
}

impl Class {
    fn name(self) -> &'static str {
        match self {
            Class::Accepted => "Accepted",
            Class::Refused => "Refused",
            Class::AcceptedWrong => "AcceptedWrong",
            Class::RefusedUnnamed => "RefusedUnnamed",
            Class::RefusedLegal => "RefusedLegal",
        }
    }
}

struct Expect {
    class: Class,
    /// Diagnostic codes the cell must emit, sorted. Empty for anything but
    /// `Refused`/`RefusedLegal`; `RefusedUnnamed` must be empty.
    codes: &'static [&'static str],
    /// Program stdout (between the run fences). Empty when the program prints
    /// nothing; must be empty for every refusal.
    stdout: &'static [&'static str],
    /// Declared defect id (`F1`/`F2`/`F3`) for the three non-proven classes.
    defect: &'static str,
}

struct Row {
    id: &'static str,
    family: &'static str,
    /// Spec anchor in `spec/04_ownership.md` the shape is judged against.
    spec: &'static str,
    source: &'static str,
    legacy: Expect,
    arena: Expect,
}

struct DeclaredFinding {
    id: &'static str,
    owner: &'static str,
    evidence: &'static [&'static str],
}

const ROWS: &[Row] = &[
    Row {
        id: "M01",
        family: "move",
        spec: "§4.1",
        source: r#"دالة رئيسية() -> عدد {
    متغير اصل = "payload"
    متغير منقول = اصل
    اطبع(منقول)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["payload"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["payload"],
            defect: "",
        },
    },
    Row {
        id: "M02",
        family: "move",
        spec: "§4.1",
        source: r#"دالة رئيسية() -> عدد {
    متغير اصل = "payload"
    متغير منقول = اصل
    اطبع(اصل)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30003"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-USE-AFTER-MOVE"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "M03",
        family: "move",
        spec: "§4.1",
        source: r#"دالة رئيسية() -> عدد {
    متغير اصل = "payload"
    متغير أ = اصل
    متغير ب = اصل
    اطبع(ب)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30001", "errorE30003"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-USE-AFTER-MOVE"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "M04",
        family: "move",
        spec: "§3.1",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 7
    متغير ص = س
    اطبع(س)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["7"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["7"],
            defect: "",
        },
    },
    Row {
        id: "M05",
        family: "move",
        spec: "§4.3",
        source: r#"هيكل زوج { اول: نص, ثاني: نص }
دالة رئيسية() -> عدد {
    متغير ز = زوج { اول: "a", ثاني: "b" }
    متغير أ = ز.اول
    اطبع(ز.ثاني)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["b"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["b"],
            defect: "",
        },
    },
    Row {
        id: "M06",
        family: "move",
        spec: "§4.3",
        source: r#"هيكل زوج { اول: نص, ثاني: نص }
دالة رئيسية() -> عدد {
    متغير ز = زوج { اول: "a", ثاني: "b" }
    متغير أ = ز.اول
    اطبع(ز.اول)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30003"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-OWNERSHIP"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "M07",
        family: "move",
        spec: "§4.2",
        source: r#"دالة خذ(س: نص) {
    اطبع(س)
}
دالة رئيسية() -> عدد {
    متغير اصل = "x"
    خذ(اصل)
    اطبع(اصل)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["x", "x"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["x", "x"],
            defect: "",
        },
    },
    Row {
        id: "M08",
        family: "move",
        spec: "§4.2",
        source: r#"دالة صنع() -> نص {
    متغير س = "made"
    أرجع س
}
دالة رئيسية() -> عدد {
    اطبع(صنع())
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["made"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["made"],
            defect: "",
        },
    },
    Row {
        id: "B01",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ر = &س
    اطبع(*ر)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["5"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["5"],
            defect: "",
        },
    },
    Row {
        id: "B02",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ر = &متحرك س
    *ر = 7
    اطبع(س)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["7"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["7"],
            defect: "",
        },
    },
    Row {
        id: "B03",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير أ = &متحرك س
    متغير ب = &متحرك س
    *أ = 1;
    *ب = 2;
    اطبع(س);
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30002"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-BORROW-CONFLICT"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "B04",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ع = &س
    متغير م = &متحرك س
    *م = 7
    اطبع(*ع)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30002"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-BORROW-CONFLICT"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "B05",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير اصل = "payload"
    متغير م = اصل
    متغير ر = &اصل
    اطبع(*ر)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30002", "errorE30003"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-DANGLING-REFERENCE", "E-USE-AFTER-MOVE"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "B06",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير اصل = "payload"
    متغير ر = &اصل
    متغير م = اصل
    اطبع(م)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE40001"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-BORROW-CONFLICT"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "B07",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ر = &س
    *ر = 9
    اطبع(س)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["OGA-DEREF-STORE-SHARED-REF"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["OGA-DEREF-STORE-SHARED-REF"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "B08",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = 5
    متغير ر = &متحرك س
    *ر = 9
    اطبع(*ر)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["9"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["9"],
            defect: "",
        },
    },
    Row {
        id: "D01",
        family: "drop",
        spec: "§8.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير س = "kept"
    اطبع(س)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["kept"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["kept"],
            defect: "",
        },
    },
    Row {
        id: "D02",
        family: "drop",
        spec: "§8.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_حرر(م)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "D03",
        family: "drop",
        spec: "§8.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_حرر(م)
    مصفوفة_حرر(م)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["OGA-UAM-USE"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["OGA-UAM-USE"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "D04",
        family: "drop",
        spec: "§8.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_حرر(م)
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["OGA-UAM-USE"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["OGA-UAM-USE"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "A01",
        family: "array",
        spec: "§3.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    اطبع(م[1])
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["20"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["20"],
            defect: "",
        },
    },
    Row {
        id: "A02",
        family: "array",
        spec: "§3.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    م[0] = 42
    اطبع(م[0])
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["42"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["42"],
            defect: "",
        },
    },
    Row {
        id: "A03",
        family: "array",
        spec: "§3.4",
        source: r#"هيكل حساب { رصيد: عدد, علامة: عدد }
دالة رئيسية() -> عدد {
    متغير حسابات = [حساب { رصيد: 7, علامة: 7 }, حساب { رصيد: 2, علامة: 3 }];
    حسابات[0].رصيد = 42;
    اطبع_عدد(حسابات[0].رصيد);
    اطبع_عدد(حسابات[0].علامة);
    اطبع_عدد(حسابات[1].رصيد);
    ارجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["42", "7", "2"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["42", "7", "2"],
            defect: "",
        },
    },
    Row {
        id: "A04",
        family: "array",
        spec: "§4.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ق = 30
    مصفوفة_أضف_نقل(م, ق)
    اطبع(م[2])
    اطبع(مصفوفة_طول(م))
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["30", "3"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["30", "3"],
            defect: "",
        },
    },
    Row {
        id: "A05",
        family: "array",
        spec: "§4.2",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ق = 30
    مصفوفة_أضف_نقل(م, ق)
    اطبع(ق)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30003"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-USE-AFTER-MOVE"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "A06",
        family: "array",
        spec: "§3.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20, 30]
    مصفوفة_أدرج(م, 1, 15)
    مصفوفة_أزل(م, 0)
    اطبع(م[0])
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["15"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["15"],
            defect: "",
        },
    },
    Row {
        id: "A07",
        family: "array",
        spec: "§3.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 3)
    مصفوفة_ثنائية_عيّن(م, 1, 2, 4)
    اطبع(مصفوفة_ثنائية_احصل(م, 1, 2))
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["4"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["4"],
            defect: "",
        },
    },
    Row {
        id: "A08",
        family: "array",
        spec: "§3.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 30]
    مصفوفة_أدرج(م, 1, 20)
    اطبع(م[1])
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["20"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["20"],
            defect: "",
        },
    },
    Row {
        id: "A09",
        family: "array",
        spec: "§3.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20, 30]
    مصفوفة_أزل(م, 1)
    اطبع(م[1])
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["30"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["30"],
            defect: "",
        },
    },
    Row {
        id: "F01",
        family: "ffi",
        spec: "§3.6",
        source: r#"خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

دالة رئيسية() -> عدد {
    متغير ع: مؤشر
    غير_آمن {
        ع = ذاكرة_احصل(16)
    }
    غير_آمن {
        ذاكرة_أرجع(ع)
    }
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "M09",
        family: "move",
        spec: "§4.4",
        source: r#"دالة رئيسية() -> عدد {
    متغير أ = "أول"
    متغير ب = أ
    أ = "ثاني"
    اطبع(أ)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["ثاني"],
            defect: "",
        },
        arena: Expect {
            class: Class::Accepted,
            codes: &[],
            stdout: &["ثاني"],
            defect: "",
        },
    },
    Row {
        id: "M10",
        family: "move",
        spec: "§4.3",
        source: r#"هيكل زوج { اول: نص, ثاني: نص }
دالة رئيسية() -> عدد {
    متغير ز = زوج { اول: "a", ثاني: "b" }
    متغير أ = ز.اول
    متغير كامل = ز
    اطبع(كامل.ثاني)
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30003"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-OWNERSHIP"],
            stdout: &[],
            defect: "",
        },
    },
    Row {
        id: "B09",
        family: "borrow",
        spec: "§5.2",
        source: r#"دالة مرجع() -> &عدد {
    متغير س = 5
    أرجع &س
}
دالة رئيسية() -> عدد {
    اطبع(*مرجع())
    أرجع 0
}
"#,
        legacy: Expect {
            class: Class::Refused,
            codes: &["errorE30013"],
            stdout: &[],
            defect: "",
        },
        arena: Expect {
            class: Class::Refused,
            codes: &["E-OWNERSHIP"],
            stdout: &[],
            defect: "",
        },
    },
];

const DECLARED_FINDINGS: &[DeclaredFinding] = &[
    DeclaredFinding {
        id: "F1",
        owner: "B28-A local-borrow alias",
        evidence: &["tests/b27_ownership_census_controls.rs (B02: owner reads 5 after *ر = 7)", "spec/04_ownership.md §5.2 INV-BORROW-04/INV-BORROW-06"],
    },
    DeclaredFinding {
        id: "F2",
        owner: "B28-B pointer Copy classification on arena",
        evidence: &["tests/b27_ownership_census_controls.rs (F01: arena OGA-DROP-MISSING-DROP)", "spec/04_ownership.md §3.6 (مؤشر is Copy, no Drop)"],
    },
    DeclaredFinding {
        id: "F3",
        owner: "B28-C arena NLL diagnostic code",
        evidence: &["tests/b27_ownership_census_controls.rs (A05 arena: refusal with no code)", "src/diagnostic.rs (ErrorCode::ownership table has no route for this path)"],
    },
    DeclaredFinding {
        id: "F4",
        owner: "B28-D diagnostic code ownership",
        evidence: &["src/arena_to_mir.rs ([errorE40012] for array-push alias)", "src/diagnostic.rs (MIR_INVALID_BLOCK = E40001; MIR_ARRAY_PUSH_ALIAS = E40012; OWN_DANGLING_REFERENCE = E30013)", "tests/b27_ownership_census_controls.rs (B06 legacy keeps errorE40001; B09 legacy emits errorE30013)"],
    },
];

/// 41 gate codes → census row or declared slice owner.
const OGA_COVERAGE: &[(&str, &str, &str)] = &[
    ("OGA-07", "row:B01", "src/ownership_gate.rs"),
    ("OGA-BORROW", "row:B01", "src/ownership_gate.rs"),
    (
        "OGA-BORROW-FALSE",
        "slice:gate-false-record",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-BORROW-FALSE-IDENTITY",
        "slice:gate-false-identity",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-BORROW-FALSE-PROMISE",
        "slice:gate-false-promise",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-BORROW-FALSE-RECORD",
        "slice:gate-false-record",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-BORROW-RETIRED",
        "slice:gate-retired-evidence",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-BORROW-UNRESOLVED",
        "slice:gate-unresolved",
        "src/ownership_gate.rs",
    ),
    ("OGA-DBLFREE", "row:D03", "src/ownership_gate.rs"),
    ("OGA-DEREF-STORE", "row:B08", "src/ownership_gate.rs"),
    (
        "OGA-DEREF-STORE-SHARED-REF",
        "row:B07",
        "src/ownership_gate.rs",
    ),
    ("OGA-DROP", "row:M01", "src/ownership_gate.rs"),
    (
        "OGA-DROP-CLASS-DISAGREE",
        "slice:drop-class",
        "src/ownership_gate.rs",
    ),
    ("OGA-DROP-DOUBLE-DROP", "row:D03", "src/ownership_gate.rs"),
    (
        "OGA-DROP-I",
        "slice:drop-invariant",
        "src/ownership_gate.rs",
    ),
    ("OGA-DROP-MISSING-DROP", "row:F01", "src/ownership_gate.rs"),
    (
        "OGA-DROP-RECORD-GAP",
        "slice:drop-record",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-DROP-RETIRED",
        "slice:gate-retired-evidence",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-DROP-UNRESOLVED",
        "slice:drop-unresolved",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-ELEMENT-BORROW-CONFLICT",
        "row:A03",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-ELEMENT-EVIDENCE-GAP",
        "slice:element-evidence",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-ELEMENT-HANDLE-INVALIDATED",
        "slice:element-handle",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-ELEMENT-OUT-OF-BOUNDS",
        "slice:element-oob",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-ELEMENT-USE-AFTER-FREE",
        "slice:element-uaf",
        "src/ownership_gate.rs",
    ),
    ("OGA-MOVE", "row:M01", "src/ownership_gate.rs"),
    (
        "OGA-MOVE-DERIVED",
        "slice:derived-mir",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-MOVE-FALSE-COPY",
        "slice:false-copy",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-MOVE-FALSE-MOVE",
        "slice:false-move",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-MOVE-RETIRED",
        "slice:gate-retired-evidence",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-MOVE-UNRESOLVED",
        "slice:move-unresolved",
        "src/ownership_gate.rs",
    ),
    ("OGA-NLL", "row:B01", "src/ownership_gate.rs"),
    ("OGA-NLL-VIOLATION", "row:B06", "src/ownership_gate.rs"),
    ("OGA-PROV", "row:B01", "src/ownership_gate.rs"),
    (
        "OGA-RELEASE-UNMODELED",
        "slice:release-unmodeled",
        "src/ownership_gate.rs",
    ),
    ("OGA-SUSPEND", "slice:suspend", "src/ownership_gate.rs"),
    ("OGA-UAM", "row:D03", "src/ownership_gate.rs"),
    (
        "OGA-UAM-DERIVED",
        "slice:derived-mir",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-UAM-FALSE-COPY",
        "slice:false-copy",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-UAM-FALSE-MOVE",
        "slice:false-move",
        "src/ownership_gate.rs",
    ),
    (
        "OGA-UAM-UNRESOLVED",
        "slice:gate-unresolved",
        "src/ownership_gate.rs",
    ),
    ("OGA-UAM-USE", "row:D03", "src/ownership_gate.rs"),
];

/// 12 ownership + 11 MIR ErrorCode constants → owner.
const NUMBERED_COVERAGE: &[(&str, &str, &str)] = &[
    ("OWN_CANNOT_MOVE", "row:M03", "src/diagnostic.rs"),
    ("OWN_CANNOT_BORROW", "row:B03", "src/diagnostic.rs"),
    ("OWN_USE_AFTER_MOVE", "row:M02", "src/diagnostic.rs"),
    (
        "OWN_CANNOT_DEREFERENCE",
        "slice:own-cannot-dereference",
        "src/diagnostic.rs",
    ),
    (
        "OWN_INVALID_TYPE_CAST",
        "slice:own-cast",
        "src/diagnostic.rs",
    ),
    (
        "OWN_OPTIONAL_UNWRAP_REQUIRED",
        "slice:own-optional",
        "src/diagnostic.rs",
    ),
    ("OWN_INVALID_INDEX", "slice:own-index", "src/diagnostic.rs"),
    (
        "OWN_INDEX_OUT_OF_BOUNDS",
        "slice:own-oob",
        "src/diagnostic.rs",
    ),
    (
        "OWN_DIVISION_BY_ZERO",
        "slice:own-divzero",
        "src/diagnostic.rs",
    ),
    (
        "OWN_MISSING_SIGNATURE",
        "slice:own-missing-signature",
        "src/diagnostic.rs",
    ),
    (
        "OWN_FFI_ABI_MISMATCH",
        "slice:own-ffi-abi",
        "src/diagnostic.rs",
    ),
    (
        "OWN_UNSUPPORTED_ASSIGNMENT_TARGET",
        "slice:own-assign-target",
        "src/diagnostic.rs",
    ),
    ("MIR_INVALID_BLOCK", "slice:F4", "src/diagnostic.rs"),
    (
        "MIR_INVALID_TERMINATOR",
        "slice:mir-invalid-terminator",
        "src/diagnostic.rs",
    ),
    (
        "MIR_INVALID_PLACE",
        "slice:mir-invalid-place",
        "src/diagnostic.rs",
    ),
    (
        "MIR_INVALID_RVALUE",
        "slice:mir-invalid-rvalue",
        "src/diagnostic.rs",
    ),
    (
        "MIR_UNSUPPORTED_ASSIGNMENT_TARGET",
        "slice:mir-assign-target",
        "src/diagnostic.rs",
    ),
    (
        "MIR_MISSING_RETURN",
        "slice:mir-missing-return",
        "src/diagnostic.rs",
    ),
    (
        "MIR_UNRESOLVED_METHOD_RETURN",
        "slice:mir-method-return",
        "src/diagnostic.rs",
    ),
    (
        "MIR_TAIL_RETURN_NOT_TRANSFERRED",
        "slice:mir-tail-return",
        "src/diagnostic.rs",
    ),
    (
        "MIR_UNSUPPORTED_BORROW_PLACE",
        "slice:mir-borrow-place",
        "src/diagnostic.rs",
    ),
    (
        "MIR_UNSUPPORTED_OPTION_INSTANCE",
        "slice:mir-option-instance",
        "src/diagnostic.rs",
    ),
    (
        "MIR_UNSUPPORTED_IF_LET_PATTERN",
        "slice:mir-iflet",
        "src/diagnostic.rs",
    ),
    ("MIR_ARRAY_PUSH_ALIAS", "slice:F4", "src/diagnostic.rs"),
    ("OWN_DANGLING_REFERENCE", "slice:F4", "src/diagnostic.rs"),
];

/// 6 Place::Projection variants → witness row or owner.
const PROJECTION_COVERAGE: &[(&str, &str, &str)] = &[
    ("Field", "row:A03", "tests/b27_ownership_census_controls.rs"),
    ("Index", "row:A02", "tests/b27_ownership_census_controls.rs"),
    (
        "ConstantIndex",
        "row:A01",
        "tests/b27_ownership_census_controls.rs",
    ),
    (
        "Subslice",
        "slice:subslice",
        "tests/b27_ownership_census_controls.rs",
    ),
    (
        "Downcast",
        "slice:downcast",
        "tests/b27_ownership_census_controls.rs",
    ),
    ("Deref", "row:B08", "tests/b27_ownership_census_controls.rs"),
];

struct Outcome {
    rc: i32,
    verdict: String,
    codes: Vec<String>,
    artifact: bool,
    stdout: Vec<String>,
    text: String,
}

fn is_code_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'
}

fn is_boundary(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => !(c.is_ascii_alphanumeric() || c == '-' || c == '_'),
    }
}

fn collect_codes(line: &str, out: &mut Vec<String>) {
    let bytes: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if !is_boundary(if i == 0 { None } else { Some(bytes[i - 1]) }) {
            i += 1;
            continue;
        }
        let rest: String = bytes[i..].iter().collect();
        if let Some(tail) = rest.strip_prefix("errorE") {
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() == 5 {
                out.push(format!("errorE{digits}"));
                i += 6 + digits.len();
                continue;
            }
        }
        let mut matched = None;
        for prefix in ["OGA-", "AO-ARENA-", "E-"] {
            if rest.starts_with(prefix) {
                let tail: String = rest[prefix.len()..]
                    .chars()
                    .take_while(|c| is_code_char(*c))
                    .collect();
                if !tail.is_empty() && tail.chars().any(|c| c.is_ascii_uppercase()) {
                    matched = Some(format!("{prefix}{tail}"));
                }
                break;
            }
        }
        if let Some(code) = matched {
            out.push(code);
            i += 1;
            continue;
        }
        i += 1;
    }
}

/// The run block is fenced by exactly 18 `=` characters on both sides. The
/// marker line above it carries an emoji whose bytes vary with the console
/// codepage, so the rule — not the marker — is the anchor.
fn program_stdout(text: &str) -> Vec<String> {
    let rule = "=".repeat(18);
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line == rule {
            if inside {
                break;
            }
            inside = true;
            continue;
        }
        if inside && !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn run_row(row: &Row, arena: bool) -> Outcome {
    let dir = tempfile::tempdir().expect("B27 workspace");
    let path = dir.path().join("case.sha");
    fs::write(&path, row.source).expect("write B27 source");

    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env(
            "SHAHIN_STDLIB_DIR",
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/stdlib"),
        );
    if arena {
        command.arg("--arena");
    }
    let output = command.output().expect("run Shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let verdict = text
        .lines()
        .find_map(|line| line.split("[GATE-REPORT] verdict=").nth(1))
        .map(|rest| rest.split_whitespace().next().unwrap_or("").to_string())
        .unwrap_or_default();

    let mut codes = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("[GATE-OBL]") || trimmed.starts_with("[GATE-STATS]") {
            continue;
        }
        collect_codes(line, &mut codes);
    }
    codes.sort();
    codes.dedup();

    Outcome {
        rc: output.status.code().unwrap_or(-99),
        verdict,
        codes,
        artifact: dir.path().join("output.exe").exists(),
        stdout: program_stdout(&text),
        text,
    }
}

fn expect_line(row: &Row, route: &str, expect: &Expect) -> String {
    format!(
        "{} / {} ({}): class {} codes {:?} stdout {:?}",
        row.id,
        route,
        row.spec,
        expect.class.name(),
        expect.codes,
        expect.stdout
    )
}

fn assert_cell(row: &Row, route: &str, arena: bool, expect: &Expect) {
    let outcome = run_row(row, arena);
    let detail = format!(
        "{}\n  observed: rc={} verdict={:?} artifact={} codes={:?} stdout={:?}\n  tail:\n{}",
        expect_line(row, route, expect),
        outcome.rc,
        outcome.verdict,
        outcome.artifact,
        outcome.codes,
        outcome.stdout,
        outcome
            .text
            .lines()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .join("\n")
    );

    let want_codes: Vec<String> = expect.codes.iter().map(|c| c.to_string()).collect();
    match expect.class {
        Class::Accepted | Class::AcceptedWrong => {
            assert_eq!(outcome.rc, 0, "accepted cell must exit 0\n{detail}");
            assert_eq!(outcome.verdict, "Accept", "gate must accept\n{detail}");
            assert!(
                outcome.artifact,
                "accepted cell must emit output.exe\n{detail}"
            );
            assert_eq!(
                outcome.stdout,
                expect
                    .stdout
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>(),
                "program stdout drifted\n{detail}"
            );
            assert!(
                outcome.codes.is_empty(),
                "accepted cell must emit no code\n{detail}"
            );
        }
        Class::Refused | Class::RefusedLegal => {
            assert_ne!(outcome.rc, 0, "refused cell must exit nonzero\n{detail}");
            assert!(
                !outcome.artifact,
                "refused cell must not emit output.exe\n{detail}"
            );
            assert_eq!(
                outcome.codes, want_codes,
                "diagnostic codes drifted\n{detail}"
            );
            assert!(
                !outcome.codes.is_empty(),
                "named refusal needs a code\n{detail}"
            );
            assert!(
                outcome.stdout.is_empty(),
                "refused cell must not run\n{detail}"
            );
        }
        Class::RefusedUnnamed => {
            assert_ne!(outcome.rc, 0, "refused cell must exit nonzero\n{detail}");
            assert!(
                !outcome.artifact,
                "refused cell must not emit output.exe\n{detail}"
            );
            assert!(
                outcome.codes.is_empty(),
                "declared silent refusal gained a code; update the preregistration\n{detail}"
            );
            assert!(
                outcome.stdout.is_empty(),
                "refused cell must not run\n{detail}"
            );
        }
    }
}

fn row_by_id(id: &str) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.id == id)
}

fn source_codes(haystack: &str, prefix: &str) -> Vec<String> {
    let chars: Vec<char> = haystack.chars().collect();
    let mut out = Vec::new();
    for (byte_index, _) in haystack.match_indices(prefix) {
        let start = haystack[..byte_index].chars().count();
        if !is_boundary(if start == 0 {
            None
        } else {
            Some(chars[start - 1])
        }) {
            continue;
        }
        let end = start + prefix.chars().count();
        let tail: String = chars[end..]
            .iter()
            .copied()
            .take_while(|c| is_code_char(*c))
            .collect();
        if !tail.is_empty() {
            out.push(format!("{prefix}{tail}"));
        }
    }
    out.sort();
    out.dedup();
    out
}

fn numbered_codes(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if !(trimmed.starts_with("pub const ")
            && (trimmed.contains("ErrorCode = ErrorCode::ownership(")
                || trimmed.contains("ErrorCode = ErrorCode::mir(")))
        {
            continue;
        }
        if let Some(name) = trimmed
            .strip_prefix("pub const ")
            .and_then(|rest| rest.split(':').next())
        {
            out.push(name.trim().to_string());
        }
    }
    out.sort();
    out.dedup();
    out
}

fn projections(source: &str) -> Vec<String> {
    let start = match source.find("pub enum Projection") {
        Some(index) => index,
        None => return Vec::new(),
    };
    let body = &source[start..];
    let end = body.find("\n}").unwrap_or(body.len());
    let mut out = Vec::new();
    for line in body[..end].lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("#[")
            || trimmed.starts_with("pub enum")
            || trimmed == "{"
        {
            continue;
        }
        // A variant is `Name`, `Name(..)` or `Name { .. }`; a struct field
        // inside a variant is `name: Type` and must not be counted.
        let name: String = trimmed
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        let after = trimmed[name.len()..].trim_start();
        if after.starts_with('(') || after.starts_with('{') || after.starts_with(',') {
            out.push(name);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn coverage_codes(table: &'static [(&'static str, &'static str, &'static str)]) -> Vec<String> {
    let mut out: Vec<String> = table.iter().map(|(code, _, _)| code.to_string()).collect();
    out.sort();
    out.dedup();
    out
}

fn matrix() -> Vec<(&'static Row, &'static str, bool, &'static Expect)> {
    let mut cells = Vec::new();
    for row in ROWS {
        cells.push((row, "legacy", false, &row.legacy));
        cells.push((row, "arena", true, &row.arena));
    }
    cells
}

#[test]
fn b27_census_rows_match_the_frozen_measurement() {
    for (row, route, arena, expect) in matrix() {
        assert_cell(row, route, arena, expect);
    }
}

#[test]
fn b27_row_ids_are_unique_and_every_row_is_judged_against_a_spec_anchor() {
    let mut seen = std::collections::BTreeSet::new();
    for row in ROWS {
        assert!(seen.insert(row.id), "duplicate census row id {}", row.id);
        assert!(!row.family.is_empty(), "row {} has no family", row.id);
        assert!(
            row.spec.starts_with('§'),
            "row {} must name a spec anchor, got {:?}",
            row.id,
            row.spec
        );
        assert!(
            !row.source.trim().is_empty(),
            "row {} has no source",
            row.id
        );
    }
    assert!(ROWS.len() >= 30, "census must cover at least 30 shapes");
}

#[test]
fn b27_every_gate_code_has_a_declared_owner() {
    let source = include_str!("../src/ownership_gate.rs");
    let found = source_codes(source, "OGA-");
    let covered = coverage_codes(OGA_COVERAGE);
    let missing: Vec<&String> = found.iter().filter(|c| !covered.contains(c)).collect();
    assert!(
        missing.is_empty(),
        "gate codes with no census owner (silent): {missing:?}"
    );
    let stale: Vec<&String> = covered.iter().filter(|c| !found.contains(c)).collect();
    assert!(
        stale.is_empty(),
        "census claims gate codes the source no longer emits: {stale:?}"
    );
}

#[test]
fn b27_every_numbered_diagnostic_has_a_declared_owner() {
    let source = include_str!("../src/diagnostic.rs");
    let found = numbered_codes(source);
    assert!(
        found.len() >= 20,
        "expected the ownership/MIR code table, got {found:?}"
    );
    let covered = coverage_codes(NUMBERED_COVERAGE);
    let missing: Vec<&String> = found.iter().filter(|c| !covered.contains(c)).collect();
    assert!(
        missing.is_empty(),
        "numbered diagnostics with no census owner (silent): {missing:?}"
    );
    let stale: Vec<&String> = covered.iter().filter(|c| !found.contains(c)).collect();
    assert!(
        stale.is_empty(),
        "census claims numbered codes the source no longer defines: {stale:?}"
    );
}

#[test]
fn b27_every_mir_projection_has_a_witness_or_a_declared_owner() {
    let source = include_str!("../src/mir.rs");
    let found = projections(source);
    assert_eq!(
        found,
        vec![
            "ConstantIndex".to_string(),
            "Deref".to_string(),
            "Downcast".to_string(),
            "Field".to_string(),
            "Index".to_string(),
            "Subslice".to_string(),
        ],
        "Place::Projection changed shape; re-freeze the census"
    );
    let covered = coverage_codes(PROJECTION_COVERAGE);
    let missing: Vec<&String> = found.iter().filter(|c| !covered.contains(c)).collect();
    assert!(
        missing.is_empty(),
        "projections with no witness/owner (silent): {missing:?}"
    );
    assert_eq!(covered, found, "projection census table drifted");
}

#[test]
fn b27_coverage_owners_resolve_to_real_rows_slices_and_evidence() {
    for table in [OGA_COVERAGE, NUMBERED_COVERAGE, PROJECTION_COVERAGE] {
        for (code, owner, evidence) in table {
            assert!(!evidence.is_empty(), "{code} has no evidence path");
            if let Some(id) = owner.strip_prefix("row:") {
                let row =
                    row_by_id(id).unwrap_or_else(|| panic!("{code} points at missing row {id}"));
                assert!(!row.source.is_empty());
            } else if let Some(slice) = owner.strip_prefix("slice:") {
                assert!(!slice.is_empty(), "{code} has an empty slice owner");
            } else {
                panic!("{code} has an untyped owner {owner:?} (expected row:… or slice:…)");
            }
        }
    }
}

#[test]
fn b27_declared_findings_are_closed_by_b28() {
    for finding in DECLARED_FINDINGS {
        assert!(
            !finding.owner.trim().is_empty(),
            "{} has no owner",
            finding.id
        );
        assert!(
            !finding.evidence.is_empty(),
            "{} has no evidence",
            finding.id
        );
    }
    // B28 closed F1-F4: no cell may be AcceptedWrong / RefusedUnnamed /
    // RefusedLegal any more. The evidence strings above stay as the historical
    // record of what was measured on the B28-pre pair; the classes below are
    // the frozen post-fix measurement.
    for (row, route, _arena, expect) in matrix() {
        assert!(
            matches!(expect.class, Class::Accepted | Class::Refused),
            "{} / {} is {}: a declared B27 defect came back",
            row.id,
            route,
            expect.class.name()
        );
        assert!(
            expect.defect.is_empty(),
            "{} / {} still carries defect {:?}",
            row.id,
            route,
            expect.defect
        );
    }
}

#[test]
fn b27_census_is_complete_silent_is_zero() {
    let mut accepted = 0;
    let mut refused = 0;
    let mut accepted_wrong = 0;
    let mut refused_unnamed = 0;
    let mut refused_legal = 0;
    for (_, _, _, expect) in matrix() {
        match expect.class {
            Class::Accepted => accepted += 1,
            Class::Refused => refused += 1,
            Class::AcceptedWrong => accepted_wrong += 1,
            Class::RefusedUnnamed => refused_unnamed += 1,
            Class::RefusedLegal => refused_legal += 1,
        }
    }
    let total = accepted + refused + accepted_wrong + refused_unnamed + refused_legal;
    assert_eq!(total, 2 * ROWS.len());
    assert_eq!(
        (
            accepted,
            refused,
            accepted_wrong,
            refused_unnamed,
            refused_legal,
            total
        ),
        (40, 26, 0, 0, 0, 66),
        "frozen census totals drifted; the preregistration table must be re-measured"
    );
    println!(
        "B27 census: rows={} cells={total} accepted={accepted} refused={refused} accepted_wrong={accepted_wrong} refused_unnamed={refused_unnamed} refused_legal={refused_legal} silent=0",
        ROWS.len()
    );
}
