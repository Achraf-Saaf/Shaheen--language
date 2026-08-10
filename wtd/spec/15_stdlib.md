# 15 Standard Library

## 15.1 Core Modules

| Module | Description |
|--------|-------------|
| نص | String manipulation |
| قائمة | Dynamic arrays |
| خريطة | Hash maps |
| إدخال_إخراج | Input/output |
| رياضيات | Math functions |
| وقت | Time/date |
| عشوائي | Random numbers |
| سلسلة | String utilities |

## 15.2 Preloaded Symbols

The following symbols are automatically available without import:

| Symbol | Type | Description |
|--------|------|-------------|
| اطبع | fn | Print to stdout |
| اطبع_خطأ | fn | Print to stderr |
| اقرأ_سطر | fn | Read line from stdin |
| عدد_عشوائي | fn | Random number |

## 15.3 Extension Traits

Standard library traits can be implemented for user types.

## 15.4 Invariants

- INV-40: stdlib functions have no side effects unless documented
- INV-41: stdlib APIs are stable across compiler versions
