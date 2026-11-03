    // Some of this compiler's own banners are double-encoded; saying so keeps
    // the user from reading garbled Latin letters as an error in their program,
    // and keeps the IDE from guessing what the garbled line meant to say.
    if looks_mojibake(&compiler_output) {
        warning = Some(
            "بعض العناوين التي يطبعها هذا المترجم عن نفسه مشوَّهة الترميز: بايتات UTF-8 في \
             كلماتها العربية فُسِّرت كما لو كانت Windows-1252 ثم أُعيد ترميزها، فخرجت حروفًا \
             لاتينية مشوَّهة. هذا عيب في بناء المترجم لا في برنامجك. المقاطع التي ظهرت عربية \
             سليمة — كتقارير الأخطاء — مقروءة كما هي، والرسائل الإنجليزية وأكواد الخطأ والفواصل \
             التي بحروف ASCII موثوقة؛ وأما السطور المشوَّهة فلا يخمّن المحرر ماذا كانت تريد أن \
             تقول."
                .to_string(),
        );
    }
