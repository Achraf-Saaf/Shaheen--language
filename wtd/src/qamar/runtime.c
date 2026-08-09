#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <limits.h>
#include <time.h>
#include <math.h>

#ifdef _WIN32
#include <windows.h>
#else
#include <unistd.h>
#include <sys/time.h>
#endif

#define MAX_FILE_SIZE (10 * 1024 * 1024) // 10MB max file size
#define MAX_STRING_LENGTH (1024 * 1024) // 1MB max string

/**
 * Shahin Runtime - Core functions for the Shahin language
 * Provides support for prints, memory management and safety checks.
 */

// --- Memory Tracking for Leak Detection ---

typedef struct MemoryBlock {
    void* ptr;
    size_t size;
    int64_t allocation_id;
    struct MemoryBlock* next;
} MemoryBlock;

static MemoryBlock* memory_head = NULL;
static int64_t next_allocation_id = 1;
static int64_t total_allocated = 0;
static int64_t total_freed = 0;

// Track allocations for debugging
static void track_allocation(void* ptr, size_t size) {
    if (ptr == NULL) return;
    
    MemoryBlock* block = (MemoryBlock*)malloc(sizeof(MemoryBlock));
    if (block == NULL) return;
    
    block->ptr = ptr;
    block->size = size;
    block->allocation_id = next_allocation_id++;
    block->next = memory_head;
    memory_head = block;
    total_allocated += size;
}

static void untrack_allocation(void* ptr) {
    if (ptr == NULL) return;
    
    MemoryBlock** current = &memory_head;
    while (*current != NULL) {
        if ((*current)->ptr == ptr) {
            total_freed += (*current)->size;
            MemoryBlock* to_free = *current;
            *current = (*current)->next;
            free(to_free);
            return;
        }
        current = &(*current)->next;
    }
}

// --- Safety Checks ---

void panic_bounds_check(int64_t index, int64_t len) {
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ في الذاكرة (Memory Error)\n");
    fprintf(stderr, "محاولة الوصول لموقع خارج حدود المصفوفة!\n");
    fprintf(stderr, "الموقع المطلوب: %lld\n", (long long)index);
    fprintf(stderr, "طول المصفوفة: %lld\n", (long long)len);
    fprintf(stderr, "========================================\n");
    exit(1);
}

// Check index against array length - returns 1 if safe, 0 otherwise
int check_bounds_safe(int64_t index, int64_t len) {
    if (index < 0 || index >= len) {
        panic_bounds_check(index, len);
        return 0;
    }
    return 1;
}

// --- String Bounds Checking ---

// UTF-8 helpers: strings are stored as UTF-8 bytes, but Shahin string
// operations treat strings as sequences of Unicode codepoints.

// Count the number of Unicode codepoints in a null-terminated UTF-8 string
static int64_t utf8_codepoint_count(const char* s) {
    int64_t count = 0;
    const unsigned char* p = (const unsigned char*)s;
    while (*p) {
        if ((*p & 0xC0) != 0x80) count++;
        p++;
    }
    return count;
}

// Decode the Unicode codepoint at byte offset *index (advancing it past the
// encoded sequence) and return the codepoint.
static int64_t utf8_decode_at(const unsigned char* s, int64_t* index) {
    unsigned char c = s[*index];
    if (c < 0x80) {
        *index += 1;
        return (int64_t)c;
    } else if ((c & 0xE0) == 0xC0) {
        int64_t cp = ((int64_t)(c & 0x1F) << 6) | (s[*index + 1] & 0x3F);
        *index += 2;
        return cp;
    } else if ((c & 0xF0) == 0xE0) {
        int64_t cp = ((int64_t)(c & 0x0F) << 12) | ((int64_t)(s[*index + 1] & 0x3F) << 6) | (s[*index + 2] & 0x3F);
        *index += 3;
        return cp;
    } else if ((c & 0xF8) == 0xF0) {
        int64_t cp = ((int64_t)(c & 0x07) << 18) | ((int64_t)(s[*index + 1] & 0x3F) << 12) | ((int64_t)(s[*index + 2] & 0x3F) << 6) | (s[*index + 3] & 0x3F);
        *index += 4;
        return cp;
    }
    *index += 1;
    return (int64_t)c;
}

// Encode a Unicode codepoint as UTF-8, returning the number of bytes written
static int utf8_encode(int64_t cp, unsigned char* out) {
    if (cp < 0x80) {
        out[0] = (unsigned char)cp;
        return 1;
    } else if (cp < 0x800) {
        out[0] = (unsigned char)(0xC0 | (cp >> 6));
        out[1] = (unsigned char)(0x80 | (cp & 0x3F));
        return 2;
    } else if (cp < 0x10000) {
        out[0] = (unsigned char)(0xE0 | (cp >> 12));
        out[1] = (unsigned char)(0x80 | ((cp >> 6) & 0x3F));
        out[2] = (unsigned char)(0x80 | (cp & 0x3F));
        return 3;
    }
    out[0] = (unsigned char)(0xF0 | (cp >> 18));
    out[1] = (unsigned char)(0x80 | ((cp >> 12) & 0x3F));
    out[2] = (unsigned char)(0x80 | ((cp >> 6) & 0x3F));
    out[3] = (unsigned char)(0x80 | (cp & 0x3F));
    return 4;
}

// Get the number of Unicode codepoints in a string
int64_t shahin_strlen(void* str) {
    if (str == NULL) return 0;
    return utf8_codepoint_count((const char*)str);
}

// String substring - returns a new string covering codepoints [start, end)
char* shahin_string_substring(void* str, int64_t start, int64_t end) {
    if (str == NULL) return NULL;
    const unsigned char* s = (const unsigned char*)str;
    int64_t len = utf8_codepoint_count((const char*)s);
    
    // Bounds checking
    if (start < 0) start = 0;
    if (end > len) end = len;
    if (start >= end) {
        char* empty = (char*)malloc(1);
        empty[0] = '\0';
        return empty;
    }
    
    // Locate the byte offsets of codepoints start and end
    int64_t bpos = 0;
    for (int64_t i = 0; i < start; i++) {
        utf8_decode_at(s, &bpos);
    }
    int64_t byte_start = bpos;
    for (int64_t i = start; i < end; i++) {
        utf8_decode_at(s, &bpos);
    }
    int64_t byte_end = bpos;
    
    int64_t new_len = byte_end - byte_start;
    char* result = (char*)malloc(new_len + 1);
    memcpy(result, s + byte_start, new_len);
    result[new_len] = '\0';
    return result;
}

// String concatenation - returns a new string
char* shahin_string_concat(void* str1, void* str2) {
    if (str1 == NULL && str2 == NULL) {
        char* empty = (char*)malloc(1);
        empty[0] = '\0';
        return empty;
    }
    if (str1 == NULL) return strdup((const char*)str2);
    if (str2 == NULL) return strdup((const char*)str1);
    
    const char* s1 = (const char*)str1;
    const char* s2 = (const char*)str2;
    int64_t len1 = strlen(s1);
    int64_t len2 = strlen(s2);
    
    char* result = (char*)malloc(len1 + len2 + 1);
    strcpy(result, s1);
    strcat(result, s2);
    return result;
}

// String is empty
int64_t shahin_string_empty(void* str) {
    if (str == NULL) return 1;
    return strlen((const char*)str) == 0 ? 1 : 0;
}

// String find - returns index of substring or -1
int64_t shahin_string_find(void* str, void* pattern) {
    if (str == NULL || pattern == NULL) return -1;
    const char* s = (const char*)str;
    const char* p = (const char*)pattern;
    
    const char* found = strstr(s, p);
    if (found == NULL) return -1;
    return (int64_t)(found - s);
}

// String replace - returns a new string
char* shahin_string_replace(void* str, void* old, void* new) {
    if (str == NULL) return NULL;
    
    const char* s = (const char*)str;
    const char* o = (const char*)old;
    const char* n = (const char*)new;
    
    if (o == NULL || strlen(o) == 0) return strdup(s);
    
    // Find all occurrences
    int64_t s_len = strlen(s);
    int64_t o_len = strlen(o);
    int64_t n_len = n ? strlen(n) : 0;
    
    // Count occurrences
    int count = 0;
    const char* p = s;
    while ((p = strstr(p, o)) != NULL) {
        count++;
        p += o_len;
    }
    
    if (count == 0) return strdup(s);
    
    // Allocate result
    int64_t result_len = s_len - (count * o_len) + (count * n_len) + 1;
    char* result = (char*)malloc(result_len);
    
    // Perform replacement
    char* dest = result;
    p = s;
    while (*p) {
        const char* found = strstr(p, o);
        if (found == NULL) {
            strcpy(dest, p);
            break;
        }
        // Copy up to found
        int64_t prefix_len = found - p;
        memcpy(dest, p, prefix_len);
        dest += prefix_len;
        // Copy replacement
        if (n) {
            memcpy(dest, n, n_len);
            dest += n_len;
        }
        p = found + o_len;
    }
    
    return result;
}

// String to number
int64_t shahin_string_to_number(void* str) {
    if (str == NULL) return 0;
    return atoll((const char*)str);
}

// Number to string
char* shahin_number_to_string(int64_t num) {
    char* result = (char*)malloc(32);
    snprintf(result, 32, "%lld", (long long)num);
    return result;
}

// Panic for string index out of bounds
void panic_string_bounds_check(int64_t index, int64_t len) {
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ في الوصول للنص (String Index Error)\n");
    fprintf(stderr, "محاولة الوصول لموقع خارج حدود النص!\n");
    fprintf(stderr, "الموقع المطلوب: %lld\n", (long long)index);
    fprintf(stderr, "طول النص: %lld\n", (long long)len);
    fprintf(stderr, "========================================\n");
    exit(1);
}

// Check string index bounds - returns index if safe, otherwise panics
int64_t check_string_bounds(int64_t index, int64_t len) {
    if (index < 0 || index >= len) {
        panic_string_bounds_check(index, len);
        return 0;
    }
    return index;
}

// Check for potential integer overflow in size calculation
int check_size_safe(int64_t size) {
    if (size <= 0 || size > MAX_STRING_LENGTH) {
        fprintf(stderr, "\n========================================\n");
        fprintf(stderr, "❌ خطأ في حجم الذاكرة\n");
        fprintf(stderr, "حجم الطلب: %lld\n", (long long)size);
        fprintf(stderr, "الحد الأقصى: %d\n", MAX_STRING_LENGTH);
        fprintf(stderr, "========================================\n");
        return 0;
    }
    return 1;
}

// --- Division by Zero Check ---

void panic_divide_by_zero(int64_t divisor) {
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ رياضي: القسمة على صفر!\n");
    fprintf(stderr, "المقسوم عليه: %lld\n", (long long)divisor);
    fprintf(stderr, "========================================\n");
    exit(1);
}

// Check if division by zero would occur
int64_t safe_div_i64(int64_t a, int64_t b) {
    if (b == 0) {
        panic_divide_by_zero(b);
    }
    return a / b;
}

int64_t safe_rem_i64(int64_t a, int64_t b) {
    if (b == 0) {
        panic_divide_by_zero(b);
    }
    return a % b;
}

// --- Integer Overflow Check ---

void panic_integer_overflow(const char* operation, int64_t a, int64_t b) {
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ رياضي: تجاوز الأعداد الصحيحة!\n");
    fprintf(stderr, "العملية: %s\n", operation);
    fprintf(stderr, "القيمة أ: %lld\n", (long long)a);
    fprintf(stderr, "القيمة ب: %lld\n", (long long)b);
    fprintf(stderr, "========================================\n");
    exit(1);
}

// Safe addition with overflow check
int64_t safe_add_i64(int64_t a, int64_t b) {
    // Check for positive overflow
    if (b > 0 && a > INT64_MAX - b) {
        panic_integer_overflow("+", a, b);
    }
    // Check for negative overflow
    if (b < 0 && a < INT64_MIN - b) {
        panic_integer_overflow("+", a, b);
    }
    return a + b;
}

// Safe subtraction with overflow check
int64_t safe_sub_i64(int64_t a, int64_t b) {
    // Check for positive overflow
    if (b < 0 && a > INT64_MAX + b) {
        panic_integer_overflow("-", a, b);
    }
    // Check for negative overflow
    if (b > 0 && a < INT64_MIN + b) {
        panic_integer_overflow("-", a, b);
    }
    return a - b;
}

// Safe multiplication with overflow check
int64_t safe_mul_i64(int64_t a, int64_t b) {
    // Handle zero case first to avoid division by zero in checks
    if (a == 0 || b == 0) return 0;
    
    // Check for positive overflow
    if (a > 0 && b > 0 && a > INT64_MAX / b) {
        panic_integer_overflow("*", a, b);
    }
    // Check for negative overflow (positive * negative)
    if (a > 0 && b < 0 && b < INT64_MIN / a) {
        panic_integer_overflow("*", a, b);
    }
    // Check for negative overflow (negative * positive)
    if (a < 0 && b > 0 && a < INT64_MIN / b) {
        panic_integer_overflow("*", a, b);
    }
    // Check for negative overflow (negative * negative)
    if (a < 0 && b < 0 && b != 0 && a < INT64_MAX / b) {
        panic_integer_overflow("*", a, b);
    }
    return a * b;
}

// --- Bit Shift Overflow Check ---

void panic_shift_overflow(int64_t value, int64_t shift) {
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ رياضي: تجاوز حدود الإزاحة!");
    fprintf(stderr, "القيمة: %lld\n", (long long)value);
    fprintf(stderr, "مقدار الإزاحة: %lld\n", (long long)shift);
    fprintf(stderr, "الحد الأقصى: 63\n");
    fprintf(stderr, "========================================\n");
    exit(1);
}

// Safe left shift with bounds checking
int64_t safe_shl_i64(int64_t a, int64_t b) {
    // Check if shift amount is negative
    if (b < 0) {
        panic_shift_overflow(a, b);
    }
    // Check if shift amount is too large (undefined behavior in C)
    if (b >= 64) {
        panic_shift_overflow(a, b);
    }
    return a << b;
}

// Safe right shift with bounds checking
int64_t safe_shr_i64(int64_t a, int64_t b) {
    // Check if shift amount is negative
    if (b < 0) {
        panic_shift_overflow(a, b);
    }
    // Check if shift amount is too large
    if (b >= 64) {
        panic_shift_overflow(a, b);
    }
    return a >> b;
}

// --- Null Pointer Check ---

void panic_null_pointer(const char* operation) {
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ في الذاكرة: مؤشر فارغ (Null Pointer)!\n");
    fprintf(stderr, "العملية: %s\n", operation ? operation : "unknown");
    fprintf(stderr, "========================================\n");
    exit(1);
}

// Check if pointer is null before dereferencing
void* check_null_pointer(void* ptr, const char* operation) {
    if (ptr == NULL) {
        panic_null_pointer(operation);
    }
    return ptr;
}

// --- Printing Functions ---

void print_i64(int64_t val) {
    printf("%lld\n", (long long)val);
    fflush(stdout);
}

void print_i32(int32_t val) {
    printf("%d\n", val);
    fflush(stdout);
}

void print_float(float val) {
    printf("%f\n", val);
    fflush(stdout);
}

void print_double(double val) {
    printf("%f\n", val);
    fflush(stdout);
}

void print_i1(int val) {
    if (val) {
        printf("صحيح\n");
    } else {
        printf("خطا\n");
    }
    fflush(stdout);
}

void print_ptr(void* ptr) {
    printf("%p\n", ptr);
    fflush(stdout);
}

void print_str(const char* s) {
    if (s) {
        printf("%s\n", s);
    }
    fflush(stdout);
}

// Read integer from input
int64_t read_i64() {
    int64_t value;
    if (scanf("%lld", &value) == 1) {
        return value;
    }
    return 0;
}

// Read double from input
double read_double() {
    double value;
    if (scanf("%lf", &value) == 1) {
        return value;
    }
    return 0.0;
}

// Read string from input - returns heap-allocated string
char* read_str() {
    static char buffer[4096];
    if (fgets(buffer, sizeof(buffer), stdin) != NULL) {
        // Remove trailing newline if present
        size_t len = strlen(buffer);
        if (len > 0 && buffer[len-1] == '\n') {
            buffer[len-1] = '\0';
        }
        // Also handle carriage return for Windows
        len = strlen(buffer);
        if (len > 0 && buffer[len-1] == '\r') {
            buffer[len-1] = '\0';
        }
        // Allocate and return a copy
        char* result = (char*)malloc(len + 1);
        if (result) {
            strcpy(result, buffer);
        }
        return result;
    }
    return "";
}

// --- Array Functions ---

// Create a new array with given size (elements are void*)
void* shahin_array_new(int64_t size) {
    // Allocate: size * sizeof(void*) + space for metadata (length at start)
    int64_t metadata_size = sizeof(int64_t);
    int64_t total_size = metadata_size + (size * sizeof(void*));
    if (!check_size_safe(total_size)) {
        return NULL;
    }
    void* ptr = malloc((size_t)total_size);
    if (ptr != NULL) {
        track_allocation(ptr, (size_t)total_size);
        // Store length at the beginning
        *(int64_t*)ptr = size;
        // Zero out the array elements
        memset((char*)ptr + metadata_size, 0, (size_t)(size * sizeof(void*)));
    }
    return ptr;
}

// Get element at index from array
void* shahin_array_get(void* array, int64_t index) {
    if (array == NULL) {
        fprintf(stderr, "Error: null array access\n");
        return NULL;
    }
    int64_t len = *(int64_t*)array;
    if (index < 0 || index >= len) {
        fprintf(stderr, "Error: array index out of bounds: %lld (length: %lld)\n", (long long)index, (long long)len);
        return NULL;
    }
    void** arr = (void**)((char*)array + sizeof(int64_t));
    return arr[index];
}

// Set element at index in array
void shahin_array_set(void* array, int64_t index, void* value) {
    if (array == NULL) {
        fprintf(stderr, "Error: null array access\n");
        return;
    }
    int64_t len = *(int64_t*)array;
    if (index < 0 || index >= len) {
        fprintf(stderr, "Error: array index out of bounds: %lld (length: %lld)\n", (long long)index, (long long)len);
        return;
    }
    void** arr = (void**)((char*)array + sizeof(int64_t));
    arr[index] = value;
}

// Get array length
int64_t shahin_array_length(void* array) {
    if (array == NULL) {
        return 0;
    }
    return *(int64_t*)array;
}

// --- 2D Array Functions ---

// Create a new 2D array with given rows and columns
// Returns: pointer to flat array storing int64_t values directly
void* shahin_array2d_new(int64_t rows, int64_t cols) {
    // Store: rows (int64), cols (int64), then flat data array of int64_t
    int64_t total_size = rows * cols;
    
    if (!check_size_safe(total_size)) {
        return NULL;
    }
    
    // Total: 2 int64 for metadata + rows*cols int64 for data
    int64_t bytes_needed = (2 + total_size) * sizeof(int64_t);
    void* ptr = malloc((size_t)bytes_needed);
    
    if (ptr != NULL) {
        track_allocation(ptr, (size_t)bytes_needed);
        
        // Store rows and cols at the beginning
        *(int64_t*)ptr = rows;
        *((int64_t*)ptr + 1) = cols;
        
        // Initialize all elements to 0
        int64_t* data = (int64_t*)((char*)ptr + sizeof(int64_t) * 2);
        memset(data, 0, (size_t)(total_size * sizeof(int64_t)));
    }
    
    return ptr;
}

// Get element at [row, col] from 2D array
int64_t shahin_array2d_get(void* array2d, int64_t row, int64_t col) {
    if (array2d == NULL) {
        fprintf(stderr, "Error: null 2D array access\n");
        return 0;
    }
    int64_t rows = *(int64_t*)array2d;
    int64_t cols = *((int64_t*)array2d + 1);
    
    if (row < 0 || row >= rows || col < 0 || col >= cols) {
        fprintf(stderr, "Error: 2D array index out of bounds: [%lld, %lld] (size: %lld x %lld)\n", 
                (long long)row, (long long)col, (long long)rows, (long long)cols);
        return 0;
    }
    
    int64_t* data = (int64_t*)((char*)array2d + sizeof(int64_t) * 2);
    int64_t index = row * cols + col;
    return data[index];
}

// Set element at [row, col] in 2D array
void shahin_array2d_set(void* array2d, int64_t row, int64_t col, int64_t value) {
    if (array2d == NULL) {
        fprintf(stderr, "Error: null 2D array access\n");
        return;
    }
    int64_t rows = *(int64_t*)array2d;
    int64_t cols = *((int64_t*)array2d + 1);
    
    if (row < 0 || row >= rows || col < 0 || col >= cols) {
        fprintf(stderr, "Error: 2D array index out of bounds: [%lld, %lld] (size: %lld x %lld)\n", 
                (long long)row, (long long)col, (long long)rows, (long long)cols);
        return;
    }
    
    int64_t* data = (int64_t*)((char*)array2d + sizeof(int64_t) * 2);
    int64_t index = row * cols + col;
    data[index] = value;
}

// Get number of rows in 2D array
int64_t shahin_array2d_rows(void* array2d) {
    if (array2d == NULL) return 0;
    return *(int64_t*)array2d;
}

// Get number of columns in 2D array
int64_t shahin_array2d_cols(void* array2d) {
    if (array2d == NULL) return 0;
    return *((int64_t*)array2d + 1);
}

// Free 2D array
void shahin_array2d_free(void* array2d) {
    if (array2d == NULL) return;
    
    int64_t rows = *(int64_t*)array2d;
    int64_t cols = *((int64_t*)array2d + 1);
    int64_t bytes_needed = (2 + rows * cols) * sizeof(int64_t);
    
    untrack_allocation(array2d);
    free(array2d);
}

// Generic print function for unsupported types
void print_val(void* val) {
    printf("(%p)\n", val);
    fflush(stdout);
}

// --- Memory Management ---

void* shahin_malloc(int64_t size) {
    if (!check_size_safe(size)) {
        return NULL;
    }
    void* ptr = malloc((size_t)size);
    if (ptr != NULL) {
        track_allocation(ptr, (size_t)size);
    }
    return ptr;
}

void shahin_free(void* ptr) {
    if (ptr != NULL) {
        untrack_allocation(ptr);
        free(ptr);
    }
}

// Allocate a heap copy of a string (used for string literals)
char* shahin_strdup(const char* s) {
    if (s == NULL) return NULL;
    int64_t len = strlen(s) + 1;
    char* copy = (char*)shahin_malloc(len);
    if (copy != NULL) {
        memcpy(copy, s, len);
    }
    return copy;
}

// قيمة_نص_المفردة - return the text value of the current token in a token stream.
// The token stream struct layout is: { types: ptr, values: ptr, line_spans: ptr, col_spans: ptr, position: int64 }
char* w_x642x64ax645x647_x646x635_x627x644x645x641x631x62fx647(int64_t token_stream_ref) {
    if (token_stream_ref == 0) {
        return shahin_strdup("");
    }
    typedef struct {
        void* types;
        void* values;
        void* line_spans;
        void* col_spans;
        int64_t position;
    } token_stream_t;
    token_stream_t* ts = (token_stream_t*)(intptr_t)token_stream_ref;
    if (ts->position < 0) {
        return shahin_strdup("");
    }
    void* value = shahin_array_get(ts->values, ts->position);
    return shahin_number_to_string((int64_t)(intptr_t)value);
}

// منطقي_إلى_نص - convert a boolean to an Arabic string
char* shahin_bool_to_string(int64_t value) {
    if (value != 0) {
        return shahin_strdup("صحيح");
    }
    return shahin_strdup("كاذب");
}

// Get memory statistics
int64_t shahin_get_allocated_memory() {
    return total_allocated - total_freed;
}

void shahin_print_memory_stats() {
    fprintf(stderr, "\n=== Memory Statistics ===\n");
    fprintf(stderr, "Total Allocated: %lld bytes\n", (long long)total_allocated);
    fprintf(stderr, "Total Freed: %lld bytes\n", (long long)total_freed);
    fprintf(stderr, "Current Usage: %lld bytes\n", (long long)(total_allocated - total_freed));
    
    // Count active allocations
    int count = 0;
    MemoryBlock* current = memory_head;
    while (current != NULL) {
        count++;
        current = current->next;
    }
    fprintf(stderr, "Active Allocations: %d\n", count);
    fprintf(stderr, "========================\n\n");
}

// Check for memory leaks at program exit
void shahin_check_leaks() {
    if (total_allocated != total_freed) {
        fprintf(stderr, "\n=== MEMORY LEAK DETECTED! ===\n");
        fprintf(stderr, "Lost memory: %lld bytes\n", (long long)(total_allocated - total_freed));
        
        // Print remaining allocations
        MemoryBlock* current = memory_head;
        int i = 0;
        while (current != NULL && i < 10) {
            fprintf(stderr, "  - #%lld: %zu bytes at %p\n", 
                current->allocation_id, current->size, current->ptr);
            current = current->next;
            i++;
        }
        if (current != NULL) {
            fprintf(stderr, "  ... and more\n");
        }
        fprintf(stderr, "============================\n\n");
    }
}

// Initialize memory tracking (call at program start)
void shahin_init_memory() {
    total_allocated = 0;
    total_freed = 0;
    next_allocation_id = 1;
    memory_head = NULL;
    
    // Register cleanup function
    atexit(shahin_check_leaks);
}

// --- File I/O ---

int64_t shahin_file_write(const char* filename, const char* content) {
    if (!filename || !content) return -1;
    
    // Validate filename length
    if (strlen(filename) > 255) {
        fprintf(stderr, "Error: Filename too long\n");
        return -1;
    }
    
    FILE* f = fopen(filename, "w");
    if (!f) return -1;
    
    size_t written = fprintf(f, "%s", content);
    fclose(f);
    return (int64_t)written;
}

char* shahin_file_read(const char* filename) {
    if (!filename) return NULL;
    
    // Validate filename
    if (strlen(filename) > 255) {
        fprintf(stderr, "Error: Filename too long\n");
        return NULL;
    }
    
    FILE* f = fopen(filename, "rb");
    if (!f) return NULL;
    
    // Get file size safely
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return NULL;
    }
    
    long size = ftell(f);
    if (size < 0) {
        fclose(f);
        return NULL;
    }
    
    // Check file size limit to prevent DOS
    if (size > MAX_FILE_SIZE) {
        fprintf(stderr, "Error: File too large (max %d bytes)\n", MAX_FILE_SIZE);
        fclose(f);
        return NULL;
    }
    
    // Check for empty file
    if (size == 0) {
        fclose(f);
        char* empty = (char*)malloc(1);
        if (empty) empty[0] = '\0';
        return empty;
    }
    
    if (fseek(f, 0, SEEK_SET) != 0) {
        fclose(f);
        return NULL;
    }
    
    // Allocate with size check
    size_t alloc_size = (size_t)size + 1;
    if (alloc_size > (size_t)MAX_STRING_LENGTH) {
        fprintf(stderr, "Error: File content too large for string\n");
        fclose(f);
        return NULL;
    }
    
    char* buffer = (char*)malloc(alloc_size);
    if (!buffer) {
        fclose(f);
        return NULL;
    }
    
    size_t bytes_read = fread(buffer, 1, (size_t)size, f);
    if (bytes_read != (size_t)size) {
        fprintf(stderr, "Warning: Partial read\n");
    }
    buffer[bytes_read] = '\0';
    fclose(f);
    return buffer;
}

int64_t shahin_file_exists(const char* filename) {
    if (!filename) return 0;
    
    // Validate filename
    if (strlen(filename) > 255) {
        return 0;
    }
    
    FILE* f = fopen(filename, "r");
    if (f) {
        fclose(f);
        return 1;
    }
    return 0;
}

// Get file size safely
int64_t shahin_file_size(const char* filename) {
    if (!filename) return -1;
    
    FILE* f = fopen(filename, "rb");
    if (!f) return -1;
    
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return -1;
    }
    
    long size = ftell(f);
    fclose(f);
    
    return (size >= 0) ? size : -1;
}

// --- Array Bounds Checking Functions ---

// Check array access and return index if safe, otherwise panic
int64_t shahin_bounds_check_index(int64_t index, int64_t len) {
    if (index < 0 || index >= len) {
        panic_bounds_check(index, len);
        return -1;
    }
    return index;
}

// Check slice bounds (start and end)
void shahin_bounds_check_slice(int64_t start, int64_t end, int64_t len) {
    if (start < 0 || end < 0) {
        fprintf(stderr, "\n========================================\n");
        fprintf(stderr, "❌ خطأ: مؤشر سالب غير مسموح!\n");
        fprintf(stderr, "البداية: %lld\n", (long long)start);
        fprintf(stderr, "النهاية: %lld\n", (long long)end);
        fprintf(stderr, "========================================\n");
        exit(1);
    }
    if (start > len || end > len) {
        fprintf(stderr, "\n========================================\n");
        fprintf(stderr, "❌ خطأ: تجاوز حدود المصفوفة!\n");
        fprintf(stderr, "البداية: %lld، النهاية: %lld\n", (long long)start, (long long)end);
        fprintf(stderr, "طول المصفوفة: %lld\n", (long long)len);
        fprintf(stderr, "========================================\n");
        exit(1);
    }
    if (start > end) {
        fprintf(stderr, "\n========================================\n");
        fprintf(stderr, "❌ خطأ: البداية أكبر من النهاية!\n");
        fprintf(stderr, "البداية: %lld\n", (long long)start);
        fprintf(stderr, "النهاية: %lld\n", (long long)end);
        fprintf(stderr, "========================================\n");
        exit(1);
    }
}

// Check pointer is not null before dereferencing
void* shahin_check_null_ptr(void* ptr, const char* context) {
    if (ptr == NULL) {
        fprintf(stderr, "\n========================================\n");
        fprintf(stderr, "❌ خطأ مؤشر Null!\n");
        fprintf(stderr, "السياق: %s\n", context ? context : "unknown");
        fprintf(stderr, "========================================\n");
        exit(1);
    }
    return ptr;
}

// Division by zero check
int64_t shahin_check_divide_by_zero(int64_t divisor) {
    if (divisor == 0) {
        fprintf(stderr, "\n========================================\n");
        fprintf(stderr, "❌ خطأ: قسمة على صفر!\n");
        fprintf(stderr, "========================================\n");
        exit(1);
    }
    return divisor;
}

// --- Region-Based Memory Management ---
// Regions provide automatic memory management within a scope

#define MAX_REGIONS 64
#define REGION_DEFAULT_SIZE (64 * 1024) // 64KB default

typedef struct Region {
    void* buffer;
    size_t capacity;
    size_t used;
    struct Region* next;
} Region;

static Region* active_regions[MAX_REGIONS];
static int num_regions = 0;

// Create a new region with default size
void* shahin_region_create() {
    if (num_regions >= MAX_REGIONS) {
        fprintf(stderr, "Error: Maximum regions reached\n");
        return NULL;
    }
    
    Region* region = (Region*)malloc(sizeof(Region));
    if (!region) return NULL;
    
    region->buffer = malloc(REGION_DEFAULT_SIZE);
    if (!region->buffer) {
        free(region);
        return NULL;
    }
    
    region->capacity = REGION_DEFAULT_SIZE;
    region->used = 0;
    region->next = NULL;
    
    active_regions[num_regions++] = region;
    return region;
}

// Allocate from a region
void* shahin_region_alloc(void* region_ptr, int64_t size) {
    if (!region_ptr || size <= 0) return NULL;
    
    Region* region = (Region*)region_ptr;
    
    // Align to 8 bytes
    size_t aligned_size = (size + 7) & ~7;
    
    // Check if we have space
    if (region->used + aligned_size > region->capacity) {
        // Try to grow the region
        size_t new_capacity = region->capacity * 2;
        void* new_buffer = realloc(region->buffer, new_capacity);
        if (!new_buffer) return NULL;
        region->buffer = new_buffer;
        region->capacity = new_capacity;
    }
    
    void* ptr = (char*)region->buffer + region->used;
    region->used += aligned_size;
    
    return ptr;
}

// Destroy a region and free all memory
void shahin_region_destroy(void* region_ptr) {
    if (!region_ptr) return;
    
    Region* region = (Region*)region_ptr;
    if (region->buffer) {
        free(region->buffer);
    }
    
    // Remove from active regions
    for (int i = 0; i < num_regions; i++) {
        if (active_regions[i] == region) {
            for (int j = i; j < num_regions - 1; j++) {
                active_regions[j] = active_regions[j + 1];
            }
            num_regions--;
            break;
        }
    }
    
    free(region);
}

// Get memory usage of a region
int64_t shahin_region_used(void* region_ptr) {
    if (!region_ptr) return 0;
    Region* region = (Region*)region_ptr;
    return (int64_t)region->used;
}

// Get remaining capacity of a region
int64_t shahin_region_capacity(void* region_ptr) {
    if (!region_ptr) return 0;
    Region* region = (Region*)region_ptr;
    return (int64_t)(region->capacity - region->used);
}

// --- Additional Utilities ---

// Time in seconds
int64_t shahin_get_time() {
    return (int64_t)time(NULL);
}

// Memory copy
void shahin_copy_memory(void* dest, void* src, int64_t size) {
    if (dest && src && size > 0) {
        memcpy(dest, src, (size_t)size);
    }
}

// --- String Comparison ---

int64_t shahin_str_compare(void* str1, void* str2) {
    if (str1 == NULL && str2 == NULL) return 0;
    if (str1 == NULL) return -1;
    if (str2 == NULL) return 1;
    return (int64_t)strcmp((const char*)str1, (const char*)str2);
}

// --- String Copy ---

char* shahin_str_copy(void* str) {
    if (str == NULL) return NULL;
    return strdup((const char*)str);
}

// --- Get Character at Index ---

int64_t shahin_char_at(void* str, int64_t index) {
    if (str == NULL) return 0;
    const unsigned char* s = (const unsigned char*)str;
    int64_t len = utf8_codepoint_count((const char*)s);
    if (index < 0 || index >= len) {
        panic_string_bounds_check(index, len);
        return 0;
    }
    int64_t bpos = 0;
    for (int64_t i = 0; i < index; i++) {
        utf8_decode_at(s, &bpos);
    }
    return utf8_decode_at(s, &bpos);
}

// --- Character Code to String ---

char* shahin_char_to_string(int64_t ch) {
    unsigned char buf[8];
    int n = utf8_encode(ch, buf);
    char* result = (char*)malloc(n + 1);
    if (result) {
        memcpy(result, buf, n);
        result[n] = '\0';
    }
    return result;
}

// --- String to Double ---

double shahin_string_to_double(void* str) {
    if (str == NULL) return 0.0;
    return atof((const char*)str);
}

// --- Struct Size (returns the computed size as-is) ---

int64_t shahin_struct_size(int64_t size) {
    return size;
}

// --- Type Size (returns the computed size as-is) ---

int64_t shahin_type_size(int64_t size) {
    return size;
}

// --- Array Push (append element, may realloc) ---

void* shahin_array_push(void* array, void* value) {
    if (array == NULL) {
        void* new_array = shahin_array_new(1);
        if (new_array) {
            shahin_array_set(new_array, 0, value);
        }
        return new_array;
    }

    int64_t old_len = *(int64_t*)array;
    int64_t metadata_size = sizeof(int64_t);
    int64_t old_total_size = metadata_size + (old_len * sizeof(void*));
    int64_t new_len = old_len + 1;
    int64_t new_total_size = metadata_size + (new_len * sizeof(void*));

    untrack_allocation(array);
    void* new_array = realloc(array, (size_t)new_total_size);
    if (new_array == NULL) return NULL;
    track_allocation(new_array, (size_t)new_total_size);

    *(int64_t*)new_array = new_len;
    void** elements = (void**)((char*)new_array + metadata_size);
    elements[old_len] = value;

    return new_array;
}

// --- Array Free ---

void shahin_array_free(void* array) {
    if (array == NULL) return;
    untrack_allocation(array);
    free(array);
}

// --- String Merge (concat, frees first string) ---

char* shahin_str_merge(void* str1, void* str2) {
    char* result = shahin_string_concat(str1, str2);
    if (str1 != NULL) {
        free(str1);
    }
    return result;
}

// --- Show Error Message ---

void shahin_show_error(void* message) {
    if (message) {
        fprintf(stderr, "❌ خطأ: %s\n", (const char*)message);
    } else {
        fprintf(stderr, "❌ خطأ: رسالة فارغة\n");
    }
    fflush(stderr);
}

// ============================================================
// Dictionary/HashMap Implementation (simple linked list)
// ============================================================

typedef struct dict_entry {
    char* key;
    void* value;
    struct dict_entry* next;
} dict_entry_t;

typedef struct {
    dict_entry_t* entries;
    int64_t count;
} shahin_dict_t;

// Create a new dictionary
shahin_dict_t* shahin_dict_new() {
    shahin_dict_t* dict = (shahin_dict_t*)malloc(sizeof(shahin_dict_t));
    if (!dict) return NULL;
    dict->entries = NULL;
    dict->count = 0;
    return dict;
}

// Add or update an entry in the dictionary
void shahin_dict_add(shahin_dict_t* dict, const char* key, void* value) {
    if (!dict || !key) return;
    
    // Check if key exists
    dict_entry_t* entry = dict->entries;
    while (entry) {
        if (strcmp(entry->key, key) == 0) {
            // Update existing entry
            entry->value = value;
            return;
        }
        entry = entry->next;
    }
    
    // Add new entry at the beginning
    entry = (dict_entry_t*)malloc(sizeof(dict_entry_t));
    if (!entry) return;
    entry->key = strdup(key);
    entry->value = value;
    entry->next = dict->entries;
    dict->entries = entry;
    dict->count++;
}

// Get a value from the dictionary
void* shahin_dict_get(shahin_dict_t* dict, const char* key) {
    if (!dict || !key) return NULL;
    
    dict_entry_t* entry = dict->entries;
    while (entry) {
        if (strcmp(entry->key, key) == 0) {
            return entry->value;
        }
        entry = entry->next;
    }
    return NULL;
}

// Check if key exists
int64_t shahin_dict_contains(shahin_dict_t* dict, const char* key) {
    if (!dict || !key) return 0;
    
    dict_entry_t* entry = dict->entries;
    while (entry) {
        if (strcmp(entry->key, key) == 0) {
            return 1;
        }
        entry = entry->next;
    }
    return 0;
}

// Delete an entry
void shahin_dict_delete(shahin_dict_t* dict, const char* key) {
    if (!dict || !key) return;
    
    dict_entry_t* entry = dict->entries;
    dict_entry_t* prev = NULL;
    
    while (entry) {
        if (strcmp(entry->key, key) == 0) {
            if (prev) {
                prev->next = entry->next;
            } else {
                dict->entries = entry->next;
            }
            free(entry->key);
            free(entry);
            dict->count--;
            return;
        }
        prev = entry;
        entry = entry->next;
    }
}

// Get number of elements
int64_t shahin_dict_count(shahin_dict_t* dict) {
    if (!dict) return 0;
    return dict->count;
}

// --- Math Functions ---

double shahin_math_sin(double x) { return sin(x); }
double shahin_math_cos(double x) { return cos(x); }
double shahin_math_tan(double x) { return tan(x); }
double shahin_math_sqrt(double x) { return sqrt(x); }
double shahin_math_abs(double x) { return fabs(x); }
double shahin_math_pow(double base, double exp) { return pow(base, exp); }
double shahin_math_round(double x) { return round(x); }
double shahin_math_floor(double x) { return floor(x); }
double shahin_math_ceil(double x) { return ceil(x); }

// --- Random Functions ---

static int random_initialized = 0;

void shahin_random_seed(int64_t seed) {
    srand((unsigned int)seed);
    random_initialized = 1;
}

double shahin_random_float() {
    if (!random_initialized) {
        srand((unsigned int)time(NULL));
        random_initialized = 1;
    }
    return (double)rand() / (double)RAND_MAX;
}

int64_t shahin_random_int(int64_t min, int64_t max) {
    if (!random_initialized) {
        srand((unsigned int)time(NULL));
        random_initialized = 1;
    }
    if (min > max) {
        int64_t temp = min;
        min = max;
        max = temp;
    }
    int64_t range = max - min + 1;
    if (range <= 0) return min; // Safety
    
    return min + (rand() % range);
}

// --- Time Functions ---

int64_t shahin_get_time_ms() {
#ifdef _WIN32
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    unsigned long long tt = ft.dwHighDateTime;
    tt <<= 32;
    tt |= ft.dwLowDateTime;
    tt /= 10000; // convert to milliseconds
    tt -= 11644473600000ULL; // adjust from 1601 to 1970
    return (int64_t)tt;
#else
    struct timeval tv;
    gettimeofday(&tv, NULL);
    return (int64_t)(tv.tv_sec) * 1000 + (int64_t)(tv.tv_usec) / 1000;
#endif
}

void shahin_time_sleep(int64_t ms) {
    if (ms <= 0) return;
#ifdef _WIN32
    Sleep((DWORD)ms);
#else
    usleep((useconds_t)(ms * 1000));
#endif
}
