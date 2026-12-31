//! مُحمِّل المكتبة القياسية لـ Shahin
//! stdlib_loader.rs — Standard Library Loader
//!
//! يقوم هذا الوحدة بـ:
//! 1. البحث عن مجلد `stdlib/` بجانب المترجم
//! 2. قراءة ملفات .sha المحددة والإبلاغ عنها
//! 3. توفير ترويسة المكتبة القياسية كمصدر رموز للملفات المستوردة
//!
//! ملاحظة مهمة: لا يتم دمج كود المكتبة القياسية في كود المستخدم قبل التحليل.
//! الدوال الخارجية تُربط عبر `runtime_abi` (جداول الرموز)، ودمج المصدر كان
//! يسبب أخطاء تحليل دلالية كاذبة (مثل تضارب أنواع مصفوفات التعداد الداخلية).

use std::fs;
use std::path::PathBuf;

/// قائمة ملفات المكتبة القياسية التي تُحمَّل تلقائياً
/// مرتّبة حسب التبعية (dependencies first)
pub const STDLIB_FILES: &[&str] = &[
    "نظام.sha",    // النواة الأساسية (core intrinsics)
    "نصوص.sha",    // أدوات النصوص
    "مصفوفة.sha",  // المصفوفات الثابتة والديناميكية
    "قاموس.sha",   // القواميس (HashMap)
    "اخطاء.sha",   // إدارة الأخطاء
    "ملفات.sha",   // الملفات والنظام
    "رياضيات.sha", // الدوال الرياضية
    "وقت.sha",     // دوال الوقت
    "عشوائي.sha",  // الأرقام العشوائية
];

/// نتيجة تحميل المكتبة القياسية
pub struct StdlibResult {
    /// كود المستخدم (بدون دمج المكتبة القياسية)
    pub combined_source: String,
    /// قائمة الملفات التي تم تحميلها
    pub loaded_files: Vec<String>,
    /// قائمة الملفات التي لم توجد (تحذيرات)
    pub missing_files: Vec<String>,
}

/// إيجاد مجلد المكتبة القياسية بمسار ثابت لا يعتمد على cwd أو ملف المصدر.
pub fn find_stdlib_dir(_source_file: Option<&str>) -> PathBuf {
    // التجاوز الصريح مرجعي؛ إذا كان غير صالح فسيفشل التحميل بدل اختيار نسخة أخرى.
    if let Some(override_dir) = std::env::var_os("SHAHIN_STDLIB_DIR") {
        return PathBuf::from(override_dir);
    }

    // في الحزم المنشورة: بجانب المترجم أو في share/shahin/stdlib.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let candidates = [
                exe_dir.join("stdlib"),
                exe_dir.join("../share/shahin/stdlib"),
            ];
            if let Some(candidate) = candidates.into_iter().find(|path| path.is_dir()) {
                return candidate;
            }
        }
    }

    // في بناء التطوير: جذر المشروع المثبت وقت البناء، لا مجلد العمل الحالي.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("stdlib")
}

/// تحميل ملفات المكتبة القياسية والتحقق من وجودها
pub fn load_stdlib(user_source: &str, source_file: Option<&str>) -> StdlibResult {
    let stdlib_dir = find_stdlib_dir(source_file);
    let mut loaded = Vec::new();
    let mut missing = Vec::new();

    for filename in STDLIB_FILES {
        let file_path = stdlib_dir.join(filename);
        match fs::read_to_string(&file_path) {
            Ok(_content) => {
                loaded.push(filename.to_string());
            }
            Err(_) => {
                // الملف غير موجود — نسجّل تحذيراً ونكمل
                missing.push(filename.to_string());
            }
        }
    }

    // نُعيد كود المستخدم كما هو — لا ندمج المكتبة القياسية.
    // الدوال الخارجية تُربط عبر runtime_abi، ودمج المصدر كان يسبب
    // أخطاء تحليل دلالية كاذبة في البرامج التي تستخدم المصفوفات بشكل عام.
    StdlibResult {
        combined_source: user_source.to_string(),
        loaded_files: loaded,
        missing_files: missing,
    }
}

/// إرجاع رأس المكتبة القياسية فقط (بدون كود المستخدم)
/// يستخدمه المحلل الدلالي عند تحليل الملفات المستوردة
pub fn get_stdlib_header(source_file: Option<&str>) -> String {
    let stdlib_dir = find_stdlib_dir(source_file);
    let mut header = String::new();

    header.push_str("// === بداية المكتبة القياسية (تحميل تلقائي) ===\n");

    for filename in STDLIB_FILES {
        let file_path = stdlib_dir.join(filename);
        match fs::read_to_string(&file_path) {
            Ok(content) => {
                header.push_str(&format!("// --- {} ---\n", filename));
                header.push_str(&content);
                header.push('\n');
            }
            Err(_) => {}
        }
    }

    header.push_str("// === نهاية المكتبة القياسية ===\n\n");
    header
}

#[cfg(test)]
mod tests {
    use super::{find_stdlib_dir, load_stdlib};

    #[test]
    fn stdlib_resolution_does_not_depend_on_source_directory_or_cwd() {
        let source = "Z:/definitely-missing-project/src/main.sha";
        let directory = find_stdlib_dir(Some(source));
        assert!(
            directory.is_absolute(),
            "stdlib path must be absolute: {directory:?}"
        );
        assert!(
            directory.is_dir(),
            "stdlib directory must exist: {directory:?}"
        );

        let result = load_stdlib("", Some(source));
        assert!(
            result.missing_files.is_empty(),
            "required stdlib files missing from {directory:?}: {:?}",
            result.missing_files
        );
    }
}
