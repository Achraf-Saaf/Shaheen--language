# RWQ-01 — ملخص المدقّق الخارجي لتطبيق «دفتر»

- الوقت المحلي: 2026-12-31T02:50:57+01:00
- المترجم: `D:\wtd\wtd\target\release\shahin.exe`
- بصمة المترجم SHA-256: `e6fd048496f8d8566c435072d0f4b78076b8248c7723753504fc83a41d472dff`
- عقد التسجيل المسبق SHA-256: `e2cf97a8fd15faea4f2f447baeeac4dc531cfe7d22d5e14a6bd2db92184d4724`
- **الحكم: نجاح مع فجوات — غير مؤهل لبيتا**
- الفحوص التشغيلية: اجتازت
- الفجوات الحاجبة: application_max_id_add, application_sum_overflow, schema_float_amount, schema_float_amount_rewrite, schema_float_id

## البناء والاختبارات

| المسار | ترجمة | علامة النجاح | output.exe | `--pkg build` rc | `--pkg build` ترجم | اختبارات ناجحة/فاشلة | `--pkg test` rc |
|---|---|---|---|---|---|---|---|
| legacy | True | True | True | 1 | True | 6/0 | 0 |
| arena | True | True | True | 1 | True | 6/0 | 0 |

## السيناريوهات

| المسار | سيناريو المستخدم | مصفوفة الأخطاء | الترميز والاقتباس |
|---|---|---|---|
| legacy | 17/17 | 55/55 | 7/7 |
| arena | 17/17 | 55/55 | 7/7 |

## تطابق المسارين

- السيناريو: متطابق (17 خطوة)
- الأخطاء: متطابق (55 حالة)
- الترميز: متطابق (7 خطوة)
- الفجوات الموثقة: متطابقة (5 حالة)

### فجوات موثقة حاجبة للتأهيل (مصنفة بين مكتبة وتطبيق)

- [legacy] `schema_float_amount`: rc=0 stdout='#1 | دخل | 5 | أ\n' (التصنيف: stdlib; JSON type 2 conflates integer and double; جيسون_احصل_عدد truncates double to integer without an is_integer accessor)
- [legacy] `schema_float_id`: rc=0 stdout='#1 | دخل | 5 | أ\n' (التصنيف: stdlib; JSON type 2 conflates integer and double; جيسون_احصل_عدد truncates double to integer without an is_integer accessor)
- [legacy] `schema_float_amount_rewrite`: rc=0 stdout='تمت الإضافة: #2\n' (التصنيف: stdlib; JSON type 2 conflates integer and double; جيسون_احصل_عدد truncates double to integer without an is_integer accessor)
- [legacy] `application_max_id_add`: rc=0 stdout='تمت الإضافة: #-9223372036854775808\n' (التصنيف: application; adding one to the maximum signed 64-bit identifier wraps and writes an invalid negative identifier)
- [legacy] `application_sum_overflow`: rc=0 stdout='عدد السجلات: 2\nإجمالي الدخل: -9223372036854775808\nإجمالي المصروف: 0\nالرصيد: -9223372036854775808\n' (التصنيف: application; summing valid positive amounts past the signed 64-bit limit wraps instead of reporting overflow)
- [arena] `schema_float_amount`: rc=0 stdout='#1 | دخل | 5 | أ\n' (التصنيف: stdlib; JSON type 2 conflates integer and double; جيسون_احصل_عدد truncates double to integer without an is_integer accessor)
- [arena] `schema_float_id`: rc=0 stdout='#1 | دخل | 5 | أ\n' (التصنيف: stdlib; JSON type 2 conflates integer and double; جيسون_احصل_عدد truncates double to integer without an is_integer accessor)
- [arena] `schema_float_amount_rewrite`: rc=0 stdout='تمت الإضافة: #2\n' (التصنيف: stdlib; JSON type 2 conflates integer and double; جيسون_احصل_عدد truncates double to integer without an is_integer accessor)
- [arena] `application_max_id_add`: rc=0 stdout='تمت الإضافة: #-9223372036854775808\n' (التصنيف: application; adding one to the maximum signed 64-bit identifier wraps and writes an invalid negative identifier)
- [arena] `application_sum_overflow`: rc=0 stdout='عدد السجلات: 2\nإجمالي الدخل: -9223372036854775808\nإجمالي المصروف: 0\nالرصيد: -9223372036854775808\n' (التصنيف: application; summing valid positive amounts past the signed 64-bit limit wraps instead of reporting overflow)

التفاصيل الكاملة في `evidence/e2e_report.json`.

