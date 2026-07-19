//! مُحمِّل المكتبة القياسية لـ Shahin
//! stdlib_loader.rs — Standard Library Loader
//!
//! يقوم هذا الوحدة بـ:
//! 1. البحث عن مجلد `stdlib/` بجانب المترجم
//! 2. قراءة ملفات .sha المحددة
//! 3. دمجها في الكود المصدري قبل التحليل
//! 4. حل الاستيرادات (imports) ودمج الملفات المستوردة

use std::fs;
use std::path::{Path, PathBuf};

/// قائمة ملفات المكتبة القياسية التي تُحمَّل تلقائياً
/// مرتّبة حسب التبعية (dependencies first)
const STDLIB_FILES: &[&str] = &[
    "نظام.sha",    // النواة الأساسية (core intrinsics)
    "نصوص.sha",    // أدوات النصوص
    "مصفوفة.sha",  // المصفوفات الثابتة والديناميكية
    "قاموس.sha",  // القواميس (HashMap)
    "اخطاء.sha",   // إدارة الأخطاء
    "ملفات.sha",   // الملفات والنظام
    "رياضيات.sha", // الدوال الرياضية
    "وقت.sha",     // دوال الوقت
    "عشوائي.sha",  // الأرقام العشوائية
];

/// نتيجة تحميل المكتبة القياسية
pub struct StdlibResult {
    /// الكود المدمج (هيدر المكتبة + كود المستخدم)
    pub combined_source: String,
    /// قائمة الملفات التي تم تحميلها
    pub loaded_files: Vec<String>,
    /// قائمة الملفات التي لم توجد (تحذيرات)
    pub missing_files: Vec<String>,
}

/// إيجاد مجلد المكتبة القياسية بجانب ملف المصدر أو المترجم
pub fn find_stdlib_dir(source_file: Option<&str>) -> PathBuf {
    // 1. البحث بجانب ملف المصدر
    if let Some(src) = source_file {
        let src_path = Path::new(src);
        if let Some(parent) = src_path.parent() {
            let candidate = parent.join("stdlib");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }

    // 2. البحث بجانب المترجم (exe path)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let candidate = exe_dir.join("stdlib");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }

    // 3. البحث في المسار الحالي
    PathBuf::from("src/stdlib")
}

/// تحميل ملفات المكتبة القياسية ودمجها مع كود المستخدم
pub fn load_stdlib(user_source: &str, source_file: Option<&str>) -> StdlibResult {
    let stdlib_dir = find_stdlib_dir(source_file);
    let mut header = String::new();
    let mut loaded = Vec::new();
    let mut missing = Vec::new();

    header.push_str("// === بداية المكتبة القياسية (تحميل تلقائي) ===\n");

    for filename in STDLIB_FILES {
        let file_path = stdlib_dir.join(filename);
        match fs::read_to_string(&file_path) {
            Ok(content) => {
                header.push_str(&format!("// --- {} ---\n", filename));
                // نتجاهل أسطر التعليقات في البداية (// ...)
                // ونضيف المحتوى مباشرة
                header.push_str(&content);
                header.push('\n');
                loaded.push(filename.to_string());
            }
            Err(_) => {
                // الملف غير موجود — نسجّل تحذيراً ونكمل
                missing.push(filename.to_string());
            }
        }
    }

    header.push_str("// === نهاية المكتبة القياسية ===\n\n");

    // دمج رأس المكتبة القياسية مع كود المستخدم (مع بقاء أسطر الاستيراد)
    let combined = format!("{}{}", header, user_source);

    StdlibResult {
        combined_source: combined,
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
