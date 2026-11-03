    newest.map(|(_, path)| path).ok_or_else(|| {
        format!(
            "لم أجد مترجمًا مبنيًا لشاهين.\n\n\
             اضغط «بناء المترجم» في الشريط العلوي، أو ابنه من جذر المشروع:\n  \
             cargo build --release --bin shahin\n\n\
             بحثت في مجلدات target تحت: {}\n\
             فإن كان المترجم موجودًا في مكان آخر فعيّن SHAHIN_BIN إلى مساره الكامل.",
            compiler.display()
        )
    })
