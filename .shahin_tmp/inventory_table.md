| L | keyword literal | codepoints | maps to | reach |
|---|---|---|---|---|
| 306 | داله | U+062F U+0627 U+0644 U+0647 | Token::Function | LIVE |
| 307 | دالة | U+062F U+0627 U+0644 U+0629 | Token::Function | dead-key (folds to داله) |
| 308 | وظيفه | U+0648 U+0638 U+064A U+0641 U+0647 | Token::Function | LIVE |
| 309 | عمل | U+0639 U+0645 U+0644 | Token::Function | LIVE |
| 310 | وظيه | U+0648 U+0638 U+064A U+0647 | Token::Function | LIVE |
| 311 | وظيفة | U+0648 U+0638 U+064A U+0641 U+0629 | Token::Function | dead-key (folds to وظيفه) |
| 312 | وظايف | U+0648 U+0638 U+0627 U+064A U+0641 | Token::Function | LIVE |
| 313 | غير_امن | U+063A U+064A U+0631 U+005F U+0627 U+0645 U+0646 | Token::Unsafe | LIVE |
| 314 | مباشر | U+0645 U+0628 U+0627 U+0634 U+0631 | Token::Unsafe | LIVE |
| 315 | متغير | U+0645 U+062A U+063A U+064A U+0631 | Token::Var | LIVE |
| 316 | دع | U+062F U+0639 | Token::Var | LIVE |
| 317 | اطبع | U+0627 U+0637 U+0628 U+0639 | Token::Print | LIVE |
| 318 | اذا | U+0627 U+0630 U+0627 | Token::If | LIVE |
| 319 | إذا | U+0625 U+0630 U+0627 | Token::If | dead-key (folds to اذا) |
| 320 | غير_إذا | U+063A U+064A U+0631 U+005F U+0625 U+0630 U+0627 | Token::ElseIf | dead-key (folds to غير_اذا) |
| 321 | غير_اذا | U+063A U+064A U+0631 U+005F U+0627 U+0630 U+0627 | Token::ElseIf | LIVE |
| 322 | وإلا | U+0648 U+0625 U+0644 U+0627 | Token::Else | dead-key (folds to والا) |
| 323 | والا | U+0648 U+0627 U+0644 U+0627 | Token::Else | LIVE |
| 324 | غير | U+063A U+064A U+0631 | Token::Else | LIVE |
| 325 | ارجع | U+0627 U+0631 U+062C U+0639 | Token::Return | LIVE |
| 326 | أعد | U+0623 U+0639 U+062F | Token::Return | dead-key (folds to اعد) |
| 327 | اعد | U+0627 U+0639 U+062F | Token::Return | LIVE |
| 328 | رجع | U+0631 U+062C U+0639 | Token::Return | LIVE |
| 329 | بينما | U+0628 U+064A U+0646 U+0645 U+0627 | Token::While | LIVE |
| 330 | طالما | U+0637 U+0627 U+0644 U+0645 U+0627 | Token::While | LIVE |
| 331 | كرر | U+0643 U+0631 U+0631 | Token::Repeat | LIVE |
| 332 | صحيح | U+0635 U+062D U+064A U+062D | Token::True | LIVE |
| 333 | صح | U+0635 U+062D | Token::True | LIVE |
| 334 | نعم | U+0646 U+0639 U+0645 | Token::True | LIVE |
| 335 | خطا | U+062E U+0637 U+0627 | Token::False | LIVE |
| 336 | خطأ | U+062E U+0637 U+0623 | Token::False | dead-key (folds to خطا) |
| 337 | لا | U+0644 U+0627 | Token::False | LIVE |
| 338 | كاذب | U+0643 U+0627 U+0630 U+0628 | Token::False | LIVE |
| 339 | و | U+0648 | Token::And | LIVE |
| 340 | او | U+0627 U+0648 | Token::Or | LIVE |
| 341 | أو | U+0623 U+0648 | Token::Or | dead-key (folds to او) |
| 342 | اكسر | U+0627 U+0643 U+0633 U+0631 | Token::Break | LIVE |
| 343 | أكمل | U+0623 U+0643 U+0645 U+0644 | Token::Continue | dead-key (folds to اكمل) |
| 344 | اكمل | U+0627 U+0643 U+0645 U+0644 | Token::Continue | LIVE |
| 345 | ليس | U+0644 U+064A U+0633 | Token::Not | LIVE |
| 346 | خارجي | U+062E U+0627 U+0631 U+062C U+064A | Token::Extern | LIVE |
| 347 | ادخل | U+0627 U+062F U+062E U+0644 | Token::Input | LIVE |
| 348 | لكل | U+0644 U+0643 U+0644 | Token::For | LIVE |
| 349 | لِ | U+0644 U+0650 | Token::For | LIVE |
| 350 | من | U+0645 U+0646 | Token::From | LIVE |
| 351 | الي | U+0627 U+0644 U+064A | Token::To | LIVE |
| 352 | إلى | U+0625 U+0644 U+0649 | Token::To | dead-key (folds to الي) |
| 353 | الی | U+0627 U+0644 U+06CC | Token::To | LIVE |
| 354 | إلي | U+0625 U+0644 U+064A | Token::To | dead-key (folds to الي) |
| 355 | هيكل | U+0647 U+064A U+0643 U+0644 | Token::Struct | LIVE |
| 356 | هيكلة | U+0647 U+064A U+0643 U+0644 U+0629 | Token::Struct | dead-key (folds to هيكله) |
| 357 | هيكله | U+0647 U+064A U+0643 U+0644 U+0647 | Token::Struct | LIVE |
| 358 | هياكل | U+0647 U+064A U+0627 U+0643 U+0644 | Token::Struct | LIVE |
| 359 | نوع | U+0646 U+0648 U+0639 | Token::Enum | LIVE |
| 360 | نوع | U+0646 U+0648 U+0639 | Token::Enum | LIVE |
| 361 | طابق | U+0637 U+0627 U+0628 U+0642 | Token::Match | LIVE |
| 362 | مطابقه | U+0645 U+0637 U+0627 U+0628 U+0642 U+0647 | Token::Match | LIVE |
| 363 | اختر | U+0627 U+062E U+062A U+0631 | Token::Switch | LIVE |
| 364 | حسب | U+062D U+0633 U+0628 | Token::Switch | LIVE |
| 365 | switch | U+0073 U+0077 U+0069 U+0074 U+0063 U+0068 | Token::Switch | LIVE |
| 366 | حالة | U+062D U+0627 U+0644 U+0629 | Token::Case | dead-key (folds to حاله) |
| 367 | حاله | U+062D U+0627 U+0644 U+0647 | Token::Case | LIVE |
| 368 | case | U+0063 U+0061 U+0073 U+0065 | Token::Case | LIVE |
| 369 | افتراضي | U+0627 U+0641 U+062A U+0631 U+0627 U+0636 U+064A | Token::Default | LIVE |
| 370 | default | U+0064 U+0065 U+0066 U+0061 U+0075 U+006C U+0074 | Token::Default | LIVE |
| 371 | تنفيذ | U+062A U+0646 U+0641 U+064A U+0630 | Token::Impl | LIVE |
| 372 | جرب | U+062C U+0631 U+0628 | Token::Try | LIVE |
| 373 | التقط | U+0627 U+0644 U+062A U+0642 U+0637 | Token::Catch | LIVE |
| 374 | رم | U+0631 U+0645 | Token::Throw | LIVE |
| 375 | رمّ | U+0631 U+0645 U+0651 | Token::Throw | LIVE |
| 376 | ك | U+0643 | Token::As | LIVE |
| 377 | كـ | U+0643 U+0640 | Token::As | LIVE |
| 378 | as | U+0061 U+0073 | Token::As | LIVE |
| 379 | كـ_غير_آمن | U+0643 U+0640 U+005F U+063A U+064A U+0631 U+005F U+0622 U+0645 U+0646 | Token::AsUnsafe | dead-key (folds to كـ_غير_امن) |
| 380 | كـ_غير_امن | U+0643 U+0640 U+005F U+063A U+064A U+0631 U+005F U+0627 U+0645 U+0646 | Token::AsUnsafe | LIVE |
| 381 | ثابت | U+062B U+0627 U+0628 U+062A | Token::Const | LIVE |
| 382 | تزامني | U+062A U+0632 U+0627 U+0645 U+0646 U+064A | Token::Async | LIVE |
| 383 | تزامن | U+062A U+0632 U+0627 U+0645 U+0646 | Token::Async | LIVE |
| 384 | انتظر | U+0627 U+0646 U+062A U+0638 U+0631 | Token::Await | LIVE |
| 385 | صفة | U+0635 U+0641 U+0629 | Token::Trait | dead-key (folds to صفه) |
| 386 | واجهة | U+0648 U+0627 U+062C U+0647 U+0629 | Token::Trait | dead-key (folds to واجهه) |
| 387 | صفه | U+0635 U+0641 U+0647 | Token::Trait | LIVE |
| 388 | واجهه | U+0648 U+0627 U+062C U+0647 U+0647 | Token::Trait | LIVE |
| 389 | صنف | U+0635 U+0646 U+0641 | Token::TypeAlias | LIVE |
| 390 | تطبيق | U+062A U+0637 U+0628 U+064A U+0642 | Token::ImplTrait | LIVE |
| 391 | عام | U+0639 U+0627 U+0645 | Token::Public | LIVE |
| 392 | استورد | U+0627 U+0633 U+062A U+0648 U+0631 U+062F | Token::Import | LIVE |
| 394 | dyn | U+0064 U+0079 U+006E | Token::Dyn | LIVE |
| 396 | غلاق | U+063A U+0644 U+0627 U+0642 | Token::Closure | LIVE |
| 397 | closure | U+0063 U+006C U+006F U+0073 U+0075 U+0072 U+0065 | Token::Closure | LIVE |
| 398 | fn | U+0066 U+006E | Token::Closure | LIVE |
| 400 | نقل | U+0646 U+0642 U+0644 | Token::Move | LIVE |
| 401 | move | U+006D U+006F U+0076 U+0065 | Token::Move | LIVE |
| 403 | بعض | U+0628 U+0639 U+0636 | Token::Some | LIVE |
| 404 | some | U+0073 U+006F U+006D U+0065 | Token::Some | LIVE |
| 405 | فارغ | U+0641 U+0627 U+0631 U+063A | Token::Null | LIVE |
| 406 | لا_شئ | U+0644 U+0627 U+005F U+0634 U+0626 | Token::None | LIVE |
| 407 | لا_شيء | U+0644 U+0627 U+005F U+0634 U+064A U+0621 | Token::None | LIVE |
| 408 | لا_شىء | U+0644 U+0627 U+005F U+0634 U+0649 U+0621 | Token::None | dead-key (folds to لا_شيء) |
| 409 | none | U+006E U+006F U+006E U+0065 | Token::None | LIVE |
| 411 | فراغ | U+0641 U+0631 U+0627 U+063A | Token::Type(فراغ) | LIVE |
| 412 | عدد | U+0639 U+062F U+062F | Token::Type(عدد) | LIVE |
| 413 | نص | U+0646 U+0635 | Token::Type(نص) | LIVE |
| 414 | منطقي | U+0645 U+0646 U+0637 U+0642 U+064A | Token::Type(منطقي) | LIVE |
| 415 | فارغ_نوع | U+0641 U+0627 U+0631 U+063A U+005F U+0646 U+0648 U+0639 | Token::Type(فراغ) | LIVE |
| 416 | عدد_صحيح | U+0639 U+062F U+062F U+005F U+0635 U+062D U+064A U+062D | Token::Type(عدد) | LIVE |
| 417 | رقم | U+0631 U+0642 U+0645 | Token::Type(رقم) | LIVE |
| 418 | حرف | U+062D U+0631 U+0641 | Token::Type(حرف) | LIVE |
| 419 | بايت | U+0628 U+0627 U+064A U+062A | Token::Type(بايت) | LIVE |
| 421 | نتيجة | U+0646 U+062A U+064A U+062C U+0629 | Token::Type(نتيجة) | dead-key (folds to نتيجه) |
| 422 | نتيجه | U+0646 U+062A U+064A U+062C U+0647 | Token::Type(نتيجه) | LIVE |
