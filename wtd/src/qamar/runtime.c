#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <limits.h>
#include <errno.h>
#include <time.h>
#include <math.h>

#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <shellapi.h>
#else
#include <unistd.h>
#include <sys/time.h>
#include <pthread.h>
#include <sys/types.h>
#include <sys/socket.h>
#include <netdb.h>
#include <arpa/inet.h>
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
    int kind;
    int64_t rows;
    int64_t cols;
    struct MemoryBlock* next;
} MemoryBlock;

enum {
    MEMORY_BLOCK_GENERIC,
    MEMORY_BLOCK_ARRAY2D
};

static MemoryBlock* memory_head = NULL;
static int64_t next_allocation_id = 1;
static int64_t total_allocated = 0;
static int64_t total_freed = 0;
void* shahin_realloc(void* ptr, int64_t size);

/* Runtime synchronization primitives. The allocator lock protects every
 * access to the allocation tracker. Lock order: file operations may acquire
 * the result lock and/or allocator lock. Result and allocator locks are never
 * held together; result release detaches under its lock, then frees afterward.
 * Allocator code must never acquire a file/result lock. Never substitute a
 * no-op lock on unsupported platforms. */
#ifdef _WIN32
static SRWLOCK shahin_memory_lock = SRWLOCK_INIT;
static SRWLOCK shahin_file_lock = SRWLOCK_INIT;
static SRWLOCK shahin_result_lock = SRWLOCK_INIT;
static void shahin_memory_lock_acquire(void) { AcquireSRWLockExclusive(&shahin_memory_lock); }
static void shahin_memory_lock_release(void) { ReleaseSRWLockExclusive(&shahin_memory_lock); }
static void shahin_file_lock_acquire(void) { AcquireSRWLockExclusive(&shahin_file_lock); }
static void shahin_file_lock_release(void) { ReleaseSRWLockExclusive(&shahin_file_lock); }
static void shahin_result_lock_acquire(void) { AcquireSRWLockExclusive(&shahin_result_lock); }
static void shahin_result_lock_release(void) { ReleaseSRWLockExclusive(&shahin_result_lock); }
#else
static pthread_mutex_t shahin_memory_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_mutex_t shahin_file_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_mutex_t shahin_result_lock = PTHREAD_MUTEX_INITIALIZER;

/* Never continue with tracker or registry state unlocked if a pthread
 * primitive reports an error. POSIX build/link support is still a required
 * platform validation item before this branch is considered qualified. */
static void shahin_pthread_lock_or_abort(pthread_mutex_t* lock) {
    if (pthread_mutex_lock(lock) != 0) abort();
}
static void shahin_pthread_unlock_or_abort(pthread_mutex_t* lock) {
    if (pthread_mutex_unlock(lock) != 0) abort();
}
static void shahin_memory_lock_acquire(void) { shahin_pthread_lock_or_abort(&shahin_memory_lock); }
static void shahin_memory_lock_release(void) { shahin_pthread_unlock_or_abort(&shahin_memory_lock); }
static void shahin_file_lock_acquire(void) { shahin_pthread_lock_or_abort(&shahin_file_lock); }
static void shahin_file_lock_release(void) { shahin_pthread_unlock_or_abort(&shahin_file_lock); }
static void shahin_result_lock_acquire(void) { shahin_pthread_lock_or_abort(&shahin_result_lock); }
static void shahin_result_lock_release(void) { shahin_pthread_unlock_or_abort(&shahin_result_lock); }
#endif

// Track allocations for debugging
static void track_allocation_kind(
    void* ptr,
    size_t size,
    int kind,
    int64_t rows,
    int64_t cols
) {
    if (ptr == NULL) return;
    shahin_memory_lock_acquire();
    MemoryBlock* block = (MemoryBlock*)malloc(sizeof(MemoryBlock));
    if (block == NULL) {
        /* Returning an untracked allocation would break realloc/leak invariants.
         * Fail-stop rather than silently handing out memory the tracker cannot own. */
        fprintf(stderr, "Shahin runtime: allocation tracker metadata exhausted\n");
        shahin_memory_lock_release();
        abort();
    }
    block->ptr = ptr;
    block->size = size;
    block->allocation_id = next_allocation_id++;
    block->kind = kind;
    block->rows = rows;
    block->cols = cols;
    block->next = memory_head;
    memory_head = block;
    total_allocated += size;
    shahin_memory_lock_release();
}

static void track_allocation(void* ptr, size_t size) {
    track_allocation_kind(ptr, size, MEMORY_BLOCK_GENERIC, 0, 0);
}

static void track_array2d_allocation(void* ptr, size_t size, int64_t rows, int64_t cols) {
    track_allocation_kind(ptr, size, MEMORY_BLOCK_ARRAY2D, rows, cols);
}

static void untrack_allocation(void* ptr) {
    if (ptr == NULL) return;
    shahin_memory_lock_acquire();
    MemoryBlock** current = &memory_head;
    while (*current != NULL) {
        if ((*current)->ptr == ptr) {
            total_freed += (*current)->size;
            MemoryBlock* to_free = *current;
            *current = (*current)->next;
            free(to_free);
            shahin_memory_lock_release();
            return;
        }
        current = &(*current)->next;
    }
    shahin_memory_lock_release();
}

static int get_array2d_allocation_metadata_locked(
    void* ptr,
    size_t* size,
    int64_t* rows,
    int64_t* cols
) {
    if (ptr == NULL || size == NULL || rows == NULL || cols == NULL) return 0;
    for (MemoryBlock* block = memory_head; block != NULL; block = block->next) {
        if (block->ptr == ptr && block->kind == MEMORY_BLOCK_ARRAY2D) {
            *size = block->size;
            *rows = block->rows;
            *cols = block->cols;
            return 1;
        }
    }
    return 0;
}

static int get_array2d_allocation_metadata(
    void* ptr,
    size_t* size,
    int64_t* rows,
    int64_t* cols
) {
    if (ptr == NULL || size == NULL || rows == NULL || cols == NULL) return 0;
    shahin_memory_lock_acquire();
    int found = get_array2d_allocation_metadata_locked(ptr, size, rows, cols);
    shahin_memory_lock_release();
    return found;
}

static int untrack_array2d_allocation(void* ptr) {
    if (ptr == NULL) return 0;
    shahin_memory_lock_acquire();
    MemoryBlock** current = &memory_head;
    while (*current != NULL) {
        if ((*current)->ptr == ptr) {
            if ((*current)->kind != MEMORY_BLOCK_ARRAY2D) {
                shahin_memory_lock_release();
                return 0;
            }
            total_freed += (*current)->size;
            MemoryBlock* to_free = *current;
            *current = (*current)->next;
            free(to_free);
            shahin_memory_lock_release();
            return 1;
        }
        current = &(*current)->next;
    }
    shahin_memory_lock_release();
    return 0;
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

// Convert between codepoint indices and byte offsets (defined with the text
// surface below; needed here by the index-returning string primitives).
static int64_t shahin_byte_of_cp(const unsigned char* s, int64_t cp);
static int64_t shahin_cp_of_byte(const unsigned char* s, int64_t byte);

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
//
// The index is a Unicode CODEPOINT index, not a byte offset. This function is
// used as the second half of `نص_فرعي(ن, نص_ابحث(ن, ب), طول_نص(ن))`, and
// `شاهين_string_substring`/`طول_نص`/`حرف_في_موضع` all count codepoints, so the
// byte offset made that idiom cut an Arabic string in the middle of a UTF-8
// sequence: `نص_ابحث("السلام عليكم", "عليكم")` returned 13 while the substring
// helper expected 7. ASCII results are unchanged because byte == codepoint
// there; only non-ASCII callers see a different number, and the old number
// could not be fed back into the library.
int64_t shahin_string_find(void* str, void* pattern) {
    if (str == NULL || pattern == NULL) return -1;
    const char* s = (const char*)str;
    const char* p = (const char*)pattern;

    const char* found = strstr(s, p);
    if (found == NULL) return -1;
    return shahin_cp_of_byte((const unsigned char*)s, found - s);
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
    if (result == NULL) return NULL;
    
    // Perform replacement
    char* dest = result;
    p = s;
    while (*p) {
        const char* found = strstr(p, o);
        if (found == NULL) {
            strcpy(dest, p);
            dest += strlen(p);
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
    /* The loop leaves by `break` only when there is a tail after the last
     * match. When the source ENDS with the pattern — the common case, e.g.
     * `استبدال_نص("ددد","د","خالد")` — `p` reaches the terminator and the loop
     * condition exits with nothing ever written to terminate `result`, so the
     * caller read past the allocation until it happened to hit a zero byte.
     * Writing the terminator here is what makes every result a real string. */
    *dest = '\0';
    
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

// ShahinArray: typed array descriptor (internal ABI, not user-visible)
// Compiler knows T and generates correct operations; runtime does raw storage.
typedef struct {
    int64_t length;
    int64_t capacity;
    int64_t element_size;  // bytes per element
    uint8_t* data;
} ShahinArray;

static int shahin_array_buffer_size(
    int64_t capacity,
    int64_t element_size,
    size_t* buffer_size
) {
    if (capacity < 0 || element_size <= 0 || buffer_size == NULL) return 0;
    if ((uint64_t)capacity > (uint64_t)PTRDIFF_MAX / (uint64_t)element_size) return 0;
    *buffer_size = (size_t)capacity * (size_t)element_size;
    return 1;
}

static int shahin_array_is_well_formed(const ShahinArray* arr) {
    size_t buffer_size;
    return arr != NULL
        && arr->data != NULL
        && arr->length >= 0
        && arr->capacity > 0
        && arr->length <= arr->capacity
        && shahin_array_buffer_size(arr->capacity, arr->element_size, &buffer_size);
}

// P0-b: an out-of-bounds access (or an invalid descriptor) is a DEFINED
// FAILURE, never a silent no-op. The previous code printed to stderr and let
// the program continue, so `م[5] = v` and `م[5]` quietly did nothing and the
// program produced output that did not match its source. Aborting keeps the
// failure observable (message + non-zero exit) and prevents a corrupted
// descriptor from being used as if it were valid.
static int shahin_array_index_is_valid(const ShahinArray* arr, int64_t index) {
    if (!shahin_array_is_well_formed(arr)) {
        fprintf(stderr, "Error: invalid array descriptor while indexing\n");
        fflush(stderr);
        abort();
    }
    if (index < 0 || index >= arr->length) {
        fprintf(stderr, "Error: array index out of bounds: %lld (length: %lld)\n",
                (long long)index, (long long)arr->length);
        fflush(stderr);
        abort();
    }
    return 1;
}

static int shahin_array_report_null_argument(
    const void* value,
    const char* operation,
    const char* argument
) {
    if (value != NULL) {
        return 1;
    }
    fprintf(stderr, "Error: %s requires a non-null %s\n", operation, argument);
    fflush(stderr);
    return 0;
}

static void shahin_array_require_nonnull(
    const void* value,
    const char* operation,
    const char* argument
) {
    if (!shahin_array_report_null_argument(value, operation, argument)) abort();
}

static void shahin_array_require_well_formed(
    const ShahinArray* array,
    const char* operation
) {
    if (!shahin_array_is_well_formed(array)) {
        fprintf(stderr, "Error: %s received an invalid array descriptor\n", operation);
        fflush(stderr);
        abort();
    }
}

// Typed array operations — B.2 ABI
// These are the authoritative array primitives. The compiler generates calls
// to these based on ShahinType::Array(elem_type). The runtime does NOT need
// to know about Shahin type semantics (Copy vs owning); it only copies raw bytes.

// Create a typed array with given count and element size.
// Returns a ShahinArray* (cast to void* for C ABI).
void* shahin_array_new_typed(int64_t count, int64_t element_size) {
    if (element_size <= 0) {
        fprintf(stderr, "Error: array element size must be positive\n");
        return NULL;
    }
    if (count < 0) {
        fprintf(stderr, "Error: array length cannot be negative\n");
        return NULL;
    }
    ShahinArray* arr = (ShahinArray*)malloc(sizeof(ShahinArray));
    if (!arr) return NULL;
    arr->length = count;
    arr->capacity = count > 0 ? count : 4;  // pre-allocate for push
    arr->element_size = element_size;
    size_t data_bytes;
    if (!shahin_array_buffer_size(arr->capacity, element_size, &data_bytes)) {
        free(arr);
        return NULL;
    }
    arr->data = (uint8_t*)malloc(data_bytes);
    if (!arr->data) { free(arr); return NULL; }
    track_allocation(arr->data, data_bytes);
    memset(arr->data, 0, data_bytes);
    return (void*)arr;
}

// Copy element at index into dst (raw memcpy, no type semantics).
void shahin_array_copy_out(void* array, int64_t index, void* dst, int64_t elem_size) {
    shahin_array_require_nonnull(array, "array copy-out", "array");
    shahin_array_require_nonnull(dst, "array copy-out", "destination");
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return;
    if (elem_size != arr->element_size) {
        fprintf(stderr, "Error: array element size mismatch: expected %lld, got %lld\n",
                (long long)arr->element_size, (long long)elem_size);
        fflush(stderr);
        abort();
    }
    memmove(
        dst,
        arr->data + (size_t)index * (size_t)arr->element_size,
        (size_t)arr->element_size
    );
}

// Copy from src into element at index (raw memcpy, no type semantics).
void shahin_array_copy_in(void* array, int64_t index, const void* src, int64_t elem_size) {
    shahin_array_require_nonnull(array, "array copy-in", "array");
    shahin_array_require_nonnull(src, "array copy-in", "source");
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return;
    if (elem_size != arr->element_size) {
        fprintf(stderr, "Error: array element size mismatch: expected %lld, got %lld\n",
                (long long)arr->element_size, (long long)elem_size);
        fflush(stderr);
        abort();
    }
    memmove(
        arr->data + (size_t)index * (size_t)arr->element_size,
        src,
        (size_t)arr->element_size
    );
}

// Push element by copying raw bytes. Grows capacity if needed.
void* shahin_array_push_copy(void* array, const void* src, int64_t elem_size) {
    if (!shahin_array_report_null_argument(array, "array push-copy", "array")
        || !shahin_array_report_null_argument(src, "array push-copy", "source")) {
        return NULL;
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_is_well_formed(arr)) {
        fprintf(stderr, "Error: invalid array descriptor\n");
        return NULL;
    }
    if (elem_size != arr->element_size) {
        fprintf(stderr, "Error: array element size mismatch: expected %lld, got %lld\n",
                (long long)arr->element_size, (long long)elem_size);
        return NULL;
    }
    if (arr->length == INT64_MAX) {
        fprintf(stderr, "Error: array length overflow\n");
        return NULL;
    }

    const void* copy_src = src;
    void* aliased_src_copy = NULL;
    int64_t new_capacity = arr->capacity;
    size_t new_bytes;
    if (!shahin_array_buffer_size(arr->capacity, arr->element_size, &new_bytes)) {
        fprintf(stderr, "Error: array capacity overflow\n");
        return NULL;
    }

    if (arr->length == arr->capacity) {
        new_capacity = arr->capacity > INT64_MAX / 2
            ? INT64_MAX
            : arr->capacity * 2;
        if (new_capacity <= arr->capacity
            || !shahin_array_buffer_size(new_capacity, arr->element_size, &new_bytes)) {
            fprintf(stderr, "Error: array capacity overflow\n");
            return NULL;
        }

        size_t old_bytes = (size_t)arr->capacity * (size_t)arr->element_size;
        uintptr_t data_start = (uintptr_t)arr->data;
        uintptr_t src_start = (uintptr_t)src;
        if (old_bytes > UINTPTR_MAX - data_start
            || (uintptr_t)arr->element_size > UINTPTR_MAX - src_start) {
            fprintf(stderr, "Error: array push address range overflow\n");
            return NULL;
        }
        uintptr_t data_end = data_start + old_bytes;
        uintptr_t src_end = src_start + (uintptr_t)arr->element_size;
        if (src_start < data_end && data_start < src_end) {
            if (src_start < data_start || src_end > data_end) {
                fprintf(stderr, "Error: array push source overlaps an incomplete element\n");
                return NULL;
            }
            aliased_src_copy = malloc((size_t)arr->element_size);
            if (!aliased_src_copy) {
                fprintf(stderr, "Error: unable to preserve aliased array push source\n");
                return NULL;
            }
            memcpy(aliased_src_copy, src, (size_t)arr->element_size);
            copy_src = aliased_src_copy;
        }

        uint8_t* old_data = arr->data;
        untrack_allocation(old_data);
        uint8_t* new_data = (uint8_t*)realloc(old_data, new_bytes);
        if (!new_data) {
            track_allocation(old_data, (size_t)arr->capacity * (size_t)arr->element_size);
            free(aliased_src_copy);
            return NULL;
        }
        arr->data = new_data;
        arr->capacity = new_capacity;
        track_allocation(arr->data, new_bytes);
    }

    memmove(
        arr->data + (size_t)arr->length * (size_t)arr->element_size,
        copy_src,
        (size_t)arr->element_size
    );
    free(aliased_src_copy);
    arr->length++;
    return array;
}

// Transfer one element into an array. `src` must point to a live value of
// `elem_size` bytes; it is zeroed only after the append succeeds.
int64_t shahin_array_push_move(void* array, void* src, int64_t elem_size) {
    if (!shahin_array_report_null_argument(array, "array push-move", "array")
        || !shahin_array_report_null_argument(src, "array push-move", "source")) {
        return 0;
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_is_well_formed(arr) || elem_size != arr->element_size) {
        fprintf(stderr, "Error: invalid array descriptor or element size mismatch\n");
        return 0;
    }

    size_t buffer_size;
    if (!shahin_array_buffer_size(arr->capacity, arr->element_size, &buffer_size)) {
        fprintf(stderr, "Error: array capacity overflow\n");
        return 0;
    }
    uintptr_t data_start = (uintptr_t)arr->data;
    uintptr_t src_start = (uintptr_t)src;
    if (buffer_size > UINTPTR_MAX - data_start
        || (uintptr_t)elem_size > UINTPTR_MAX - src_start) {
        fprintf(stderr, "Error: array move address range overflow\n");
        return 0;
    }
    uintptr_t descriptor_start = (uintptr_t)arr;
    if (sizeof(*arr) > UINTPTR_MAX - descriptor_start
        || (src_start < descriptor_start + sizeof(*arr)
            && descriptor_start < src_start + (uintptr_t)elem_size)) {
        fprintf(stderr, "Error: array move source aliases its descriptor\n");
        return 0;
    }

    int source_is_array_slot = 0;
    size_t source_offset = 0;
    uintptr_t data_end = data_start + buffer_size;
    uintptr_t src_end = src_start + (uintptr_t)elem_size;
    if (src_start < data_end && data_start < src_end) {
        if (src_start < data_start || src_end > data_end) {
            fprintf(stderr, "Error: array move source overlaps a partial element\n");
            return 0;
        }
        source_offset = (size_t)(src_start - data_start);
        if (source_offset % (size_t)elem_size != 0
            || source_offset / (size_t)elem_size >= (size_t)arr->length) {
            fprintf(stderr, "Error: array move source is not a live element\n");
            return 0;
        }
        source_is_array_slot = 1;
    }

    int64_t old_length = arr->length;
    if (old_length == INT64_MAX) return 0;
    if (shahin_array_push_copy(array, src, elem_size) != array
        || arr->length != old_length + 1) {
        return 0;
    }

    void* moved_source = source_is_array_slot
        ? (void*)(arr->data + source_offset)
        : src;
    memset(moved_source, 0, (size_t)elem_size);
    return 1;
}

// Replace a slot by moving a value into it. The callback is generated for the
// element type and receives the old value's address; NULL is valid for Copy types.
int64_t shahin_array_replace_move(
    void* array,
    int64_t index,
    void* src,
    int64_t elem_size,
    void (*drop_element)(void*)
) {
    if (!shahin_array_report_null_argument(array, "array replace-move", "array")
        || !shahin_array_report_null_argument(src, "array replace-move", "source")) {
        return 0;
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index) || elem_size != arr->element_size) {
        fprintf(stderr, "Error: invalid array descriptor or element size mismatch\n");
        return 0;
    }

    uint8_t* destination = arr->data + (size_t)index * (size_t)elem_size;
    if (src == destination) return 1;

    size_t buffer_size;
    if (!shahin_array_buffer_size(arr->capacity, arr->element_size, &buffer_size)) {
        fprintf(stderr, "Error: array capacity overflow\n");
        return 0;
    }
    uintptr_t data_start = (uintptr_t)arr->data;
    uintptr_t src_start = (uintptr_t)src;
    if (buffer_size > UINTPTR_MAX - data_start
        || (uintptr_t)elem_size > UINTPTR_MAX - src_start) {
        fprintf(stderr, "Error: array move address range overflow\n");
        return 0;
    }
    uintptr_t descriptor_start = (uintptr_t)arr;
    if (sizeof(*arr) > UINTPTR_MAX - descriptor_start
        || (src_start < descriptor_start + sizeof(*arr)
            && descriptor_start < src_start + (uintptr_t)elem_size)) {
        fprintf(stderr, "Error: array move source aliases its descriptor\n");
        return 0;
    }

    uintptr_t data_end = data_start + buffer_size;
    uintptr_t src_end = src_start + (uintptr_t)elem_size;
    if (src_start < data_end && data_start < src_end) {
        if (src_start < data_start || src_end > data_end) {
            fprintf(stderr, "Error: array move source overlaps a partial element\n");
            return 0;
        }
        size_t source_offset = (size_t)(src_start - data_start);
        if (source_offset % (size_t)elem_size != 0
            || source_offset / (size_t)elem_size >= (size_t)arr->length) {
            fprintf(stderr, "Error: array move source is not a live element\n");
            return 0;
        }
    }

    if (drop_element) drop_element(destination);
    memmove(destination, src, (size_t)elem_size);
    memset(src, 0, (size_t)elem_size);
    return 1;
}

// Move a slot out to an empty destination. The array slot is left zeroed.
int64_t shahin_array_take(void* array, int64_t index, void* dst, int64_t elem_size) {
    if (!shahin_array_report_null_argument(array, "array take", "array")
        || !shahin_array_report_null_argument(dst, "array take", "destination")) {
        return 0;
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index) || elem_size != arr->element_size) {
        fprintf(stderr, "Error: invalid array descriptor or element size mismatch\n");
        return 0;
    }

    uint8_t* source = arr->data + (size_t)index * (size_t)elem_size;
    if (dst == source) return 1;

    size_t buffer_size;
    if (!shahin_array_buffer_size(arr->capacity, arr->element_size, &buffer_size)) {
        fprintf(stderr, "Error: array capacity overflow\n");
        return 0;
    }
    uintptr_t data_start = (uintptr_t)arr->data;
    uintptr_t dst_start = (uintptr_t)dst;
    if (buffer_size > UINTPTR_MAX - data_start
        || (uintptr_t)elem_size > UINTPTR_MAX - dst_start) {
        fprintf(stderr, "Error: array take address range overflow\n");
        return 0;
    }
    uintptr_t descriptor_start = (uintptr_t)arr;
    if (sizeof(*arr) > UINTPTR_MAX - descriptor_start
        || (dst_start < descriptor_start + sizeof(*arr)
            && descriptor_start < dst_start + (uintptr_t)elem_size)) {
        fprintf(stderr, "Error: array take destination aliases its descriptor\n");
        return 0;
    }
    uintptr_t data_end = data_start + buffer_size;
    uintptr_t dst_end = dst_start + (uintptr_t)elem_size;
    if (dst_start < data_end && data_start < dst_end) {
        fprintf(stderr, "Error: array take destination aliases its backing storage\n");
        return 0;
    }

    memmove(dst, source, (size_t)elem_size);
    memset(source, 0, (size_t)elem_size);
    return 1;
}

// Destroy and remove an element, shifting later byte slots down without
// duplicating ownership. The callback is generated for the concrete element type.
int64_t shahin_array_remove_drop(
    void* array,
    int64_t index,
    int64_t elem_size,
    void (*drop_element)(void*)
) {
    if (!shahin_array_report_null_argument(array, "array remove-drop", "array")) return 0;
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index) || elem_size != arr->element_size) {
        fprintf(stderr, "Error: invalid array descriptor or element size mismatch\n");
        return 0;
    }

    uint8_t* removed = arr->data + (size_t)index * (size_t)elem_size;
    if (drop_element) drop_element(removed);
    size_t trailing_count = (size_t)(arr->length - index - 1);
    if (trailing_count > 0) {
        memmove(
            removed,
            removed + (size_t)elem_size,
            trailing_count * (size_t)elem_size
        );
    }
    arr->length--;
    memset(arr->data + (size_t)arr->length * (size_t)elem_size, 0, (size_t)elem_size);
    return 1;
}

// Get array length (shared across all typed arrays)
int64_t shahin_array_length(void* array) {
    shahin_array_require_nonnull(array, "array length", "array");
    ShahinArray* arr = (ShahinArray*)array;
    shahin_array_require_well_formed(arr, "array length");
    return arr->length;
}

// Get the byte size of one element (shared across all typed arrays)
int64_t shahin_array_element_size(void* array) {
    shahin_array_require_nonnull(array, "array element size", "array");
    ShahinArray* arr = (ShahinArray*)array;
    shahin_array_require_well_formed(arr, "array element size");
    return arr->element_size;
}

// Get element pointer at index (returns pointer into data buffer, no copy)
void* shahin_array_element_ptr(void* array, int64_t index) {
    shahin_array_require_nonnull(array, "array element access", "array");
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return NULL;
    return arr->data + (size_t)index * (size_t)arr->element_size;
}

// D-8 M2: address of an element slot, for a real borrow (`&م[i]`).
//
// `shahin_array_element_ptr` is an accessor: a caller that cannot find the
// element has nothing to read and gets NULL. A BORROW is different — the
// reference must name storage that exists — so a null descriptor or an index
// outside the array is a defined failure here, never a null referent. The
// element slot holds the element value itself (string handle or 8-byte
// scalar), so its address is the referent.
void* shahin_array_element_ref(void* array, int64_t index) {
    if (!array) {
        fprintf(stderr, "Error: cannot borrow an element of a null array\n");
        fflush(stderr);
        abort();
    }
    ShahinArray* arr = (ShahinArray*)array;
    // Bounds are checked here rather than through `shahin_array_index_is_valid`,
    // which aborts with the indexing message. A borrow that cannot name storage
    // must say so, otherwise the diagnostic points at a read that never happened.
    if (!shahin_array_is_well_formed(arr)) {
        fprintf(stderr, "Error: invalid array descriptor while borrowing an element\n");
        fflush(stderr);
        abort();
    }
    if (index < 0 || index >= arr->length) {
        fprintf(
            stderr,
            "Error: array element borrow index %lld is out of range (length %lld)\n",
            (long long)index,
            (long long)arr->length
        );
        fflush(stderr);
        abort();
    }
    return arr->data + (size_t)index * (size_t)arr->element_size;
}

// P0-b: read the word an element slot holds (the box pointer of an aggregate,
// or the runtime handle of a nested array). The address of the slot is not a
// value; a field store through an element starts from this handle. Bounds are
// enforced by `shahin_array_index_is_valid` (defined failure).
void* shahin_array_element_handle(void* array, int64_t index) {
    if (!array) {
        fprintf(stderr, "Error: cannot read an element of a null array\n");
        fflush(stderr);
        abort();
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return NULL;
    if (arr->element_size != (int64_t)sizeof(void*)) {
        fprintf(stderr, "Error: element handle access requires pointer-sized elements\n");
        fflush(stderr);
        abort();
    }
    return *(void**)(arr->data + (size_t)index * (size_t)arr->element_size);
}

// P0-b: the boxed aggregate owned by an element slot, materialised on demand.
// An array created with a length and no values holds zeroed slots; writing
// `م[0].حقل = v` into such an element needs a struct box. A missing box is
// allocated zeroed and installed in the slot so the container owns it and its
// destructor sees it. `box_size` is the compiler-computed size of the element
// IR type. OOB, invalid layout, or allocation failure are defined failures.
void* shahin_array_element_box(void* array, int64_t index, int64_t box_size) {
    if (!array) {
        fprintf(stderr, "Error: cannot address an element of a null array\n");
        fflush(stderr);
        abort();
    }
    if (box_size <= 0) {
        fprintf(stderr, "Error: invalid aggregate element size %lld\n", (long long)box_size);
        fflush(stderr);
        abort();
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return NULL;
    if (arr->element_size != (int64_t)sizeof(void*)) {
        fprintf(stderr, "Error: aggregate element access requires pointer-sized elements\n");
        fflush(stderr);
        abort();
    }
    void** slot = (void**)(arr->data + (size_t)index * (size_t)arr->element_size);
    if (*slot == NULL) {
        void* box = calloc(1, (size_t)box_size);
        if (box == NULL) {
            fprintf(stderr, "Error: allocation failed for array element box\n");
            fflush(stderr);
            abort();
        }
        *slot = box;
    }
    return *slot;
}

// Legacy compatibility layer (deprecated, kept for transition)
void* shahin_array_new(int64_t size) {
    return shahin_array_new_typed(size, sizeof(void*));
}

// Legacy void* array functions — operate on the new ShahinArray layout.
// These are wrappers for backward compatibility; prefer typed primitives.
void* shahin_array_get(void* array, int64_t index) {
    shahin_array_require_nonnull(array, "legacy array get", "array");
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return NULL;
    if (arr->element_size != (int64_t)sizeof(void*)) {
        fprintf(stderr, "Error: legacy array access requires pointer-sized elements\n");
        fflush(stderr);
        abort();
    }
    return *(void**)(arr->data + (size_t)index * (size_t)arr->element_size);
}

void shahin_array_set(void* array, int64_t index, void* value) {
    shahin_array_require_nonnull(array, "legacy array set", "array");
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return;
    if (arr->element_size != (int64_t)sizeof(void*)) {
        fprintf(stderr, "Error: legacy array access requires pointer-sized elements\n");
        fflush(stderr);
        abort();
    }
    *(void**)(arr->data + (size_t)index * (size_t)arr->element_size) = value;
}

// Legacy push — wraps typed push for void* elements
void* shahin_array_push(void* array, void* value) {
    if (!array) {
        fprintf(stderr, "Error: cannot transfer an array element into a null array\n");
        abort();
    }

    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_is_well_formed(arr)
        || arr->length == INT64_MAX) {
        fprintf(stderr, "Error: invalid array for owned element transfer\n");
        abort();
    }

    const void* src;
    int64_t elem_size;
    if (arr->element_size == (int64_t)sizeof(void*)) {
        // Pointer-sized elements: push the value pointer itself.
        src = &value;
        elem_size = (int64_t)sizeof(value);
    } else {
        // Non-pointer-sized (struct) elements: value points to the element
        // data; copy element_size bytes from it.
        src = value;
        elem_size = arr->element_size;
    }

    int64_t old_length = arr->length;
    if (shahin_array_push_copy(array, src, elem_size) != array
        || arr->length != old_length + 1) {
        // The ABI has no failure result; abort rather than let the caller
        // clear its source after a transfer that did not reach the array.
        fprintf(stderr, "Error: array element transfer failed\n");
        abort();
    }
    return array;
}

// --- 2D Array Functions ---

// Create a new 2D array with given rows and columns
// Returns: pointer to flat array storing int64_t values directly
void* shahin_array2d_new(int64_t rows, int64_t cols) {
    if (rows <= 0 || cols <= 0 || rows > INT64_MAX / cols) {
        fprintf(stderr, "Error: invalid or overflowing 2D array dimensions\n");
        return NULL;
    }

    int64_t total_size = rows * cols;
    if (!check_size_safe(total_size)) {
        return NULL;
    }

    if ((uint64_t)total_size > (uint64_t)(SIZE_MAX / sizeof(int64_t)) - 2) {
        fprintf(stderr, "Error: 2D array allocation size overflow\n");
        return NULL;
    }

    size_t bytes_needed = ((size_t)total_size + 2) * sizeof(int64_t);
    void* ptr = malloc(bytes_needed);
    if (ptr != NULL) {
        track_array2d_allocation(ptr, bytes_needed, rows, cols);
        *(int64_t*)ptr = rows;
        *((int64_t*)ptr + 1) = cols;
        int64_t* data = (int64_t*)((char*)ptr + sizeof(int64_t) * 2);
        memset(data, 0, (size_t)total_size * sizeof(int64_t));
    }
    return ptr;
}

static int shahin_array2d_dimensions_are_valid(int64_t rows, int64_t cols) {
    return rows > 0 && cols > 0 && rows <= INT64_MAX / cols;
}

static void shahin_array2d_require_handle_locked(
    void* array2d,
    int64_t* rows_out,
    int64_t* cols_out
) {
    size_t allocation_size;
    int64_t rows;
    int64_t cols;
    if (!get_array2d_allocation_metadata_locked(
            array2d, &allocation_size, &rows, &cols
        )
        || allocation_size < sizeof(int64_t) * 2
        || !shahin_array2d_dimensions_are_valid(rows, cols)
        || (uint64_t)rows * (uint64_t)cols
            > (uint64_t)(SIZE_MAX / sizeof(int64_t)) - 2) {
        fprintf(stderr, "Error: invalid or released 2D array handle\n");
        fflush(stderr);
        abort();
    }

    uint64_t element_count = (uint64_t)rows * (uint64_t)cols;
    size_t required_size = ((size_t)element_count + 2) * sizeof(int64_t);
    if (required_size > allocation_size
        || *(int64_t*)array2d != rows
        || *((int64_t*)array2d + 1) != cols) {
        fprintf(stderr, "Error: invalid or released 2D array handle\n");
        fflush(stderr);
        abort();
    }
    *rows_out = rows;
    *cols_out = cols;
}

// Get element at [row, col] from 2D array
int64_t shahin_array2d_get(void* array2d, int64_t row, int64_t col) {
    if (array2d == NULL) {
        fprintf(stderr, "Error: null 2D array access\n");
        fflush(stderr);
        abort();
    }
    int64_t rows;
    int64_t cols;
    shahin_memory_lock_acquire();
    shahin_array2d_require_handle_locked(array2d, &rows, &cols);
    if (!shahin_array2d_dimensions_are_valid(rows, cols)
        || row < 0 || row >= rows || col < 0 || col >= cols) {
        fprintf(stderr, "Error: 2D array index out of bounds: [%lld, %lld] (size: %lld x %lld)\n", 
                (long long)row, (long long)col, (long long)rows, (long long)cols);
        fflush(stderr);
        abort();
    }
    int64_t* data = (int64_t*)((char*)array2d + sizeof(int64_t) * 2);
    int64_t index = row * cols + col;
    int64_t value = data[index];
    shahin_memory_lock_release();
    return value;
}

// Set element at [row, col] in 2D array
void shahin_array2d_set(void* array2d, int64_t row, int64_t col, int64_t value) {
    if (array2d == NULL) {
        fprintf(stderr, "Error: null 2D array access\n");
        fflush(stderr);
        abort();
    }
    int64_t rows;
    int64_t cols;
    shahin_memory_lock_acquire();
    shahin_array2d_require_handle_locked(array2d, &rows, &cols);
    if (!shahin_array2d_dimensions_are_valid(rows, cols)
        || row < 0 || row >= rows || col < 0 || col >= cols) {
        fprintf(stderr, "Error: 2D array index out of bounds: [%lld, %lld] (size: %lld x %lld)\n", 
                (long long)row, (long long)col, (long long)rows, (long long)cols);
        fflush(stderr);
        abort();
    }
    int64_t* data = (int64_t*)((char*)array2d + sizeof(int64_t) * 2);
    int64_t index = row * cols + col;
    data[index] = value;
    shahin_memory_lock_release();
}

// Get number of rows in 2D array
int64_t shahin_array2d_rows(void* array2d) {
    if (array2d == NULL) {
        fprintf(stderr, "Error: cannot read the row count of a null 2D array\n");
        fflush(stderr);
        abort();
    }
    int64_t rows;
    int64_t cols;
    shahin_memory_lock_acquire();
    shahin_array2d_require_handle_locked(array2d, &rows, &cols);
    shahin_memory_lock_release();
    return rows;
}

// Get number of columns in 2D array
int64_t shahin_array2d_cols(void* array2d) {
    if (array2d == NULL) {
        fprintf(stderr, "Error: cannot read the column count of a null 2D array\n");
        fflush(stderr);
        abort();
    }
    int64_t rows;
    int64_t cols;
    shahin_memory_lock_acquire();
    shahin_array2d_require_handle_locked(array2d, &rows, &cols);
    shahin_memory_lock_release();
    return cols;
}

// Free 2D array
void shahin_array2d_free(void* array2d) {
    if (array2d == NULL) return;

    if (!untrack_array2d_allocation(array2d)) {
        fprintf(stderr, "Error: invalid or released 2D array handle\n");
        fflush(stderr);
        abort();
    }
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

// Store an OWNED pointer element, releasing the element it replaces.
// The caller hands over a fresh allocation (the backend duplicates every
// string store), so the slot is the sole owner of `value`; the slot it
// overwrites was the sole owner of `old`, which must be released or the
// allocation leaks. `shahin_array_new_typed` zero-initializes its buffer, so
// untouched slots read back as NULL and need no release.
void shahin_array_set_owned(void* array, int64_t index, void* value) {
    shahin_array_require_nonnull(array, "owned array set", "array");
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_index_is_valid(arr, index)) return;
    if (arr->element_size != (int64_t)sizeof(void*)) {
        fprintf(stderr, "Error: owned array store requires pointer-sized elements\n");
        return;
    }
    void** slot = (void**)(arr->data + (size_t)index * (size_t)arr->element_size);
    void* old = *slot;
    *slot = value;
    if (old != NULL && old != value) {
        shahin_free(old);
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
    shahin_memory_lock_acquire();
    int64_t current = total_allocated - total_freed;
    shahin_memory_lock_release();
    return current;
}

void shahin_print_memory_stats() {
    shahin_memory_lock_acquire();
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
    shahin_memory_lock_release();
}

// Check for memory leaks at program exit
void shahin_check_leaks() {
    shahin_memory_lock_acquire();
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
    shahin_memory_lock_release();
}

// Initialize memory tracking (call at program start). Reinitialization is
// ignored while any tracked allocation is live; this avoids orphaning blocks.
void shahin_init_memory() {
    shahin_memory_lock_acquire();
    if (memory_head != NULL) {
        shahin_memory_lock_release();
        return;
    }
    total_allocated = 0;
    total_freed = 0;
    next_allocation_id = 1;
    shahin_memory_lock_release();
    
    // Register cleanup function
    atexit(shahin_check_leaks);
}

// --- File I/O ---

/* SH-RUNTIME-SURFACE-GAP-01 slice 3: the four functions below predate the file
 * family block further down and opened paths through the narrow CRT, which on
 * Windows resolves against the active code page — so `اقرأ_ملف("ملف.txt")`
 * missed files whose names are not ASCII. They now share `shahin_open_utf8`,
 * declared here and defined with the family block. */
static FILE* shahin_open_utf8(const char* path, const char* mode);

/* A UTF-8 Arabic path costs ~3 bytes per character, so the old 255-byte cap
 * rejected roughly 85 characters — a normal-length Arabic filename. The wide
 * calls have no fixed buffer, so the cap is a sanity limit on length only. */
#define SHAHIN_MAX_PATH_BYTES 4096

int64_t shahin_file_write(const char* filename, const char* content) {
    if (!filename || !content) return -1;
    
    // Validate filename length
    if (strlen(filename) > SHAHIN_MAX_PATH_BYTES) {
        fprintf(stderr, "Error: Filename too long\n");
        return -1;
    }
    
    FILE* f = shahin_open_utf8(filename, "w");
    if (!f) return -1;
    
    size_t written = fprintf(f, "%s", content);
    fclose(f);
    return (int64_t)written;
}

char* shahin_file_read(const char* filename) {
    if (!filename) return NULL;
    
    // Validate filename
    if (strlen(filename) > SHAHIN_MAX_PATH_BYTES) {
        fprintf(stderr, "Error: Filename too long\n");
        return NULL;
    }
    
    FILE* f = shahin_open_utf8(filename, "rb");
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
        char* empty = (char*)shahin_malloc(1);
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
    
    char* buffer = (char*)shahin_malloc((int64_t)alloc_size);
    if (!buffer) {
        fclose(f);
        return NULL;
    }

    size_t bytes_read = fread(buffer, 1, (size_t)size, f);
    int read_failed = bytes_read != (size_t)size || ferror(f);
    int close_failed = fclose(f) != 0;
    if (read_failed || close_failed) {
        /* Never publish a truncated buffer as a successful file read. */
        shahin_free(buffer);
        return NULL;
    }
    buffer[bytes_read] = '\0';
    return buffer;
}

int64_t shahin_file_exists(const char* filename) {
    if (!filename) return 0;
    
    // Validate filename
    if (strlen(filename) > SHAHIN_MAX_PATH_BYTES) {
        return 0;
    }
    
    FILE* f = shahin_open_utf8(filename, "r");
    if (f) {
        fclose(f);
        return 1;
    }
    return 0;
}

// Get file size safely
int64_t shahin_file_size(const char* filename) {
    if (!filename) return -1;
    
    FILE* f = shahin_open_utf8(filename, "rb");
    if (!f) return -1;
    
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return -1;
    }
    
    long size = ftell(f);
    fclose(f);
    
    return (size >= 0) ? size : -1;
}

/* =====================================================================
 * SH-RUNTIME-SURFACE-GAP-01, slice 3 — the file half of the runtime.
 *
 * `src/stdlib/ملفات.sha` declares 23 externs. Runtime implementations and
 * compiler reachability are intentionally separate: only individually
 * audited names may be mapped into the language ABI. The current enabled
 * subset and its evidence are tracked in
 * docs/compiler/SH-FILES-SAFE-QUERIES-01.md; pointer-result and opaque-handle
 * entries remain quarantined until their ownership contracts are complete.
 *
 * Paths arrive as `نص`, i.e. UTF-8 bytes. Windows paths are converted
 * strictly to UTF-16 and use wide Win32/CRT entry points. Invalid UTF-8,
 * conversion/allocation failure, or a failed wide operation is returned as
 * failure; there is no active-code-page fallback. POSIX receives UTF-8 bytes
 * directly as filesystem path bytes.
 *
 * Return conventions are per-symbol, not inferred from source-level types:
 *   audited _c status wrappers -> عدد: 0 success / -1 failure (or byte count)
 *   pointer-result functions   -> individually audited; currently quarantined
 *   opaque handle/result APIs  -> generation-checked int64 tokens; runtime-private
 * ===================================================================== */

#ifdef _WIN32
#include <direct.h>
#include <wchar.h>
#include <sys/stat.h>

// Strict UTF-8 -> UTF-16 conversion. Callers fail closed on conversion or
// wide-API errors; never reinterpret the original bytes through the ACP.
static wchar_t* shahin_utf8_to_wide(const char* s) {
    if (s == NULL || s[0] == '\0') return NULL;
    int wlen = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, NULL, 0);
    if (wlen <= 0) return NULL;
    wchar_t* w = (wchar_t*)malloc((size_t)wlen * sizeof(wchar_t));
    if (w == NULL) return NULL;
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, w, wlen) <= 0) {
        free(w);
        return NULL;
    }
    return w;
}

static FILE* shahin_open_utf8(const char* path, const char* mode) {
    if (path == NULL || mode == NULL) return NULL;
    wchar_t* wp = shahin_utf8_to_wide(path);
    wchar_t* wm = shahin_utf8_to_wide(mode);
    if (wp == NULL || wm == NULL) {
        if (wp) free(wp);
        if (wm) free(wm);
        return NULL;
    }
    FILE* f = _wfopen(wp, wm);
    free(wp);
    free(wm);
    return f;
}

static int64_t shahin_remove_utf8(const char* path) {
    if (path == NULL || path[0] == '\0') return -1;
    wchar_t* wp = shahin_utf8_to_wide(path);
    if (wp == NULL) return -1;
    int r = DeleteFileW(wp) ? 0 : -1;
    free(wp);
    return r == 0 ? 0 : -1;
}

static int64_t shahin_mkdir_utf8(const char* path) {
    if (path == NULL || path[0] == '\0') return -1;
    wchar_t* wp = shahin_utf8_to_wide(path);
    if (wp == NULL) return -1;
    int r = _wmkdir(wp);
    free(wp);
    return r == 0 ? 0 : -1;
}

static int64_t shahin_is_dir_utf8(const char* path) {
    if (path == NULL || path[0] == '\0') return 0;
    wchar_t* wp = shahin_utf8_to_wide(path);
    if (wp == NULL) return 0;
    DWORD attr = GetFileAttributesW(wp);
    free(wp);
    return (attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
}
#else
#include <unistd.h>
#include <sys/stat.h>
#include <errno.h>

static FILE* shahin_open_utf8(const char* path, const char* mode) {
    if (path == NULL || path[0] == '\0' || mode == NULL || mode[0] == '\0') return NULL;
    return fopen(path, mode);
}
static int64_t shahin_remove_utf8(const char* path) {
    if (path == NULL || path[0] == '\0') return -1;
    return unlink(path) == 0 ? 0 : -1;
}
static int64_t shahin_mkdir_utf8(const char* path) {
    if (path == NULL || path[0] == '\0') return -1;
    if (mkdir(path, 0755) == 0) return 0;
    if (errno != EEXIST) return -1;
    struct stat st;
    return (stat(path, &st) == 0 && S_ISDIR(st.st_mode)) ? 0 : -1;
}
static int64_t shahin_is_dir_utf8(const char* path) {
    if (path == NULL || path[0] == '\0') return 0;
    struct stat st;
    return (stat(path, &st) == 0 && S_ISDIR(st.st_mode)) ? 1 : 0;
}
#endif

// Allocate a heap copy of `len` bytes from `src`, always NUL-terminated.
static char* shahin_heap_text(const char* src, int64_t len) {
    if (len < 0) len = 0;
    char* out = (char*)shahin_malloc((size_t)len + 1);
    if (out == NULL) return NULL;
    if (src != NULL && len > 0) memcpy(out, src, (size_t)len);
    out[len] = '\0';
    return out;
}

// Opaque integer tokens encode a slot index and generation. Zero is invalid;
 // a released slot can be reused without making an old token valid again.
#define SHAHIN_MAX_FILE_HANDLES 4096
#define SHAHIN_TOKEN_INDEX_BITS 17
#define SHAHIN_TOKEN_INDEX_MASK ((UINT64_C(1) << SHAHIN_TOKEN_INDEX_BITS) - 1)
#define SHAHIN_TOKEN_MAX_GENERATION ((uint64_t)INT64_MAX >> SHAHIN_TOKEN_INDEX_BITS)

static int64_t shahin_make_token(size_t index, uint64_t generation) {
    return (int64_t)((generation << SHAHIN_TOKEN_INDEX_BITS) |
                     ((uint64_t)index + 1));
}

static int shahin_decode_token(int64_t token, size_t slot_count,
                               size_t* index_out, uint64_t* generation_out) {
    if (token <= 0 || index_out == NULL || generation_out == NULL) return 0;
    uint64_t raw = (uint64_t)token;
    uint64_t encoded_index = raw & SHAHIN_TOKEN_INDEX_MASK;
    uint64_t generation = raw >> SHAHIN_TOKEN_INDEX_BITS;
    if (encoded_index == 0 || encoded_index > slot_count || generation == 0) return 0;
    *index_out = (size_t)(encoded_index - 1);
    *generation_out = generation;
    return 1;
}

typedef struct ShahinFileHandleSlot {
    FILE* stream;
    uint64_t generation;
    int active;
} ShahinFileHandleSlot;

static ShahinFileHandleSlot shahin_file_handles[SHAHIN_MAX_FILE_HANDLES];

static int64_t shahin_file_register_handle(FILE* stream) {
    if (stream == NULL) return 0;
    shahin_file_lock_acquire();
    for (size_t i = 0; i < SHAHIN_MAX_FILE_HANDLES; ++i) {
        ShahinFileHandleSlot* slot = &shahin_file_handles[i];
        if (!slot->active && slot->generation < SHAHIN_TOKEN_MAX_GENERATION) {
            slot->generation++;
            slot->stream = stream;
            slot->active = 1;
            int64_t token = shahin_make_token(i, slot->generation);
            shahin_file_lock_release();
            return token;
        }
    }
    shahin_file_lock_release();
    fclose(stream);
    return 0;
}

static ShahinFileHandleSlot* shahin_file_find_handle(int64_t token) {
    size_t index;
    uint64_t generation;
    if (!shahin_decode_token(token, SHAHIN_MAX_FILE_HANDLES, &index, &generation)) {
        return NULL;
    }
    ShahinFileHandleSlot* slot = &shahin_file_handles[index];
    return (slot->active && slot->generation == generation) ? slot : NULL;
}

static FILE* shahin_file_get_stream(int64_t handle) {
    ShahinFileHandleSlot* slot = shahin_file_find_handle(handle);
    return slot != NULL ? slot->stream : NULL;
}
// ملف_افتح(مسار: نص, وضع: عدد) -> عدد — generation-checked opaque token.
// وضع is the prelude file-mode enum: 0=قراءة 1=كتابة 2=إلحاق 3=قراءة_كتابة.
int64_t shahin_file_open(void* path, int64_t mode) {
    const char* p = (const char*)path;
    if (p == NULL) return 0;
    const char* m;
    switch (mode) {
        case 0: m = "rb"; break;
        case 1: m = "wb"; break;
        case 2: m = "ab"; break;
        case 3: m = "r+b"; break;
        default: return 0;
    }
    return shahin_file_register_handle(shahin_open_utf8(p, m));
}

// _فتح_ملف_c(مسار: نص, وضع: نص) -> عدد — generation-checked opaque token.
int64_t shahin_file_open_mode(void* path, void* mode) {
    const char* p = (const char*)path;
    const char* m = (const char*)mode;
    if (p == NULL || m == NULL) return 0;
    return shahin_file_register_handle(shahin_open_utf8(p, m));
}

// _إغلاق_ملف_c(مقبض: عدد) -> عدد — consumes one valid generation token.
int64_t shahin_file_close(int64_t handle) {
    shahin_file_lock_acquire();
    ShahinFileHandleSlot* slot = shahin_file_find_handle(handle);
    if (slot == NULL || slot->stream == NULL) {
        shahin_file_lock_release();
        return -1;
    }
    FILE* stream = slot->stream;
    slot->stream = NULL;
    slot->active = 0;
    int close_status = fclose(stream);
    shahin_file_lock_release();
    return close_status == 0 ? 0 : -1;
}
// Length-carrying byte results. Status: 0=success, 1=end-of-file; token 0 signals error.
// The payload is binary data: embedded NUL and invalid UTF-8 are preserved.
typedef struct ShahinFileReadResult {
    int64_t status;
    int64_t length;
    unsigned char data[];
} ShahinFileReadResult;

/* Result handles use the same index+generation integer token scheme as file
 * handles. Slots are reusable; a stale token cannot match a later generation. */
#define SHAHIN_MAX_FILE_READ_RESULTS 65536
typedef struct ShahinFileReadResultSlot {
    ShahinFileReadResult* value;
    uint64_t generation;
    int active;
} ShahinFileReadResultSlot;

static ShahinFileReadResultSlot shahin_file_read_results[SHAHIN_MAX_FILE_READ_RESULTS];

static ShahinFileReadResultSlot* shahin_file_find_read_result(int64_t token) {
    size_t index;
    uint64_t generation;
    if (!shahin_decode_token(token, SHAHIN_MAX_FILE_READ_RESULTS,
                             &index, &generation)) {
        return NULL;
    }
    ShahinFileReadResultSlot* slot = &shahin_file_read_results[index];
    return (slot->active && slot->generation == generation) ? slot : NULL;
}

static int64_t shahin_file_register_read_result(ShahinFileReadResult* value) {
    if (value == NULL) return 0;
    shahin_result_lock_acquire();
    for (size_t i = 0; i < SHAHIN_MAX_FILE_READ_RESULTS; ++i) {
        ShahinFileReadResultSlot* slot = &shahin_file_read_results[i];
        if (!slot->active && slot->generation < SHAHIN_TOKEN_MAX_GENERATION) {
            slot->generation++;
            slot->value = value;
            slot->active = 1;
            int64_t token = shahin_make_token(i, slot->generation);
            shahin_result_lock_release();
            return token;
        }
    }
    shahin_result_lock_release();
    return 0;
}

static ShahinFileReadResult* shahin_file_get_read_result_locked(int64_t token) {
    ShahinFileReadResultSlot* slot = shahin_file_find_read_result(token);
    return slot != NULL ? slot->value : NULL;
}

static ShahinFileReadResult* shahin_file_read_result_alloc(size_t capacity) {
    if (capacity > MAX_FILE_SIZE
        || capacity > (size_t)INT64_MAX - sizeof(ShahinFileReadResult)) return NULL;
    return (ShahinFileReadResult*)shahin_malloc(
        (int64_t)(sizeof(ShahinFileReadResult) + capacity));
}

/* File payloads have their own 10 MiB policy; the general string allocator
 * intentionally keeps its tighter 1 MiB bound. Keep tracker metadata and the
 * realloc pointer update under the allocator lock, exactly as shahin_realloc. */
static ShahinFileReadResult* shahin_file_read_result_grow(
    ShahinFileReadResult* result, size_t capacity) {
    if (result == NULL || capacity > MAX_FILE_SIZE
        || capacity > (size_t)INT64_MAX - sizeof(*result)) return NULL;
    int64_t new_size = (int64_t)(sizeof(*result) + capacity);
    shahin_memory_lock_acquire();
    MemoryBlock* block = memory_head;
    while (block != NULL && block->ptr != result) block = block->next;
    if (block == NULL) {
        shahin_memory_lock_release();
        return NULL;
    }
    size_t old_size = block->size;
    void* moved = realloc(result, (size_t)new_size);
    if (moved == NULL) {
        shahin_memory_lock_release();
        return NULL;
    }
    block->ptr = moved;
    block->size = (size_t)new_size;
    total_allocated += new_size - (int64_t)old_size;
    shahin_memory_lock_release();
    return (ShahinFileReadResult*)moved;
}

// Consume one result generation. Forged, stale, and repeated tokens are inert.
void shahin_file_read_result_free(int64_t token) {
    if (token == 0) return;
    shahin_result_lock_acquire();
    ShahinFileReadResultSlot* slot = shahin_file_find_read_result(token);
    if (slot == NULL || slot->value == NULL) {
        shahin_result_lock_release();
        return;
    }
    ShahinFileReadResult* value = slot->value;
    slot->value = NULL;
    slot->active = 0;
    shahin_result_lock_release();
    shahin_free(value);
}

int64_t shahin_file_read_result_status(int64_t token) {
    shahin_result_lock_acquire();
    ShahinFileReadResult* value = shahin_file_get_read_result_locked(token);
    int64_t status = value != NULL ? value->status : -1;
    shahin_result_lock_release();
    return status;
}

int64_t shahin_file_read_result_length(int64_t token) {
    shahin_result_lock_acquire();
    ShahinFileReadResult* value = shahin_file_get_read_result_locked(token);
    int64_t length = value != NULL ? value->length : -1;
    shahin_result_lock_release();
    return length;
}

// Atomically snapshot status and length for callers that share a token.
int64_t shahin_file_read_result_info(int64_t token, int64_t* status_out,
                                     int64_t* length_out) {
    if (status_out == NULL || length_out == NULL) return -1;
    shahin_result_lock_acquire();
    ShahinFileReadResult* value = shahin_file_get_read_result_locked(token);
    if (value == NULL) {
        shahin_result_lock_release();
        return -1;
    }
    *status_out = value->status;
    *length_out = value->length;
    shahin_result_lock_release();
    return 0;
}

// Copy a bounded byte range while holding the registry lock. This prevents
// concurrent release from invalidating the payload during the copy.
int64_t shahin_file_read_result_copy(int64_t token, int64_t offset,
                                     void* destination, int64_t length) {
    if (offset < 0 || length < 0 || (length > 0 && destination == NULL)) return -1;
    shahin_result_lock_acquire();
    ShahinFileReadResult* value = shahin_file_get_read_result_locked(token);
    if (value == NULL || offset > value->length ||
        length > value->length - offset) {
        shahin_result_lock_release();
        return -1;
    }
    if (length > 0) {
        memcpy(destination, value->data + (size_t)offset, (size_t)length);
    }
    shahin_result_lock_release();
    return length;
}

int64_t shahin_file_read_line_result(int64_t handle) {
    shahin_file_lock_acquire();
    FILE* f = shahin_file_get_stream(handle);
    if (f == NULL) { shahin_file_lock_release(); return 0; }
    size_t cap = 128, len = 0;
    ShahinFileReadResult* result = shahin_file_read_result_alloc(cap);
    if (result == NULL) { shahin_file_lock_release(); return 0; }
    int c;
    while ((c = fgetc(f)) != EOF) {
        if (c == '\n') break;
        if (len == cap) {
            if (cap >= MAX_FILE_SIZE) {
                shahin_free(result); shahin_file_lock_release(); return 0;
            }
            size_t next = cap * 2;
            if (next > MAX_FILE_SIZE) next = MAX_FILE_SIZE;
            ShahinFileReadResult* grown = shahin_file_read_result_grow(result, next);
            if (grown == NULL) {
                shahin_free(result); shahin_file_lock_release(); return 0;
            }
            result = grown;
            cap = next;
        }
        result->data[len++] = (unsigned char)c;
    }
    if (c == EOF && ferror(f)) {
        shahin_free(result);
        shahin_file_lock_release();
        return 0;
    }
    if (c == EOF && len == 0) {
        result->status = 1;
        result->length = 0;
    } else {
        if (len > 0 && result->data[len - 1] == '\r') len--;
        result->status = 0;
        result->length = (int64_t)len;
    }
    int64_t token = shahin_file_register_read_result(result);
    if (token == 0) shahin_free(result);
    shahin_file_lock_release();
    return token;
}

int64_t shahin_file_read_all_result(void* path) {
    const char* p = (const char*)path;
    if (p == NULL) return 0;
    FILE* f = shahin_open_utf8(p, "rb");
    if (f == NULL) return 0;
    size_t cap = 4096, len = 0;
    ShahinFileReadResult* result = shahin_file_read_result_alloc(cap);
    if (result == NULL) { fclose(f); return 0; }
    for (;;) {
        if (len == cap) {
            if (cap >= MAX_FILE_SIZE) {
                int extra = fgetc(f);
                if (extra != EOF || ferror(f)) {
                    shahin_free(result); fclose(f); return 0;
                }
                break;
            }
            size_t next = cap * 2;
            if (next > MAX_FILE_SIZE) next = MAX_FILE_SIZE;
            ShahinFileReadResult* grown = shahin_file_read_result_grow(result, next);
            if (grown == NULL) {
                shahin_free(result); fclose(f); return 0;
            }
            result = grown;
            cap = next;
        }
        size_t got = fread(result->data + len, 1, cap - len, f);
        len += got;
        if (got == 0) break;
    }
    int failed = ferror(f);
    int close_failed = fclose(f) != 0;
    if (failed || close_failed) {
        shahin_free(result);
        return 0;
    }
    result->status = 0;
    result->length = (int64_t)len;
    int64_t token = shahin_file_register_read_result(result);
    if (token == 0) shahin_free(result);
    return token;
}
// _اقرأ_سطر_c(مقبض: عدد) -> نص
// Heap line with the terminator stripped; NULL at end of input or on error.
// A blank line is "" and not NULL, so the caller can tell the two apart.
char* shahin_file_read_line(int64_t handle) {
    shahin_file_lock_acquire();
    FILE* f = shahin_file_get_stream(handle);
    if (f == NULL) { shahin_file_lock_release(); return NULL; }
    size_t cap = 128, len = 0;
    char* buf = (char*)shahin_malloc(cap);
    if (buf == NULL) { shahin_file_lock_release(); return NULL; }
    int c;
    while ((c = fgetc(f)) != EOF) {
        if (c == '\n') break;
        if (len + 1 >= cap) {
            /* Text allocations, including the trailing NUL, are capped at 1 MiB. */
            if (cap >= (size_t)MAX_STRING_LENGTH) {
                shahin_free(buf);
                shahin_file_lock_release();
                return NULL;
            }
            size_t next = cap * 2;
            if (next > (size_t)MAX_STRING_LENGTH) next = (size_t)MAX_STRING_LENGTH;
            char* grown = (char*)shahin_realloc(buf, (int64_t)next);
            if (grown == NULL) { shahin_free(buf); shahin_file_lock_release(); return NULL; }
            buf = grown; cap = next;
        }
        buf[len++] = (char)c;
    }
    if (c == EOF && ferror(f)) { shahin_free(buf); shahin_file_lock_release(); return NULL; }
    if (c == EOF && len == 0) { shahin_free(buf); shahin_file_lock_release(); return NULL; }
    while (len > 0 && buf[len - 1] == '\r') len--;   /* CRLF in a binary handle */
    buf[len] = '\0';
    shahin_file_lock_release();
    return buf;
}

// _اكتب_c(مقبض: عدد, بيانات: نص, طول: عدد) -> عدد
// Writes exactly `طول` bytes (binary-safe; embedded NULs are data).
// Returns the bytes actually written, or -1.
static int64_t shahin_file_write_stream(FILE* f, void* data, int64_t len) {
    if (f == NULL || data == NULL || len < 0) return -1;
    size_t written = fwrite((const char*)data, 1, (size_t)len, f);
    return (int64_t)written;
}

int64_t shahin_file_write_handle(int64_t handle, void* data, int64_t len) {
    shahin_file_lock_acquire();
    int64_t written = shahin_file_write_stream(shahin_file_get_stream(handle), data, len);
    shahin_file_lock_release();
    return written;
}

/* ملف_اكتب(م: عدد, بيانات: نص) -> عدد — convenience NUL-terminated text write. */
int64_t shahin_file_write_text(int64_t handle, void* data) {
    if (data == NULL) return -1;
    return shahin_file_write_handle(handle, data, (int64_t)strlen((const char*)data));
}

// _اكتب_كامل_c(مسار: نص, بيانات: نص, طول: عدد) -> عدد
// Open, write `طول` bytes, close. Returns bytes written or -1.
int64_t shahin_file_write_all_bytes(void* path, void* data, int64_t len) {
    // Validate the complete request before opening with "wb"; otherwise an
    // invalid buffer/length could truncate an existing file before failing.
    if (path == NULL || data == NULL || len < 0) return -1;
    FILE* f = shahin_open_utf8((const char*)path, "wb");
    if (f == NULL) return -1;
    int64_t written = shahin_file_write_stream(f, data, len);
    // A successful fwrite is not sufficient: buffered bytes may still fail
    // during fclose/flush (for example, when the destination is full).
    int close_status = fclose(f);
    if (written < 0 || close_status != 0) return -1;
    return written;
}

// ملف_اقرأ_كامل(مسار: نص) -> مؤشر — heap text, NULL when the file is
// missing or unreadable. Same contract as shahin_file_read, without that
// function's 255-character path limit.
char* shahin_file_read_all(void* path) {
    const char* p = (const char*)path;
    if (p == NULL) return NULL;
    FILE* f = shahin_open_utf8(p, "rb");
    if (f == NULL) return NULL;
    size_t cap = 4096, len = 0;
    char* buf = (char*)shahin_malloc(cap);
    if (buf == NULL) { fclose(f); return NULL; }
    for (;;) {
        /* A text result needs one byte for NUL inside the 1 MiB allocator cap. */
        if (len == (size_t)MAX_STRING_LENGTH - 1) {
            int extra = fgetc(f);
            if (extra != EOF || ferror(f)) {
                shahin_free(buf);
                fclose(f);
                return NULL;
            }
            break;
        }
        if (len + 1 >= cap) {
            if (cap >= (size_t)MAX_STRING_LENGTH) {
                shahin_free(buf);
                fclose(f);
                return NULL;
            }
            size_t next = cap * 2;
            if (next > (size_t)MAX_STRING_LENGTH) next = (size_t)MAX_STRING_LENGTH;
            char* grown = (char*)shahin_realloc(buf, (int64_t)next);
            if (grown == NULL) { shahin_free(buf); fclose(f); return NULL; }
            buf = grown;
            cap = next;
        }
        size_t available = cap - len - 1;
        size_t chunk = available < 4096 ? available : 4096;
        size_t got = fread(buf + len, 1, chunk, f);
        len += got;
        if (got < chunk) {
            if (ferror(f)) { shahin_free(buf); fclose(f); return NULL; }
            break;
        }
    }
    if (fclose(f) != 0) { shahin_free(buf); return NULL; }
    buf[len] = '\0';
    return buf;
}

// --- error-string results for the high-level externs (proposed ABI) ---
// NULL means success; anything else is a heap message for ملف_حرر_نتيجة_نص.
static char* shahin_file_error(const char* op, const char* path) {
    char msg[1024];
    snprintf(msg, sizeof(msg), "فشلت العملية %s على المسار %s",
             op ? op : "?", path ? path : "(فارغ)");
    return shahin_heap_text(msg, (int64_t)strlen(msg));
}

// ملف_اكتب_كامل(مسار: نص, محتوى: نص) -> مؤشر
void* shahin_file_write_all(void* path, void* content) {
    const char* p = (const char*)path;
    const char* c = (const char*)content;
    if (p == NULL || c == NULL) return (void*)shahin_file_error("كتابة", p);
    int64_t written = shahin_file_write_all_bytes((void*)p, (void*)c, (int64_t)strlen(c));
    if (written < 0) return (void*)shahin_file_error("كتابة", p);
    return NULL;
}

// ملف_احذف(مسار: نص) -> مؤشر
void* shahin_file_delete(void* path) {
    const char* p = (const char*)path;
    if (p == NULL) return (void*)shahin_file_error("حذف", p);
    if (shahin_remove_utf8(p) != 0) return (void*)shahin_file_error("حذف", p);
    return NULL;
}

// مجلد_أنشئ(مسار: نص) -> مؤشر — creates every missing component, so a
// nested Arabic path works in one call. An existing directory is success.
void* shahin_dir_create(void* path) {
    const char* p = (const char*)path;
    if (p == NULL || p[0] == '\0') return (void*)shahin_file_error("إنشاء مجلد", p);
    char* copy = shahin_heap_text(p, (int64_t)strlen(p));
    if (copy == NULL) return (void*)shahin_file_error("إنشاء مجلد", p);
    for (char* s = copy + 1; *s; s++) {
        if ((*s == '/' || *s == '\\') && s[-1] != ':') {
            char saved = *s;
            *s = '\0';
            if (copy[0] && shahin_is_dir_utf8(copy) == 0) {
                if (shahin_mkdir_utf8(copy) != 0 && shahin_is_dir_utf8(copy) == 0) {
                    shahin_free(copy);
                    return (void*)shahin_file_error("إنشاء مجلد", p);
                }
            }
            *s = saved;
        }
    }
    if (shahin_is_dir_utf8(copy) == 0 && shahin_mkdir_utf8(copy) != 0
        && shahin_is_dir_utf8(copy) == 0) {
        shahin_free(copy);
        return (void*)shahin_file_error("إنشاء مجلد", p);
    }
    shahin_free(copy);
    return NULL;
}

// مجلد_موجود(مسار: نص) -> منطقي
int64_t shahin_dir_exists(void* path) {
    if (path == NULL) return 0;
    return shahin_is_dir_utf8((const char*)path);
}

// _يوجد_مجلد_c(مسار: نص) -> عدد — same test, C-layer return type.
int64_t shahin_dir_exists_c(void* path) {
    return shahin_dir_exists(path);
}

// _أنشئ_مجلد_c(مسار: نص) -> عدد — recursive, 0 on success (already there too).
int64_t shahin_dir_create_c(void* path) {
    void* err = shahin_dir_create(path);
    int64_t status = err == NULL ? 0 : -1;
    if (err != NULL) shahin_free(err);
    return status;
}

// _احذف_ملف_c(مسار: نص) -> عدد
int64_t shahin_file_delete_c(void* path) {
    if (path == NULL) return -1;
    return shahin_remove_utf8((const char*)path);
}

// _يوجد_ملف_c(مسار: نص) -> عدد, and ملف_موجود(مسار: نص) -> منطقي.
// Uses attributes rather than fopen so a read-locked file still counts as
// there, and so opening a file never mutates its access time as a side
// effect of a question.
int64_t shahin_file_exists_path(void* path) {
    const char* p = (const char*)path;
    if (p == NULL) return 0;
#ifdef _WIN32
    wchar_t* wp = shahin_utf8_to_wide(p);
    if (wp == NULL) return 0;
    DWORD attr = GetFileAttributesW(wp);
    free(wp);
    return (attr != INVALID_FILE_ATTRIBUTES && !(attr & FILE_ATTRIBUTE_DIRECTORY)) ? 1 : 0;
#else
    struct stat st;
    return (stat(p, &st) == 0 && S_ISREG(st.st_mode)) ? 1 : 0;
#endif
}

// مسار_التشغيل_الحالي() -> مؤشر, and _احصل_مسار_حالي_c() -> نص.
// Heap UTF-8 absolute path of the working directory, NULL on failure.
char* shahin_current_dir(void) {
#ifdef _WIN32
    wchar_t buf[4096];
    DWORD n = GetCurrentDirectoryW(4096, buf);
    if (n == 0 || n >= 4096) return NULL;
    int u8 = WideCharToMultiByte(CP_UTF8, 0, buf, -1, NULL, 0, NULL, NULL);
    if (u8 <= 0) return NULL;
    char* out = (char*)shahin_malloc((size_t)u8);
    if (out == NULL) return NULL;
    if (WideCharToMultiByte(CP_UTF8, 0, buf, -1, out, u8, NULL, NULL) <= 0) {
        shahin_free(out);
        return NULL;
    }
    return out;
#else
    char* p = getcwd(NULL, 0);
    if (p == NULL) return NULL;
    char* out = shahin_heap_text(p, (int64_t)strlen(p));
    free(p);
    return out;
#endif
}

// --- Array Bounds Checking Functions ---

// Check array access and return index if safe, otherwise panic
/* SH-RUNTIME-SURFACE-GAP-01 — the only symbol the compiler declares in every
 * module that no C source defined. `mir_to_ir.rs:605` and `runtime_abi.rs`
 * emit `declare void @shahin_bounds_check(i64, i64, i8*)`, so the first
 * lowering that calls it would fail at link time. Programs link today only
 * because nothing references it — the scan in `src/qamar/compile.rs` found it.
 *
 * Contract (assumed, and it must be confirmed by whoever wires the call):
 * in-bounds is a silent no-op; out-of-bounds traps with the message the call
 * site passed, so the wording comes from the lowering, not invented here. The
 * third argument is the language's مؤشر (i8*); a null message falls back to the
 * same text panic_bounds_check uses. */
void shahin_bounds_check(int64_t index, int64_t len, const char* message) {
    if (index >= 0 && index < len) {
        return;
    }
    fprintf(stderr, "\n========================================\n");
    fprintf(stderr, "❌ خطأ في الذاكرة (Memory Error)\n");
    if (message != 0 && message[0] != '\0') {
        fprintf(stderr, "%s\n", message);
    } else {
        fprintf(stderr, "محاولة الوصول لموقع خارج حدود المصفوفة!\n");
    }
    fprintf(stderr, "الموقع المطلوب: %lld\n", (long long)index);
    fprintf(stderr, "طول المصفوفة: %lld\n", (long long)len);
    fprintf(stderr, "========================================\n");
    exit(1);
}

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

// Source-first memory copy, matching the stdlib declaration
// `ذاكرة_انسخ(من, إلى, حجم)`. `shahin_copy_memory` takes (dest, src, size), so
// the two entry points exist separately rather than aliasing one another and
// silently swapping the operands. `memmove` is used because the language does
// not forbid overlapping ranges here.
void shahin_memory_copy(void* src, void* dest, int64_t size) {
    if (src && dest && size > 0) {
        memmove(dest, src, (size_t)size);
    }
}

// Zero-fill `size` bytes starting at `ptr` (`ذاكرة_امحح`).
void shahin_zero_memory(void* ptr, int64_t size) {
    if (ptr && size > 0) {
        memset(ptr, 0, (size_t)size);
    }
}

// Byte-range equality (`ذاكرة_قارن`): 1 when both ranges are equal, else 0.
// An empty range is trivially equal; NULL with a non-empty range is only equal
// to NULL (avoids dereferencing a null pointer).
int64_t shahin_memory_equal(void* a, void* b, int64_t size) {
    if (size <= 0) return 1;
    if (a == NULL || b == NULL) return a == b;
    return memcmp(a, b, (size_t)size) == 0;
}

// Reallocate a tracked heap block (`ذاكرة_إعادة`). The returned pointer stays
// under leak tracking with its original allocation identity. On any failure
// (invalid size, untracked pointer, allocator refusal) the original block is
// left untouched and NULL is returned, so the caller keeps a valid handle.
void* shahin_realloc(void* ptr, int64_t size) {
    if (ptr == NULL) {
        return shahin_malloc(size);
    }
    if (!check_size_safe(size)) {
        return NULL;
    }
    shahin_memory_lock_acquire();
    MemoryBlock* block = memory_head;
    while (block != NULL && block->ptr != ptr) {
        block = block->next;
    }
    if (block == NULL) {
        // Not an allocation owned by this runtime; realloc would be undefined.
        shahin_memory_lock_release();
        return NULL;
    }
    size_t old_size = block->size;
    void* new_ptr = realloc(ptr, (size_t)size);
    if (new_ptr == NULL) {
        shahin_memory_lock_release();
        return NULL;
    }
    block->ptr = new_ptr;
    block->size = (size_t)size;
    total_allocated += (int64_t)size - (int64_t)old_size;
    shahin_memory_lock_release();
    return new_ptr;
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

// --- Array Push is defined in the typed API section above (shahin_array_push_copy + legacy wrapper) ---

// --- Array Free ---

void shahin_array_free(void* array) {
    if (array == NULL) return;
    ShahinArray* arr = (ShahinArray*)array;
    if (arr->data) {
        untrack_allocation(arr->data);
        free(arr->data);
    }
    free(arr);
}

void shahin_array_free_with_drop(void* array, void (*drop_element)(void*)) {
    if (!array) return;
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_is_well_formed(arr)) {
        fprintf(stderr, "Error: refusing to destroy elements of an invalid array\n");
        fflush(stderr);
        abort();
    }
    if (drop_element) {
        for (int64_t i = 0; i < arr->length; i++) {
            drop_element(arr->data + (size_t)i * (size_t)arr->element_size);
        }
    }
    shahin_array_free(arr);
}

void shahin_array_drop_elements(void* array) {
    // Element ownership is type-specific and cannot be inferred from raw bytes.
    // Compiler-generated typed drop code destroys owned fields before this call.
    shahin_array_free(array);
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
    void (*drop_value)(void*);
} shahin_dict_t;

// Create a new dictionary
shahin_dict_t* shahin_dict_new() {
    shahin_dict_t* dict = (shahin_dict_t*)malloc(sizeof(shahin_dict_t));
    if (!dict) return NULL;
    dict->entries = NULL;
    dict->count = 0;
    dict->drop_value = NULL;
    return dict;
}

// Create a dictionary whose pointer-valued entries are owned by the container.
shahin_dict_t* shahin_dict_new_owned(void (*drop_value)(void*)) {
    shahin_dict_t* dict = shahin_dict_new();
    if (dict) dict->drop_value = drop_value;
    return dict;
}

// Add or update an entry in the dictionary
static int64_t shahin_dict_add_impl(shahin_dict_t* dict, const char* key, void* value) {
    if (!dict || !key) return 0;
    
    // Check if key exists
    dict_entry_t* entry = dict->entries;
    while (entry) {
        if (strcmp(entry->key, key) == 0) {
            void* previous = entry->value;
            entry->value = value;
            if (previous != value && dict->drop_value) dict->drop_value(previous);
            return 1;
        }
        entry = entry->next;
    }
    
    // Add new entry at the beginning
    entry = (dict_entry_t*)malloc(sizeof(dict_entry_t));
    if (!entry) return 0;
    entry->key = strdup(key);
    if (!entry->key) {
        free(entry);
        return 0;
    }
    if (dict->count == INT64_MAX) {
        free(entry->key);
        free(entry);
        fprintf(stderr, "Error: dictionary size overflow\n");
        return 0;
    }
    entry->value = value;
    entry->next = dict->entries;
    dict->entries = entry;
    dict->count++;
    return 1;
}

void shahin_dict_add(shahin_dict_t* dict, const char* key, void* value) {
    (void)shahin_dict_add_impl(dict, key, value);
}

// This function always consumes `value`: failed insertion drops it through
// `drop_value`, while successful insertion transfers it to the dictionary.
int64_t shahin_dict_add_owned(
    shahin_dict_t* dict,
    const char* key,
    void* value,
    void (*drop_value)(void*)
) {
    if (!drop_value) {
        fprintf(stderr, "Error: owned dictionary insertion requires a value destructor\n");
        return 0;
    }
    if (!dict || dict->drop_value != drop_value || !key) {
        if (dict && dict->drop_value != drop_value) {
            fprintf(stderr, "Error: dictionary value destructor mismatch\n");
        }
        drop_value(value);
        return 0;
    }
    if (shahin_dict_add_impl(dict, key, value)) return 1;
    drop_value(value);
    return 0;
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
            if (dict->drop_value) dict->drop_value(entry->value);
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

// Release dictionary-owned keys, entries, and values when the dictionary was
// created with a type-specific value destructor.
void shahin_dict_free(shahin_dict_t* dict) {
    if (!dict) return;
    dict_entry_t* entry = dict->entries;
    while (entry) {
        dict_entry_t* next = entry->next;
        free(entry->key);
        if (dict->drop_value) dict->drop_value(entry->value);
        free(entry);
        entry = next;
    }
    free(dict);
}

// --- Math Functions ---

double shahin_math_sin(double x) { return sin(x); }
double shahin_math_cos(double x) { return cos(x); }
double shahin_math_acos(double x) { return acos(x); }
double shahin_math_tan(double x) { return tan(x); }
double shahin_math_sqrt(double x) { return sqrt(x); }
double shahin_math_abs(double x) { return fabs(x); }
double shahin_math_pow(double base, double exp) { return pow(base, exp); }
double shahin_math_round(double x) { return round(x); }
double shahin_math_floor(double x) { return floor(x); }
double shahin_math_ceil(double x) { return ceil(x); }

/* B31: explicit integer exponent ABI and numeric constants/conversions. */
double shahin_math_pow_int(double base, int64_t exp) {
    return pow(base, (double)exp);
}
double shahin_math_pi(void) {
    return 3.14159265358979323846;
}
double shahin_math_e(void) { return 2.71828182845904523536; }
double shahin_i64_to_double(int64_t value) { return (double)value; }
double shahin_i64_to_double_precise(int64_t value) { return (double)value; }
double shahin_math_log_base(double x, int64_t base) {
    return log(x) / log((double)base);
}

/* --- Math surface, SH-RUNTIME-SURFACE-GAP-01 (2026-11-03) ---
 * Runtime half only. Each entry names the prelude declaration it is the
 * candidate implementation for, and whether the *language* semantics still
 * need a decision. Registering the name (builtin_registry) and emitting the
 * call (ast_to_mir lowering) belong to the ownership team; the rows are
 * handed over as a patch, not applied here. Domain errors follow the existing
 * convention of this file (shahin_math_sqrt returns NaN for x < 0): these are
 * plain libc wrappers, no silent zeroing and no added panic.
 */

/* رياضيات_لوغاريتم(س: عشري) -> عشري — unambiguous: natural log,
 * because the sibling رياضيات_لوغاريتم_عشرى below is the base-10 one. */
double shahin_math_log(double x) { return log(x); }

/* رياضيات_لوغاريتم_عشرى(س: عشري) -> عشري — unambiguous: log base 10. */
double shahin_math_log10(double x) { return log10(x); }

/* Candidate for رياضيات_لوغاريتم_أسس — that declaration is (س: عشري, أس: عدد),
 * i.e. two parameters, which does not match e^x. Either it means "log of x to
 * the given base" (then it is log(x)/log(base), not exp) or the declaration is
 * wrong. OWNER/DECISION needed; this wrapper is provided so the exp half is not
 * re-argued later. */
double shahin_math_exp(double x) { return exp(x); }

/* رياضيات_تربيع(س: عشري) -> عشري — unambiguous. */
double shahin_math_square(double x) { return x * x; }

/* رياضيات_مكعب(س: عشري) -> عشري — unambiguous. */
double shahin_math_cube(double x) { return x * x * x; }

/* Candidate for رياضيات_واقعى(س: عشري) -> عدد — the direction is clear (real to
 * integer), the rounding mode is not: trunc toward zero is what is implemented
 * here, floor and round are one-line variants. OWNER/DECISION needed. */
int64_t shahin_math_trunc(double x) { return (int64_t)trunc(x); }

/* رياضيات_عدد_صحيح(س: عشري) -> منطقي — unambiguous: is x an exact integer.
 * Returns int64_t 0/1; the LLVM declaration must be `declare i64 @…` and the
 * lowering compares the result to zero. Do NOT copy the existing pattern of
 * declaring i1 over an int64_t definition (shahin_dict_contains,
 * shahin_str_compare): that is a type mismatch that only works because the
 * caller reads the low bit of the return register. */
int64_t shahin_math_is_integer(double x) { return isfinite(x) && floor(x) == x ? 1 : 0; }

/* إحصائي_متوسط(أرقام: مؤشر, عدد: عدد) -> عشري — unambiguous mean over a
 * contiguous buffer. The element type is double, so the call site must pass the
 * array buffer and bitcast it from the language's مؤشر (i8*) to double*.
 * An empty or negative count returns NaN rather than inventing a zero. */
double shahin_stats_mean(const double* values, int64_t count) {
    if (values == 0 || count <= 0) { return 0.0 / 0.0; }
    double sum = 0.0;
    for (int64_t i = 0; i < count; i++) { sum += values[i]; }
    return sum / (double)count;
}

/* No C needed for these, recorded so nobody writes a wrapper twice:
 * رياضيات_تقريب_أسفل and رياضيات_تقريب_أعلا(ن) duplicate shahin_math_floor /
 * shahin_math_ceil already above, and رياضيات_عشرى(س: عدد) -> عشري is a sitofp
 * cast at the call site, not a call at all. */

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

/* B31: عشوائي_حرف() -> حرف. The zero-argument declaration has a total,
 * deterministic alphabet contract: one lowercase ASCII letter. */
int64_t shahin_random_char(void) {
    if (!random_initialized) {
        srand((unsigned int)time(NULL));
        random_initialized = 1;
    }
    return (int64_t)('a' + (rand() % 26));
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

/* =====================================================================
 * SH-RUNTIME-SURFACE-GAP-01, slice 4 — the clock half of the runtime.
 *
 * `src/stdlib/وقت.sha` declares thirteen externs; three were already wired
 * (وقت_الحالي، وقت_حالي_ملي، وقت_نوم above) and the other ten had no runtime
 * symbol and no lowering row. This block writes the ten. The language names
 * each one serves, and the exact lowering/registry rows to merge, are in
 * docs/compiler/SH-TIME-RUNTIME-HANDOVER-01.md.
 *
 * `طاقم` is a `عدد` of seconds since the Unix epoch — the same unit
 * shahin_get_time returns, so a stamp read from one function can be fed to
 * any of these without conversion.
 * ===================================================================== */

/* Broken-down local time. `localtime` returns a pointer to static storage that
 * the next call overwrites, so the struct is copied out through the
 * thread-safe entry point each platform provides. A stamp the OS cannot break
 * down yields all-zero fields rather than a crash: the callers below turn that
 * into an empty text or a zero field, which is visible and non-fatal. */
static int shahin_breakdown_local(int64_t stamp, struct tm* out) {
    time_t t = (time_t)stamp;
    memset(out, 0, sizeof(*out));
#ifdef _WIN32
    return localtime_s(out, &t) == 0 ? 1 : 0;
#else
    return localtime_r(&t, out) != NULL ? 1 : 0;
#endif
}

/* Format a stamp into a fresh heap string. Returns NULL when the stamp is
 * unrepresentable or the format produces nothing. */
static char* shahin_time_format(int64_t stamp, const char* format) {
    struct tm parts;
    if (!shahin_breakdown_local(stamp, &parts)) return NULL;
    char buf[128];
    size_t n = strftime(buf, sizeof(buf), format, &parts);
    if (n == 0) return NULL;             /* 0 means "did not fit" or "empty" */
    return shahin_heap_text(buf, (int64_t)n);
}

// وقت_نص(طاقم: عدد) -> نص — human date and time, e.g. "2026-11-03 18:31:07".
char* shahin_time_to_text(int64_t stamp) {
    return shahin_time_format(stamp, "%Y-%m-%d %H:%M:%S");
}

// وقت_نص_ISO(طاقم: عدد) -> نص — ISO 8601 with a 'T' separator.
// Local time and no zone suffix: the declaration carries no zone argument, and
// a wrong suffix would be worse than an absent one. Flagged in the handover.
char* shahin_time_to_iso8601(int64_t stamp) {
    return shahin_time_format(stamp, "%Y-%m-%dT%H:%M:%S");
}

// Single-field readers. Month is 1..12, not the 0-based `struct tm` value,
// because the language has no other month convention and users count months
// from one. Day is 1..31, hour 0..23, minute/second 0..59.
int64_t shahin_time_year(int64_t stamp) {
    struct tm p; return shahin_breakdown_local(stamp, &p) ? (int64_t)p.tm_year + 1900 : 0;
}
int64_t shahin_time_month(int64_t stamp) {
    struct tm p; return shahin_breakdown_local(stamp, &p) ? (int64_t)p.tm_mon + 1 : 0;
}
int64_t shahin_time_day(int64_t stamp) {
    struct tm p; return shahin_breakdown_local(stamp, &p) ? (int64_t)p.tm_mday : 0;
}
int64_t shahin_time_hour(int64_t stamp) {
    struct tm p; return shahin_breakdown_local(stamp, &p) ? (int64_t)p.tm_hour : 0;
}
int64_t shahin_time_minute(int64_t stamp) {
    struct tm p; return shahin_breakdown_local(stamp, &p) ? (int64_t)p.tm_min : 0;
}
int64_t shahin_time_second(int64_t stamp) {
    struct tm p; return shahin_breakdown_local(stamp, &p) ? (int64_t)p.tm_sec : 0;
}

/* Monotonic nanoseconds: never goes backwards with a clock change, which is
 * what an elapsed-time measurement needs. `clock_gettime(CLOCK_MONOTONIC)` is
 * POSIX; on Windows the performance counter is used and scaled to ns. */
static int64_t shahin_monotonic_ns(void) {
#ifdef _WIN32
    static LARGE_INTEGER freq;        /* QuadPart zero-initialises as static storage */
    static int freq_failed = 0;
    LARGE_INTEGER now;
    if (!QueryPerformanceCounter(&now)) return 0;
    if (freq.QuadPart == 0) {
        if (freq_failed || !QueryPerformanceFrequency(&freq)) { freq_failed = 1; return 0; }
    }
    /* scale through a double so the 64-bit counter cannot overflow mid-div */
    return (int64_t)((double)now.QuadPart / (double)freq.QuadPart * 1000000000.0);
#else
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000000000LL + (int64_t)ts.tv_nsec;
#endif
}

// قياس_وقت_بداية() -> عدد, قياس_وقت_نهاية() -> عدد.
// Both read the same monotonic clock; the caller subtracts. Deliberately
// stateless: a hidden global "last start" would make two measurements in one
// program interfere, and the declarations return a number rather than a
// duration. The alternative reading (نهاية returns the elapsed time since the
// last بداية) is a decision for the owner, noted in the handover.
int64_t shahin_time_mark_start(void) { return shahin_monotonic_ns(); }
int64_t shahin_time_mark_end(void) { return shahin_monotonic_ns(); }

// Elapsed milliseconds between two marks — a convenience the declarations do
// not name, but it is the one arithmetic every caller would repeat.
int64_t shahin_time_elapsed_ms(int64_t start_ns, int64_t end_ns) {
    if (start_ns < 0 || end_ns < start_ns) return 0;
    return (end_ns - start_ns) / 1000000;
}

/* ============================================================
 * SH-RUNTIME-SLICE-5 — text (نصوص) + core pointers (نظام)
 *
 * `نصوص.sha` declares 31 externs; 16 of them had neither a lowering row nor a
 * runtime definition, and `نظام.sha` declares 6 pointer helpers with none. The
 * gate that stops them reaching the backend is `builtin_registry` (E20024), not
 * this file — so these definitions are the missing *runtime half*. The
 * merge-ready lowering + registry rows ship in
 * docs/compiler/SH-TEXT-RUNTIME-HANDOVER-01.md; editing the ownership team's
 * tables is not part of this slice.
 *
 * Conventions kept from the existing string code above:
 *   ABI     — نص/مؤشر are char and void pointers, عدد is int64_t, منطقي is
 *             returned as int64_t 0/1 (the same shape `shahin_str_compare` and
 *             `shahin_string_empty` already use).
 *   index   — every position in this library is a Unicode CODEPOINT index,
 *             matching `shahin_strlen`/`shahin_char_at`/`shahin_string_substring`.
 *   memory  — every text result is a fresh malloc; the caller frees. Nothing
 *             here frees its arguments except `نص_دمج` (pre-existing).
 *   NULL    — a null text reads as the empty string; searches return -1 and a
 *             null list source returns NULL.
 * ============================================================ */

/* Byte offset of codepoint `cp`; clamps at the end of the string. */
static int64_t shahin_byte_of_cp(const unsigned char* s, int64_t cp) {
    int64_t b = 0;
    for (int64_t i = 0; i < cp && s[b]; i++) utf8_decode_at(s, &b);
    return b;
}

/* Number of codepoints in the first `byte` bytes of `s`. */
static int64_t shahin_cp_of_byte(const unsigned char* s, int64_t byte) {
    int64_t b = 0, n = 0;
    while (b < byte && s[b]) { utf8_decode_at(s, &b); n++; }
    return n;
}

/* نص_يبدأ_ب(ن: نص, ب: نص) -> منطقي
 * Byte-prefix == codepoint-prefix for well-formed UTF-8 (sequences are
 * self-synchronising), so strcmp-style work is exact here. */
int64_t shahin_str_starts_with(void* str, void* prefix) {
    const char* s = (const char*)str;
    const char* p = (const char*)prefix;
    if (s == NULL) s = "";
    if (p == NULL) p = "";
    size_t pl = strlen(p);
    if (pl == 0) return 1;
    return strncmp(s, p, pl) == 0 ? 1 : 0;
}

/* نص_ينتهي_ب(ن: نص, ب: نص) -> منطقي */
int64_t shahin_str_ends_with(void* str, void* suffix) {
    const char* s = (const char*)str;
    const char* t = (const char*)suffix;
    if (s == NULL) s = "";
    if (t == NULL) t = "";
    size_t sl = strlen(s), tl = strlen(t);
    if (tl == 0) return 1;
    if (tl > sl) return 0;
    return memcmp(s + (sl - tl), t, tl) == 0 ? 1 : 0;
}

/* نص_ابحث_من(ن: نص, نمط: نص, من: عدد) -> عدد
 * Codepoint index of the first occurrence at or after codepoint `from`,
 * or -1. An empty pattern matches at `from` when `from` is in range. */
int64_t shahin_str_find_from(void* str, void* pattern, int64_t from) {
    const unsigned char* s = (const unsigned char*)str;
    const char* p = (const char*)pattern;
    if (s == NULL || p == NULL) return -1;
    int64_t len = utf8_codepoint_count((const char*)s);
    if (from < 0) from = 0;
    if (from > len) return -1;
    int64_t start = shahin_byte_of_cp(s, from);
    if (*p == '\0') return (strlen((const char*)s + start) == 0 && from != len) ? -1 : from;
    const char* found = strstr((const char*)s + start, p);
    if (found == NULL) return -1;
    return from + shahin_cp_of_byte(s + start, found - (const char*)s - start);
}

/* استبدال_كل(ن: نص, من: نص, إلى: نص) -> نص
 * `shahin_string_replace` already replaces EVERY occurrence, so this is the
 * same operation under the name the declaration uses. Kept as its own symbol
 * so the two declarations stay independent at the ABI level. */
char* shahin_str_replace_all(void* str, void* from, void* to) {
    return shahin_string_replace(str, from, to);
}

/* نص_كرر(ن: نص, عدد: عدد) -> نص — repeats `count` times; count <= 0 gives "". */
char* shahin_str_repeat(void* str, int64_t count) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    if (count < 0) count = 0;
    size_t sl = strlen(s);
    if (sl > 0 && (size_t)count > (SIZE_MAX - 1) / sl) return NULL; /* would overflow */
    char* r = (char*)malloc(sl * (size_t)count + 1);
    if (r == NULL) return NULL;
    for (int64_t i = 0; i < count; i++) memcpy(r + (size_t)i * sl, s, sl);
    r[sl * (size_t)count] = '\0';
    return r;
}

/* نص_تقسيم(ن: نص, فاصل: نص) -> مؤشر
 * Returns a ShahinArray* of char* pieces (element_size == sizeof(void*)), the
 * layout `شاهين` array builtins already use, so مؤشر_احصل/مؤشر_إلى_عدد and the
 * ordinary indexing paths can read it. "a,,b" splits into ["a","","b"] — an
 * empty source yields one empty piece, and an empty separator is not a split
 * rule so it returns the whole string as the single piece. */
void* shahin_str_split(void* str, void* sep) {
    const char* s = (const char*)str;
    const char* d = (const char*)sep;
    if (s == NULL) s = "";
    size_t dl = d ? strlen(d) : 0;
    int64_t n = 1;
    if (dl > 0) {
        for (const char* p = strstr(s, d); p; p = strstr(p + dl, d)) n++;
    }
    void* arr = shahin_array_new_typed(n, (int64_t)sizeof(void*));
    if (arr == NULL) return NULL;
    ShahinArray* a = (ShahinArray*)arr;
    if (dl == 0) {
        *(void**)(a->data) = shahin_strdup(s);
        return arr;
    }
    int64_t i = 0;
    const char* p = s;
    for (;;) {
        const char* hit = strstr(p, d);
        if (hit == NULL) {
            *(void**)(a->data + (size_t)i * sizeof(void*)) = shahin_strdup(p);
            break;
        }
        size_t piece = (size_t)(hit - p);
        char* out = (char*)malloc(piece + 1);
        if (out) { memcpy(out, p, piece); out[piece] = '\0'; }
        *(void**)(a->data + (size_t)i * sizeof(void*)) = out;
        i++;
        p = hit + dl;
    }
    return arr;
}

/* نص_فاصل_إلى_أرقام(ن: نص, فاصل: نص) -> مؤشر
 * The same split, but each piece is parsed as an int64 stored straight into the
 * pointer slot — the representation `مؤشر_إلى_عدد` already reads. A piece that
 * does not parse becomes 0, matching `نص_إلى_عدد`. */
void* shahin_str_split_numbers(void* str, void* sep) {
    void* parts = shahin_str_split(str, sep);
    if (parts == NULL) return NULL;
    ShahinArray* a = (ShahinArray*)parts;
    for (int64_t i = 0; i < a->length; i++) {
        char** slot = (char**)(a->data + (size_t)i * sizeof(void*));
        int64_t v = shahin_string_to_number(*slot);
        free(*slot);
        *slot = (void*)(intptr_t)v;
    }
    return parts;
}

/* عشري_إلى_نص(قيمة: عشري) -> نص
 * "%.15g" — 15 significant digits, trailing zeros and the point dropped, so
 * 0.1+0.2 prints "0.3" instead of "0.30000000000000004" while a value that
 * needs the precision still gets it. Whether an integral عشري should print
 * "3" or "3.0" is a language choice; the one-line alternative is recorded as an
 * owner decision in the handover rather than guessed at here. */
char* shahin_double_to_text(double value) {
    char* r = (char*)malloc(40);
    if (r == NULL) return NULL;
    snprintf(r, 40, "%.15g", value);
    return r;
}

/* ASCII-only case mapping. العربية has no letter case, and the prelude header
 * calls this library "ANSI/UTF-8", so full Unicode case tables (and the
 * Turkish-I problem) are deliberately out of scope; bytes outside ASCII pass
 * through untouched, which keeps UTF-8 sequences intact. */
char* shahin_str_upper(void* str) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    size_t n = strlen(s);
    char* r = (char*)malloc(n + 1);
    if (r == NULL) return NULL;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        r[i] = (c >= 'a' && c <= 'z') ? (char)(c - 32) : (char)c;
    }
    r[n] = '\0';
    return r;
}

char* shahin_str_lower(void* str) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    size_t n = strlen(s);
    char* r = (char*)malloc(n + 1);
    if (r == NULL) return NULL;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        r[i] = (c >= 'A' && c <= 'Z') ? (char)(c + 32) : (char)c;
    }
    r[n] = '\0';
    return r;
}

/* نص_عكس_حالة(ن: نص) -> نص */
char* shahin_str_swap_case(void* str) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    size_t n = strlen(s);
    char* r = (char*)malloc(n + 1);
    if (r == NULL) return NULL;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c >= 'a' && c <= 'z') r[i] = (char)(c - 32);
        else if (c >= 'A' && c <= 'Z') r[i] = (char)(c + 32);
        else r[i] = (char)c;
    }
    r[n] = '\0';
    return r;
}

/* مسح وتنظيف — نص_قص_بادئ / نص_قص_نهاية / نص_قص.
 * The section header in `نصوص.sha` ("cleaning") plus the single_argument
 * signature settle what these are: trim, not truncate. Whitespace is the C
 * space set (space, tab, newline, CR, VT, FF); byte-safe because no UTF-8
 * continuation byte can be ASCII whitespace. */
static int shahin_is_space(unsigned char c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

char* shahin_str_trim_left(void* str) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    while (*s && shahin_is_space((unsigned char)*s)) s++;
    return shahin_strdup(s);
}

char* shahin_str_trim_right(void* str) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    size_t n = strlen(s);
    while (n > 0 && shahin_is_space((unsigned char)s[n - 1])) n--;
    char* r = (char*)malloc(n + 1);
    if (r == NULL) return NULL;
    memcpy(r, s, n);
    r[n] = '\0';
    return r;
}

char* shahin_str_trim(void* str) {
    const char* s = (const char*)str;
    if (s == NULL) s = "";
    while (*s && shahin_is_space((unsigned char)*s)) s++;
    size_t n = strlen(s);
    while (n > 0 && shahin_is_space((unsigned char)s[n - 1])) n--;
    char* r = (char*)malloc(n + 1);
    if (r == NULL) return NULL;
    memcpy(r, s, n);
    r[n] = '\0';
    return r;
}

/* ============================================================
 * نظام — pointer intrinsics.
 * مؤشر is void* in the IR, so these are the FFI primitives the declarations
 * describe. `تخصير_عنوان(م: مؤشر) -> مؤشر` is NOT implemented: allocating from
 * a pointer argument has no defined size or type here, and inventing one would
 * be a language decision, recorded in the handover.
 * ============================================================ */

/* مؤشر_من(قيمة: عدد) -> مؤشر */
void* shahin_ptr_from_number(int64_t value) { return (void*)(intptr_t)value; }

/* مؤشر_إلى_عدد(م: مؤشر) -> عدد */
int64_t shahin_ptr_to_number(void* p) { return (int64_t)(intptr_t)p; }

/* لا_شيء() -> مؤشر — the null address. The E20024/E30010 gate for this name is
 * a front-end collision (`لا_شيء` is also registered as the `اختياري`
 * constructor), not a missing runtime; see the reachability doc §4. */
void* shahin_null_pointer(void) { return NULL; }

/* مؤشر_احصل(م: مؤشر) -> عدد — reads the int64 at the address. NULL reads 0
 * instead of faulting, matching how every other helper here treats null. */
int64_t shahin_ptr_read(void* p) {
    if (p == NULL) return 0;
    return *(int64_t*)p;
}

/* مؤشر_عين(م: مؤشر, قيمة: عدد) */
void shahin_ptr_write(void* p, int64_t value) {
    if (p == NULL) return;
    *(int64_t*)p = value;
}

/* ============================================================
 * SH-RUNTIME-SLICE-6 — مصفوفة (array verbs) + قاموس listings.
 *
 * `مصفوفة.sha` declares 12 externs; seven have neither a lowering row nor a C
 * symbol (`مصفوفة.sha:17-35`). The five that exist today — جديدة/احصل/عين/طول/
 * حرر — all work on the legacy void*-slot layout (`shahin_array_get` reads
 * `*(void**)slot` and refuses any other element size), so these new verbs keep
 * that one representation: a number array is eight-byte slots holding the
 * int64 value itself, which is what `مؤشر_إلى_عدد` also reads.
 *
 * Nothing here frees an element. `shahin_array_drop_elements` says why: "element
 * ownership is type-specific and cannot be inferred from raw bytes" — so
 * `مصفوفة_أزل` moves bytes and lets the compiler-generated typed drop destroy
 * what left the array. Same rule the existing removal path already follows.
 * ============================================================ */

/* Slots must be eight bytes for these verbs: numbers live in the slot, and a
 * pointer slot holds a box this layer must not reinterpret. Returns 0 and
 * prints one diagnostic otherwise. */
static int shahin_array_slots_ok(void* array, const char* who) {
    if (array == NULL) {
        fprintf(stderr, "Error: %s on a null array\n", who);
        return 0;
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_is_well_formed(arr)) {
        fprintf(stderr, "Error: %s on an invalid array descriptor\n", who);
        return 0;
    }
    if (arr->element_size != (int64_t)sizeof(void*)) {
        fprintf(stderr, "Error: %s needs eight-byte slots, this array has %lld\n",
                who, (long long)arr->element_size);
        return 0;
    }
    return 1;
}

/* Ensure the buffer holds `min_capacity` slots, growing it when needed.
 * Zeroes the fresh tail so a grown slot is never an uninitialised address. */
static int shahin_array_reserve(ShahinArray* arr, int64_t min_capacity) {
    if (min_capacity <= arr->capacity) return 1;
    size_t bytes;
    if (!shahin_array_buffer_size(min_capacity, arr->element_size, &bytes)) return 0;
    uint8_t* fresh = (uint8_t*)malloc(bytes);
    if (fresh == NULL) return 0;
    if (arr->length > 0) {
        memcpy(fresh, arr->data, (size_t)arr->length * (size_t)arr->element_size);
    }
    memset(fresh + (size_t)arr->length * (size_t)arr->element_size, 0,
           bytes - (size_t)arr->length * (size_t)arr->element_size);
    if (arr->data) { untrack_allocation(arr->data); free(arr->data); }
    arr->data = fresh;
    arr->capacity = min_capacity;
    track_allocation(fresh, bytes);
    return 1;
}

/* مصفوفة_كبر(م: مصفوفة, طول_جديد: عدد)
 * The declaration says توسيع — widening — so this never destroys elements: a
 * request at or below the current length is ignored, and above it the array
 * grows to that length with zeroed new slots. Shrinking is not in the word and
 * would silently drop data, so it is left out rather than guessed. */
void shahin_array_grow(void* array, int64_t new_length) {
    if (array == NULL) {
        fprintf(stderr, "Error: مصفوفة_كبر on a null array\n");
        return;
    }
    ShahinArray* arr = (ShahinArray*)array;
    if (!shahin_array_is_well_formed(arr)) {
        fprintf(stderr, "Error: مصفوفة_كبر on an invalid array descriptor\n");
        return;
    }
    if (new_length < 0) {
        fprintf(stderr, "Error: مصفوفة_كبر length must be non-negative\n");
        return;
    }
    if (new_length <= arr->length) return;
    size_t old_bytes;
    size_t new_bytes;
    if (!shahin_array_buffer_size(arr->length, arr->element_size, &old_bytes) ||
        !shahin_array_buffer_size(new_length, arr->element_size, &new_bytes)) {
        fprintf(stderr, "Error: invalid array length for growth to %lld\n",
                (long long)new_length);
        return;
    }
    if (!shahin_array_reserve(arr, new_length)) {
        fprintf(stderr, "Error: could not grow the array to %lld slots\n", (long long)new_length);
        return;
    }
    memset(arr->data + old_bytes, 0, new_bytes - old_bytes);
    arr->length = new_length;
}

/* مصفوفة_أزل(م: مصفوفة, مؤشر: عدد) — shift the tail left, length--. */
void shahin_array_remove_at(void* array, int64_t index) {
    if (!shahin_array_slots_ok(array, "مصفوفة_أزل")) return;
    ShahinArray* arr = (ShahinArray*)array;
    if (index < 0 || index >= arr->length) {
        fprintf(stderr, "Error: مصفوفة_أزل index %lld out of bounds (length %lld)\n",
                (long long)index, (long long)arr->length);
        return;
    }
    size_t es = (size_t)arr->element_size;
    memmove(arr->data + (size_t)index * es, arr->data + (size_t)(index + 1) * es,
            (size_t)(arr->length - index - 1) * es);
    arr->length--;
    memset(arr->data + (size_t)arr->length * es, 0, es);
}

/* مصفوفة_أدرج(م: مصفوفة, مؤشر: عدد, قيمة: عدد) — the value is an عدد, so it is
 * stored in the slot the same way `مصفوفة_عين` stores one. index == length
 * appends; anything beyond is out of bounds rather than a silent append. */
int64_t shahin_array_insert_at(void* array, int64_t index, int64_t value) {
    if (!shahin_array_slots_ok(array, "مصفوفة_أدرج")) return 0;
    ShahinArray* arr = (ShahinArray*)array;
    if (index < 0 || index > arr->length) {
        fprintf(stderr, "Error: مصفوفة_أدرج index %lld out of bounds (length %lld)\n",
                (long long)index, (long long)arr->length);
        return 0;
    }
    if (arr->length == INT64_MAX) {
        fprintf(stderr, "Error: array length overflow\n");
        return 0;
    }
    /* Grow only when the buffer is actually full, and only by doubling —
     * reserving `capacity*2` unconditionally would walk the size into the
     * int64 ceiling (and then into negative) on any long run of inserts. */
    if (arr->length == arr->capacity) {
        int64_t want = arr->capacity > 0 ? arr->capacity * 2 : 4;
        if (want <= arr->capacity || !shahin_array_reserve(arr, want)) {
            fprintf(stderr, "Error: مصفوفة_أدرج could not reserve space\n");
            return 0;
        }
    }
    size_t es = (size_t)arr->element_size;
    memmove(arr->data + (size_t)(index + 1) * es, arr->data + (size_t)index * es,
            (size_t)(arr->length - index) * es);
    *(int64_t*)(arr->data + (size_t)index * es) = value;
    arr->length++;
    return 1;
}

/* مصفوفة_عكس(م: مصفوفة) — reverse in place. */
void shahin_array_reverse(void* array) {
    if (!shahin_array_slots_ok(array, "مصفوفة_عكس")) return;
    ShahinArray* arr = (ShahinArray*)array;
    size_t es = (size_t)arr->element_size;
    int64_t i = 0, j = arr->length - 1;
    while (i < j) {
        uint8_t* a = arr->data + (size_t)i * es;
        uint8_t* b = arr->data + (size_t)j * es;
        for (size_t k = 0; k < es; k++) { uint8_t t = a[k]; a[k] = b[k]; b[k] = t; }
        i++; j--;
    }
}

/* مصفوفة_دور(م: مصفوفة) — rotate by one: the first element goes to the end.
 * One step is the only reading the declaration allows; a distance would need a
 * parameter, and the alternative (rotate by half) is not what "دوران" means. */
void shahin_array_rotate_left(void* array) {
    if (!shahin_array_slots_ok(array, "مصفوفة_دور")) return;
    ShahinArray* arr = (ShahinArray*)array;
    if (arr->length < 2) return;
    size_t es = (size_t)arr->element_size;
    uint8_t* head = (uint8_t*)malloc(es);
    if (head == NULL) return;
    memcpy(head, arr->data, es);
    memmove(arr->data, arr->data + es, (size_t)(arr->length - 1) * es);
    memcpy(arr->data + (size_t)(arr->length - 1) * es, head, es);
    free(head);
}

/* مصفوفة_رتب(م: مصفوفة, تنازلي: عدد) — sort the slot values as int64.
 * qsort is not stable; the declaration promises no stability, and these are
 * numbers, so equal values are indistinguishable anyway. */
static int shahin_cmp_i64_asc(const void* x, const void* y) {
    int64_t a = *(const int64_t*)x, b = *(const int64_t*)y;
    return (a > b) - (a < b);
}
static int shahin_cmp_i64_desc(const void* x, const void* y) {
    return -shahin_cmp_i64_asc(x, y);
}
static int shahin_sort_dir = 0;   /* 0 = ascending, nonzero = descending */
static int shahin_cmp_slot(const void* x, const void* y) {
    return shahin_sort_dir ? shahin_cmp_i64_desc(x, y) : shahin_cmp_i64_asc(x, y);
}

void shahin_array_sort(void* array, int64_t descending) {
    if (!shahin_array_slots_ok(array, "مصفوفة_رتب")) return;
    ShahinArray* arr = (ShahinArray*)array;
    if (arr->length < 2) return;
    /* qsort needs the direction at compare time and the C ABI here carries it
     * as an argument, so it travels through this file-static — the sort is not
     * reentrant, which a single-threaded language runtime does not need. */
    shahin_sort_dir = descending != 0 ? 1 : 0;
    qsort(arr->data, (size_t)arr->length, (size_t)arr->element_size, shahin_cmp_slot);
    shahin_sort_dir = 0;
}

/* مصفوفة_ابحث(م: مصفوفة, قيمة: عدد) -> عدد — first index holding the value, -1. */
int64_t shahin_array_index_of(void* array, int64_t value) {
    if (array == NULL) return -1;
    if (!shahin_array_is_well_formed((ShahinArray*)array)) return -1;
    ShahinArray* arr = (ShahinArray*)array;
    if (arr->element_size != (int64_t)sizeof(void*)) return -1;
    size_t es = (size_t)arr->element_size;
    for (int64_t i = 0; i < arr->length; i++) {
        if (*(int64_t*)(arr->data + (size_t)i * es) == value) return i;
    }
    return -1;
}

/* ============================================================
 * قاموس_مفاتيح / قاموس_قيم — the two listings the dictionary lacks.
 * `shahin_dict_add` prepends, so the array comes out in REVERSE insertion
 * order; promising insertion order would need a tail pointer in the dict,
 * which is a change to that structure and is recorded as an owner decision.
 * ============================================================ */

void* shahin_dict_keys(void* dict) {
    shahin_dict_t* d = (shahin_dict_t*)dict;
    if (d == NULL) return NULL;
    void* arr = shahin_array_new_typed(d->count, (int64_t)sizeof(void*));
    if (arr == NULL) return NULL;
    ShahinArray* a = (ShahinArray*)arr;
    int64_t i = 0;
    for (dict_entry_t* e = d->entries; e && i < d->count; e = e->next, i++)
        *(void**)(a->data + (size_t)i * sizeof(void*)) = e->key;   /* borrowed, not owned */
    return arr;
}

void* shahin_dict_values(void* dict) {
    shahin_dict_t* d = (shahin_dict_t*)dict;
    if (d == NULL) return NULL;
    void* arr = shahin_array_new_typed(d->count, (int64_t)sizeof(void*));
    if (arr == NULL) return NULL;
    ShahinArray* a = (ShahinArray*)arr;
    int64_t i = 0;
    for (dict_entry_t* e = d->entries; e && i < d->count; e = e->next, i++)
        *(void**)(a->data + (size_t)i * sizeof(void*)) = e->value; /* borrowed, not owned */
    return arr;
}

/* ============================================================
 * P2/S2: نص_يوافق — UTF-8 codepoint-aware glob matching.
 * Supports `*` (0+ codepoints) and `?` (1 codepoint).
 * Uses the iterative two-pointer algorithm: O(N*M) worst-case,
 * zero recursion, immune to catastrophic backtracking.
 * ============================================================ */
static size_t shahin_utf8_char_len(unsigned char b) {
    if (b < 0x80) return 1;
    if ((b & 0xE0) == 0xC0) return 2;
    if ((b & 0xF0) == 0xE0) return 3;
    if ((b & 0xF8) == 0xF0) return 4;
    return 1;
}

static size_t shahin_utf8_step(const char* s, size_t pos, size_t len) {
    if (pos >= len) return len;
    size_t step = shahin_utf8_char_len((unsigned char)s[pos]);
    return (pos + step <= len) ? (pos + step) : len;
}

int64_t shahin_str_match(void* str, void* pattern) {
    const char* s = str ? (const char*)str : "";
    const char* p = pattern ? (const char*)pattern : "";
    size_t slen = strlen(s), plen = strlen(p);
    size_t si = 0, pi = 0;
    size_t star_pi = SIZE_MAX, star_si = 0;

    while (si < slen) {
        if (pi < plen && p[pi] == '*') {
            star_pi = pi;
            star_si = si;
            pi++;
        } else if (pi < plen && p[pi] == '?') {
            si = shahin_utf8_step(s, si, slen);
            pi++;
        } else if (pi < plen) {
            size_t s_next = shahin_utf8_step(s, si, slen);
            size_t p_next = shahin_utf8_step(p, pi, plen);
            if ((s_next - si) == (p_next - pi) && memcmp(s + si, p + pi, s_next - si) == 0) {
                si = s_next;
                pi = p_next;
            } else if (star_pi != SIZE_MAX) {
                pi = star_pi + 1;
                star_si = shahin_utf8_step(s, star_si, slen);
                si = star_si;
            } else {
                return 0;
            }
        } else if (star_pi != SIZE_MAX) {
            pi = star_pi + 1;
            star_si = shahin_utf8_step(s, star_si, slen);
            si = star_si;
        } else {
            return 0;
        }
    }
    while (pi < plen && p[pi] == '*') pi++;
    return (pi == plen) ? 1 : 0;
}

/* ============================================================
 * P2/S3: OS, Environment Variables, and CLI Arguments (UTF-8).
 * ============================================================ */
#ifdef _WIN32
static char* shahin_wide_to_utf8_alloc(const wchar_t* ws) {
    if (ws == NULL) return shahin_strdup("");
    int u8 = WideCharToMultiByte(CP_UTF8, 0, ws, -1, NULL, 0, NULL, NULL);
    if (u8 <= 0) return shahin_strdup("");
    char* out = (char*)shahin_malloc((int64_t)u8);
    if (out == NULL) return shahin_strdup("");
    if (WideCharToMultiByte(CP_UTF8, 0, ws, -1, out, u8, NULL, NULL) <= 0) {
        shahin_free(out);
        return shahin_strdup("");
    }
    return out;
}
#endif

char* shahin_os_name(void) {
#if defined(_WIN32)
    return shahin_strdup("Windows");
#elif defined(__APPLE__)
    return shahin_strdup("macOS");
#elif defined(__linux__)
    return shahin_strdup("Linux");
#else
    return shahin_strdup("Unknown");
#endif
}

int64_t shahin_argc(void) {
#ifdef _WIN32
    int argc = 0;
    LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    if (argv == NULL) return 0;
    LocalFree(argv);
    return (int64_t)argc;
#else
    /* POSIX: read /proc/self/cmdline (Linux) which is NUL-separated.
       Note: proc files report size 0, so read in a loop until EOF. */
    FILE* f = fopen("/proc/self/cmdline", "rb");
    if (!f) return 0;
    int64_t count = 0;
    int prev_nul = 1;
    int c;
    while ((c = fgetc(f)) != EOF) {
        if (c == 0) {
            if (!prev_nul) count++;
            prev_nul = 1;
        } else {
            prev_nul = 0;
        }
    }
    if (!prev_nul) count++;
    fclose(f);
    if (count == 0) {
        /* Fallback: use argc from a global? Use argv-based count via sysconf? 
           On non-Linux POSIX, fall back to 1. */
        return 1;
    }
    return count;
#endif
}

char* shahin_argv(int64_t index) {
#ifdef _WIN32
    if (index < 0) return shahin_strdup("");
    int argc = 0;
    LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    if (argv == NULL) return shahin_strdup("");
    char* out = (index < (int64_t)argc) ? shahin_wide_to_utf8_alloc(argv[index]) : shahin_strdup("");
    LocalFree(argv);
    return out;
#else
    if (index < 0) return shahin_strdup("");
    FILE* f = fopen("/proc/self/cmdline", "rb");
    if (!f) return shahin_strdup("");
    /* Read entire file in a loop (proc files report size 0). */
    size_t cap = 4096;
    size_t rd = 0;
    char* buf = (char*)malloc(cap);
    if (!buf) { fclose(f); return shahin_strdup(""); }
    size_t n;
    while ((n = fread(buf + rd, 1, cap - rd, f)) > 0) {
        rd += n;
        if (rd == cap) {
            cap *= 2;
            char* nb = (char*)realloc(buf, cap);
            if (!nb) { free(buf); fclose(f); return shahin_strdup(""); }
            buf = nb;
        }
    }
    fclose(f);
    /* ensure null terminator */
    if (rd + 1 > cap) { cap = rd + 1; buf = (char*)realloc(buf, cap); }
    buf[rd] = 0;
    /* Count args and find the requested one. */
    int64_t cur = 0;
    char* p = buf;
    char* end = buf + rd;
    char* found = NULL;
    size_t found_len = 0;
    /* We need to handle trailing empties: iterate NUL-separated tokens. */
    char* tok_start = buf;
    /* Walk through buffer splitting on NUL. */
    size_t i = 0;
    /* Build list of token pointers. */
    /* Use a simple approach: scan. */
    /* First, count tokens. */
    /* We'll just find the index-th non-empty? Windows includes all. Keep empties consistent with split. */
    /* Simpler: split strictly on NUL. */
    int64_t idx = 0;
    char* s = buf;
    while (s < end) {
        char* nul = memchr(s, 0, end - s);
        size_t len = nul ? (size_t)(nul - s) : (size_t)(end - s);
        if (idx == index) {
            found = s;
            found_len = len;
            break;
        }
        idx++;
        if (nul) s = nul + 1; else break;
        /* skip consecutive NULs? Windows CommandLineToArgvW skips; but /proc has single NULs. */
        if (s >= end) break;
    }
    char* out = (char*)shahin_malloc(found_len + 1);
    if (out != NULL) {
        if (found_len > 0 && found != NULL) memcpy(out, found, found_len);
        out[found_len] = 0;
    } else {
        out = shahin_strdup("");
    }
    free(buf);
    return out;
#endif
}

char* shahin_env_get(void* name) {
    if (name == NULL || ((const char*)name)[0] == '\0') return shahin_strdup("");
    const char* key = (const char*)name;
#ifdef _WIN32
    wchar_t* wkey = shahin_utf8_to_wide(key);
    if (wkey == NULL) return shahin_strdup("");
    DWORD needed = GetEnvironmentVariableW(wkey, NULL, 0);
    if (needed == 0) {
        free(wkey);
        return shahin_strdup("");
    }
    wchar_t* wval = (wchar_t*)malloc((size_t)needed * sizeof(wchar_t));
    if (wval == NULL) {
        free(wkey);
        return shahin_strdup("");
    }
    DWORD got = GetEnvironmentVariableW(wkey, wval, needed);
    free(wkey);
    char* out = (got > 0 && got < needed) ? shahin_wide_to_utf8_alloc(wval) : shahin_strdup("");
    free(wval);
    return out;
#else
    const char* val = getenv(key);
    return shahin_strdup(val ? val : "");
#endif
}

int64_t shahin_env_set(void* name, void* value) {
    if (name == NULL || ((const char*)name)[0] == '\0') return -1;
    const char* key = (const char*)name;
    const char* val = value ? (const char*)value : "";
#ifdef _WIN32
    wchar_t* wkey = shahin_utf8_to_wide(key);
    wchar_t* wval = shahin_utf8_to_wide(val);
    if (wkey == NULL || wval == NULL) {
        free(wkey);
        free(wval);
        return -1;
    }
    BOOL ok = SetEnvironmentVariableW(wkey, wval);
    free(wkey);
    free(wval);
    return ok ? 0 : -1;
#else
    return setenv(key, val, 1) == 0 ? 0 : -1;
#endif
}

int64_t shahin_env_remove(void* name) {
    if (name == NULL || ((const char*)name)[0] == '\0') return -1;
    const char* key = (const char*)name;
#ifdef _WIN32
    wchar_t* wkey = shahin_utf8_to_wide(key);
    if (wkey == NULL) return -1;
    BOOL ok = SetEnvironmentVariableW(wkey, NULL);
    free(wkey);
    return ok ? 0 : -1;
#else
    return unsetenv(key) == 0 ? 0 : -1;
#endif
}

/* ============================================================
 * P2/S4: Compact UTF-8 JSON Runtime (جيسون.sha)
 * Bounded recursion depth (64) and safe dynamic buffers.
 * Types: 0=null, 1=bool, 2=number(i64/double), 3=string, 4=array, 5=object.
 * ============================================================ */
#define SHAHIN_JSON_MAX_DEPTH 64

typedef enum {
    SHAHIN_JSON_NULL = 0,
    SHAHIN_JSON_BOOL = 1,
    SHAHIN_JSON_NUMBER = 2,
    SHAHIN_JSON_STRING = 3,
    SHAHIN_JSON_ARRAY = 4,
    SHAHIN_JSON_OBJECT = 5
} ShahinJsonKind;

typedef struct ShahinJsonNode ShahinJsonNode;

typedef struct ShahinJsonEntry {
    char* key;
    ShahinJsonNode* value;
    struct ShahinJsonEntry* next;
} ShahinJsonEntry;

struct ShahinJsonNode {
    ShahinJsonKind kind;
    int64_t int_val;
    double float_val;
    int is_float;
    char* str_val;
    ShahinJsonNode** items;
    int64_t len;
    int64_t cap;
    ShahinJsonEntry* entries;
};

static ShahinJsonNode* shahin_json_alloc(ShahinJsonKind kind) {
    ShahinJsonNode* n = (ShahinJsonNode*)calloc(1, sizeof(ShahinJsonNode));
    if (n) n->kind = kind;
    return n;
}

void* shahin_json_null(void) { return shahin_json_alloc(SHAHIN_JSON_NULL); }

void* shahin_json_bool(int64_t val) {
    ShahinJsonNode* n = shahin_json_alloc(SHAHIN_JSON_BOOL);
    if (n) n->int_val = val ? 1 : 0;
    return n;
}

void* shahin_json_number(int64_t val) {
    ShahinJsonNode* n = shahin_json_alloc(SHAHIN_JSON_NUMBER);
    if (n) { n->int_val = val; n->float_val = (double)val; n->is_float = 0; }
    return n;
}

void* shahin_json_double(double val) {
    ShahinJsonNode* n = shahin_json_alloc(SHAHIN_JSON_NUMBER);
    if (n) {
        n->float_val = val;
        n->is_float = 1;
        if (val >= -9223372036854775808.0 && val < 9223372036854775808.0) {
            n->int_val = (int64_t)val;
        }
    }
    return n;
}

void* shahin_json_string(void* val) {
    ShahinJsonNode* n = shahin_json_alloc(SHAHIN_JSON_STRING);
    if (n) n->str_val = shahin_strdup(val ? (const char*)val : "");
    return n;
}

void* shahin_json_array_new(void) { return shahin_json_alloc(SHAHIN_JSON_ARRAY); }

void shahin_json_array_push(void* arr, void* val) {
    ShahinJsonNode* a = (ShahinJsonNode*)arr;
    ShahinJsonNode* v = (ShahinJsonNode*)val;
    if (!a || a->kind != SHAHIN_JSON_ARRAY || !v) return;
    if (a->len == a->cap) {
        int64_t next = a->cap > 0 ? a->cap * 2 : 8;
        ShahinJsonNode** grown = (ShahinJsonNode**)realloc(a->items, (size_t)next * sizeof(ShahinJsonNode*));
        if (!grown) return;
        a->items = grown;
        a->cap = next;
    }
    a->items[a->len++] = v;
}

int64_t shahin_json_array_len(void* arr) {
    ShahinJsonNode* a = (ShahinJsonNode*)arr;
    return (a && a->kind == SHAHIN_JSON_ARRAY) ? a->len : 0;
}

void* shahin_json_array_get(void* arr, int64_t index) {
    ShahinJsonNode* a = (ShahinJsonNode*)arr;
    if (!a || a->kind != SHAHIN_JSON_ARRAY || index < 0 || index >= a->len) return NULL;
    return a->items[index];
}

void* shahin_json_object_new(void) { return shahin_json_alloc(SHAHIN_JSON_OBJECT); }

void shahin_json_free(void* node) {
    ShahinJsonNode* n = (ShahinJsonNode*)node;
    if (!n) return;
    if (n->kind == SHAHIN_JSON_STRING) {
        free(n->str_val);
    } else if (n->kind == SHAHIN_JSON_ARRAY) {
        for (int64_t i = 0; i < n->len; i++) shahin_json_free(n->items[i]);
        free(n->items);
    } else if (n->kind == SHAHIN_JSON_OBJECT) {
        ShahinJsonEntry* e = n->entries;
        while (e) {
            ShahinJsonEntry* next = e->next;
            free(e->key);
            shahin_json_free(e->value);
            free(e);
            e = next;
        }
    }
    free(n);
}

void shahin_json_object_set(void* obj, void* key, void* val) {
    ShahinJsonNode* o = (ShahinJsonNode*)obj;
    ShahinJsonNode* v = (ShahinJsonNode*)val;
    if (!o || o->kind != SHAHIN_JSON_OBJECT || !key || !v) return;
    const char* k = (const char*)key;
    for (ShahinJsonEntry* e = o->entries; e; e = e->next) {
        if (strcmp(e->key, k) == 0) {
            shahin_json_free(e->value);
            e->value = v;
            return;
        }
    }
    ShahinJsonEntry* e = (ShahinJsonEntry*)malloc(sizeof(ShahinJsonEntry));
    if (!e) return;
    e->key = shahin_strdup(k);
    e->value = v;
    e->next = NULL;
    if (!o->entries) {
        o->entries = e;
    } else {
        ShahinJsonEntry* tail = o->entries;
        while (tail->next) tail = tail->next;
        tail->next = e;
    }
    o->len++;
}

void* shahin_json_object_get(void* obj, void* key) {
    ShahinJsonNode* o = (ShahinJsonNode*)obj;
    if (!o || o->kind != SHAHIN_JSON_OBJECT || !key) return NULL;
    const char* k = (const char*)key;
    for (ShahinJsonEntry* e = o->entries; e; e = e->next) {
        if (strcmp(e->key, k) == 0) return e->value;
    }
    return NULL;
}

int64_t shahin_json_object_has(void* obj, void* key) {
    return shahin_json_object_get(obj, key) != NULL ? 1 : 0;
}

int64_t shahin_json_get_type(void* node) {
    ShahinJsonNode* n = (ShahinJsonNode*)node;
    return n ? (int64_t)n->kind : 0;
}

int64_t shahin_json_is_integer(void* node) {
    ShahinJsonNode* n = (ShahinJsonNode*)node;
    return n && n->kind == SHAHIN_JSON_NUMBER && !n->is_float ? 1 : 0;
}

int64_t shahin_json_get_number(void* node) {
    ShahinJsonNode* n = (ShahinJsonNode*)node;
    if (!n) return 0;
    if (n->kind == SHAHIN_JSON_NUMBER) return n->int_val;
    return 0;
}

char* shahin_json_get_string(void* node) {
    ShahinJsonNode* n = (ShahinJsonNode*)node;
    if (!n || n->kind != SHAHIN_JSON_STRING || !n->str_val) return shahin_strdup("");
    return shahin_strdup(n->str_val);
}

typedef struct {
    char* data;
    size_t len;
    size_t cap;
    int failed;
} ShahinJsonBuf;

static void jbuf_ensure(ShahinJsonBuf* b, size_t extra) {
    if (b->failed) return;
    if (b->len + extra + 1 <= b->cap) return;
    size_t next = b->cap > 0 ? b->cap * 2 : 128;
    while (next < b->len + extra + 1) next *= 2;
    if (next > (size_t)MAX_STRING_LENGTH) { b->failed = 1; return; }
    char* grown = (char*)realloc(b->data, next);
    if (!grown) { b->failed = 1; return; }
    b->data = grown;
    b->cap = next;
}

static void jbuf_append_mem(ShahinJsonBuf* b, const char* s, size_t n) {
    jbuf_ensure(b, n);
    if (b->failed) return;
    memcpy(b->data + b->len, s, n);
    b->len += n;
    b->data[b->len] = '\0';
}

static void jbuf_append_char(ShahinJsonBuf* b, char c) { jbuf_append_mem(b, &c, 1); }

static void jbuf_append_json_str(ShahinJsonBuf* b, const char* s) {
    jbuf_append_char(b, '"');
    for (const unsigned char* p = (const unsigned char*)(s ? s : ""); *p; p++) {
        switch (*p) {
            case '"':  jbuf_append_mem(b, "\\\"", 2); break;
            case '\\': jbuf_append_mem(b, "\\\\", 2); break;
            case '\b': jbuf_append_mem(b, "\\b", 2); break;
            case '\f': jbuf_append_mem(b, "\\f", 2); break;
            case '\n': jbuf_append_mem(b, "\\n", 2); break;
            case '\r': jbuf_append_mem(b, "\\r", 2); break;
            case '\t': jbuf_append_mem(b, "\\t", 2); break;
            default:
                if (*p < 0x20) {
                    char esc[7];
                    snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)*p);
                    jbuf_append_mem(b, esc, 6);
                } else {
                    jbuf_append_char(b, (char)*p);
                }
                break;
        }
    }
    jbuf_append_char(b, '"');
}

static void json_write_node(ShahinJsonBuf* b, const ShahinJsonNode* n, int depth) {
    if (b->failed || depth > SHAHIN_JSON_MAX_DEPTH) { b->failed = 1; return; }
    if (!n || n->kind == SHAHIN_JSON_NULL) {
        jbuf_append_mem(b, "null", 4);
    } else if (n->kind == SHAHIN_JSON_BOOL) {
        if (n->int_val) jbuf_append_mem(b, "true", 4);
        else jbuf_append_mem(b, "false", 5);
    } else if (n->kind == SHAHIN_JSON_NUMBER) {
        char tmp[64];
        if (n->is_float) {
            if (!isfinite(n->float_val)) { b->failed = 1; return; }
            snprintf(tmp, sizeof(tmp), "%.15g", n->float_val);
        } else {
            snprintf(tmp, sizeof(tmp), "%lld", (long long)n->int_val);
        }
        jbuf_append_mem(b, tmp, strlen(tmp));
    } else if (n->kind == SHAHIN_JSON_STRING) {
        jbuf_append_json_str(b, n->str_val);
    } else if (n->kind == SHAHIN_JSON_ARRAY) {
        jbuf_append_char(b, '[');
        for (int64_t i = 0; i < n->len; i++) {
            if (i > 0) jbuf_append_char(b, ',');
            json_write_node(b, n->items[i], depth + 1);
        }
        jbuf_append_char(b, ']');
    } else if (n->kind == SHAHIN_JSON_OBJECT) {
        jbuf_append_char(b, '{');
        int first = 1;
        for (const ShahinJsonEntry* e = n->entries; e; e = e->next) {
            if (!first) jbuf_append_char(b, ',');
            first = 0;
            jbuf_append_json_str(b, e->key);
            jbuf_append_char(b, ':');
            json_write_node(b, e->value, depth + 1);
        }
        jbuf_append_char(b, '}');
    }
}

char* shahin_json_stringify(void* node) {
    ShahinJsonBuf b = {NULL, 0, 0, 0};
    jbuf_ensure(&b, 16);
    json_write_node(&b, (const ShahinJsonNode*)node, 0);
    if (b.failed || !b.data) {
        free(b.data);
        return shahin_strdup("null");
    }
    return b.data;
}

static void json_skip_ws(const char** p) {
    while (**p == ' ' || **p == '\t' || **p == '\n' || **p == '\r') (*p)++;
}

static int json_hex_val(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static int json_parse_hex4(const char** p, uint32_t* out) {
    uint32_t v = 0;
    for (int i = 0; i < 4; i++) {
        int d = json_hex_val((*p)[i]);
        if (d < 0) return 0;
        v = (v << 4) | (uint32_t)d;
    }
    *p += 4;
    *out = v;
    return 1;
}

static void jbuf_append_utf8(ShahinJsonBuf* b, uint32_t cp) {
    char tmp[4];
    if (cp <= 0x7F) {
        tmp[0] = (char)cp;
        jbuf_append_mem(b, tmp, 1);
    } else if (cp <= 0x7FF) {
        tmp[0] = (char)(0xC0 | (cp >> 6));
        tmp[1] = (char)(0x80 | (cp & 0x3F));
        jbuf_append_mem(b, tmp, 2);
    } else if (cp <= 0xFFFF) {
        tmp[0] = (char)(0xE0 | (cp >> 12));
        tmp[1] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[2] = (char)(0x80 | (cp & 0x3F));
        jbuf_append_mem(b, tmp, 3);
    } else if (cp <= 0x10FFFF) {
        tmp[0] = (char)(0xF0 | (cp >> 18));
        tmp[1] = (char)(0x80 | ((cp >> 12) & 0x3F));
        tmp[2] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[3] = (char)(0x80 | (cp & 0x3F));
        jbuf_append_mem(b, tmp, 4);
    }
}

static int json_utf8_valid(const char* s) {
    const unsigned char* p = (const unsigned char*)s;
    while (*p) {
        unsigned char c = *p;
        if (c < 0x80) { p++; continue; }
        if (c >= 0xC2 && c <= 0xDF) {
            if ((p[1] & 0xC0) != 0x80) return 0;
            p += 2;
        } else if (c >= 0xE0 && c <= 0xEF) {
            unsigned char c1 = p[1];
            if (c1 == 0) return 0;
            if (c == 0xE0) {
                if (c1 < 0xA0 || c1 > 0xBF) return 0;
            } else if (c == 0xED) {
                if (c1 < 0x80 || c1 > 0x9F) return 0;
            } else if ((c1 & 0xC0) != 0x80) {
                return 0;
            }
            unsigned char c2 = p[2];
            if (c2 == 0 || (c2 & 0xC0) != 0x80) return 0;
            p += 3;
        } else if (c >= 0xF0 && c <= 0xF4) {
            unsigned char c1 = p[1];
            if (c1 == 0) return 0;
            if (c == 0xF0) {
                if (c1 < 0x90 || c1 > 0xBF) return 0;
            } else if (c == 0xF4) {
                if (c1 < 0x80 || c1 > 0x8F) return 0;
            } else if ((c1 & 0xC0) != 0x80) {
                return 0;
            }
            unsigned char c2 = p[2];
            if (c2 == 0 || (c2 & 0xC0) != 0x80) return 0;
            unsigned char c3 = p[3];
            if (c3 == 0 || (c3 & 0xC0) != 0x80) return 0;
            p += 4;
        } else {
            return 0;
        }
    }
    return 1;
}

static char* json_parse_raw_string(const char** p) {
    if (**p != '"') return NULL;
    (*p)++;
    ShahinJsonBuf b = {NULL, 0, 0, 0};
    jbuf_ensure(&b, 16);
    while (**p && **p != '"') {
        if ((unsigned char)**p < 0x20) { free(b.data); return NULL; }
        if (**p == '\\') {
            (*p)++;
            char esc = **p;
            if (!esc) { free(b.data); return NULL; }
            (*p)++;
            switch (esc) {
                case '"':  jbuf_append_char(&b, '"'); break;
                case '\\': jbuf_append_char(&b, '\\'); break;
                case '/':  jbuf_append_char(&b, '/'); break;
                case 'b':  jbuf_append_char(&b, '\b'); break;
                case 'f':  jbuf_append_char(&b, '\f'); break;
                case 'n':  jbuf_append_char(&b, '\n'); break;
                case 'r':  jbuf_append_char(&b, '\r'); break;
                case 't':  jbuf_append_char(&b, '\t'); break;
                case 'u': {
                    uint32_t cp = 0;
                    if (!json_parse_hex4(p, &cp)) { free(b.data); return NULL; }
                    if (cp == 0) { free(b.data); return NULL; }
                    if (cp >= 0xD800 && cp <= 0xDBFF) {
                        if ((*p)[0] != '\\' || (*p)[1] != 'u') { free(b.data); return NULL; }
                        *p += 2;
                        uint32_t low = 0;
                        if (!json_parse_hex4(p, &low)) { free(b.data); return NULL; }
                        if (low < 0xDC00 || low > 0xDFFF) { free(b.data); return NULL; }
                        cp = 0x10000 + (((cp - 0xD800) << 10) | (low - 0xDC00));
                    } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
                        free(b.data);
                        return NULL;
                    }
                    jbuf_append_utf8(&b, cp);
                    break;
                }
                default: free(b.data); return NULL;
            }
        } else {
            jbuf_append_char(&b, **p);
            (*p)++;
        }
        if (b.failed) { free(b.data); return NULL; }
    }
    if (**p != '"') { free(b.data); return NULL; }
    (*p)++;
    if (!b.data) return shahin_strdup("");
    return b.data;
}

static ShahinJsonNode* json_parse_value(const char** p, int depth) {
    if (depth > SHAHIN_JSON_MAX_DEPTH) return NULL;
    json_skip_ws(p);
    char c = **p;
    if (c == '\0') return NULL;
    if (c == 'n' && strncmp(*p, "null", 4) == 0) {
        *p += 4;
        return (ShahinJsonNode*)shahin_json_null();
    }
    if (c == 't' && strncmp(*p, "true", 4) == 0) {
        *p += 4;
        return (ShahinJsonNode*)shahin_json_bool(1);
    }
    if (c == 'f' && strncmp(*p, "false", 5) == 0) {
        *p += 5;
        return (ShahinJsonNode*)shahin_json_bool(0);
    }
    if (c == '"') {
        char* s = json_parse_raw_string(p);
        if (!s) return NULL;
        ShahinJsonNode* n = shahin_json_alloc(SHAHIN_JSON_STRING);
        if (!n) { free(s); return NULL; }
        n->str_val = s;
        return n;
    }
    if (c == '[') {
        (*p)++;
        ShahinJsonNode* arr = (ShahinJsonNode*)shahin_json_array_new();
        if (!arr) return NULL;
        json_skip_ws(p);
        if (**p == ']') { (*p)++; return arr; }
        for (;;) {
            ShahinJsonNode* item = json_parse_value(p, depth + 1);
            if (!item) { shahin_json_free(arr); return NULL; }
            shahin_json_array_push(arr, item);
            json_skip_ws(p);
            if (**p == ',') { (*p)++; continue; }
            if (**p == ']') { (*p)++; return arr; }
            shahin_json_free(arr);
            return NULL;
        }
    }
    if (c == '{') {
        (*p)++;
        ShahinJsonNode* obj = (ShahinJsonNode*)shahin_json_object_new();
        if (!obj) return NULL;
        json_skip_ws(p);
        if (**p == '}') { (*p)++; return obj; }
        for (;;) {
            json_skip_ws(p);
            char* key = json_parse_raw_string(p);
            if (!key) { shahin_json_free(obj); return NULL; }
            json_skip_ws(p);
            if (**p != ':') { free(key); shahin_json_free(obj); return NULL; }
            (*p)++;
            ShahinJsonNode* val = json_parse_value(p, depth + 1);
            if (!val) { free(key); shahin_json_free(obj); return NULL; }
            shahin_json_object_set(obj, key, val);
            free(key);
            json_skip_ws(p);
            if (**p == ',') { (*p)++; continue; }
            if (**p == '}') { (*p)++; return obj; }
            shahin_json_free(obj);
            return NULL;
        }
    }
    if (c == '-' || (c >= '0' && c <= '9')) {
        const char* start = *p;
        int is_float = 0;
        if (**p == '-') (*p)++;
        if (**p == '0') {
            (*p)++;
            if (**p >= '0' && **p <= '9') return NULL;
        } else if (**p >= '1' && **p <= '9') {
            while (**p >= '0' && **p <= '9') (*p)++;
        } else {
            return NULL;
        }
        if (**p == '.') {
            is_float = 1;
            (*p)++;
            if (**p < '0' || **p > '9') return NULL;
            while (**p >= '0' && **p <= '9') (*p)++;
        }
        if (**p == 'e' || **p == 'E') {
            is_float = 1;
            (*p)++;
            if (**p == '+' || **p == '-') (*p)++;
            if (**p < '0' || **p > '9') return NULL;
            while (**p >= '0' && **p <= '9') (*p)++;
        }
        char tmp[128];
        size_t nlen = (size_t)(*p - start);
        if (nlen >= sizeof(tmp)) return NULL;
        memcpy(tmp, start, nlen);
        tmp[nlen] = '\0';
        if (is_float) {
            char* endptr = NULL;
            errno = 0;
            double dv = strtod(tmp, &endptr);
            if (endptr != tmp + nlen || errno == ERANGE || !isfinite(dv)) return NULL;
            return (ShahinJsonNode*)shahin_json_double(dv);
        } else {
            char* endptr = NULL;
            errno = 0;
            long long iv = strtoll(tmp, &endptr, 10);
            if (endptr != tmp + nlen || errno == ERANGE) return NULL;
            return (ShahinJsonNode*)shahin_json_number((int64_t)iv);
        }
    }
    return NULL;
}

void* shahin_json_parse(void* text) {
    if (text == NULL) return NULL;
    const char* p = (const char*)text;
    if (!json_utf8_valid(p)) return NULL;
    ShahinJsonNode* root = json_parse_value(&p, 0);
    if (!root) return NULL;
    json_skip_ws(&p);
    if (*p != '\0') { shahin_json_free(root); return NULL; }
    return root;
}

/* ============================================================
 * P3/F2: Generation-checked TCP Networking (Winsock2 / POSIX)
 * Opaque int64_t tokens prevent stale/double-close socket UAF.
 * ============================================================ */
#define SHAHIN_MAX_SOCKETS 1024

#ifdef _WIN32
typedef SOCKET ShahinOsSocket;
#define SHAHIN_INVALID_OS_SOCKET INVALID_SOCKET
static int shahin_wsa_started = 0;
static SRWLOCK shahin_net_lock = SRWLOCK_INIT;
static void shahin_net_lock_acquire(void) { AcquireSRWLockExclusive(&shahin_net_lock); }
static void shahin_net_lock_release(void) { ReleaseSRWLockExclusive(&shahin_net_lock); }
static int shahin_net_init_locked(void) {
    if (!shahin_wsa_started) {
        WSADATA wsa;
        if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) return 0;
        shahin_wsa_started = 1;
    }
    return 1;
}
static void shahin_os_close_socket(ShahinOsSocket s) { closesocket(s); }
#else
typedef int ShahinOsSocket;
#define SHAHIN_INVALID_OS_SOCKET (-1)
static pthread_mutex_t shahin_net_lock = PTHREAD_MUTEX_INITIALIZER;
static void shahin_net_lock_acquire(void) { shahin_pthread_lock_or_abort(&shahin_net_lock); }
static void shahin_net_lock_release(void) { shahin_pthread_unlock_or_abort(&shahin_net_lock); }
static int shahin_net_init_locked(void) { return 1; }
static void shahin_os_close_socket(ShahinOsSocket s) { close(s); }
#endif

typedef struct {
    ShahinOsSocket sock;
    uint64_t generation;
    int active;
} ShahinSocketSlot;

static ShahinSocketSlot shahin_sockets[SHAHIN_MAX_SOCKETS];

static int64_t shahin_sock_register_locked(ShahinOsSocket s) {
    if (s == SHAHIN_INVALID_OS_SOCKET) return 0;
    for (int i = 0; i < SHAHIN_MAX_SOCKETS; i++) {
        if (!shahin_sockets[i].active) {
            shahin_sockets[i].generation++;
            if (shahin_sockets[i].generation == 0) shahin_sockets[i].generation = 1;
            shahin_sockets[i].sock = s;
            shahin_sockets[i].active = 1;
            return (int64_t)((shahin_sockets[i].generation << 16) | (uint64_t)(i + 1));
        }
    }
    shahin_os_close_socket(s);
    return 0;
}

static ShahinSocketSlot* shahin_sock_find_locked(int64_t token) {
    if (token <= 0) return NULL;
    uint64_t raw = (uint64_t)token;
    uint64_t idx1 = raw & 0xFFFFULL;
    uint64_t gen = raw >> 16;
    if (idx1 == 0 || idx1 > SHAHIN_MAX_SOCKETS) return NULL;
    ShahinSocketSlot* slot = &shahin_sockets[idx1 - 1];
    if (!slot->active || slot->generation != gen) return NULL;
    return slot;
}

int64_t shahin_tcp_listen(int64_t port) {
    if (port < 0 || port > 65535) return 0;
    shahin_net_lock_acquire();
    if (!shahin_net_init_locked()) { shahin_net_lock_release(); return 0; }
    ShahinOsSocket s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (s == SHAHIN_INVALID_OS_SOCKET) { shahin_net_lock_release(); return 0; }
    int opt = 1;
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, (const char*)&opt, sizeof(opt));
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons((unsigned short)port);
    if (bind(s, (struct sockaddr*)&addr, sizeof(addr)) != 0 || listen(s, 128) != 0) {
        shahin_os_close_socket(s);
        shahin_net_lock_release();
        return 0;
    }
    int64_t tok = shahin_sock_register_locked(s);
    shahin_net_lock_release();
    return tok;
}

int64_t shahin_tcp_local_port(int64_t token) {
    shahin_net_lock_acquire();
    ShahinSocketSlot* slot = shahin_sock_find_locked(token);
    if (!slot) { shahin_net_lock_release(); return -1; }
    struct sockaddr_in addr;
    socklen_t len = (socklen_t)sizeof(addr);
    int rc = getsockname(slot->sock, (struct sockaddr*)&addr, &len);
    shahin_net_lock_release();
    return (rc == 0) ? (int64_t)ntohs(addr.sin_port) : -1;
}

int64_t shahin_tcp_accept(int64_t listener_token) {
    shahin_net_lock_acquire();
    ShahinSocketSlot* slot = shahin_sock_find_locked(listener_token);
    if (!slot) { shahin_net_lock_release(); return 0; }
    ShahinOsSocket listener = slot->sock;
    shahin_net_lock_release();

    ShahinOsSocket client = accept(listener, NULL, NULL);
    if (client == SHAHIN_INVALID_OS_SOCKET) return 0;

    shahin_net_lock_acquire();
    int64_t tok = shahin_sock_register_locked(client);
    shahin_net_lock_release();
    return tok;
}

int64_t shahin_tcp_connect(void* host, int64_t port) {
    if (!host || port <= 0 || port > 65535) return 0;
    const char* h = (const char*)host;
    char port_buf[16];
    snprintf(port_buf, sizeof(port_buf), "%lld", (long long)port);

    shahin_net_lock_acquire();
    if (!shahin_net_init_locked()) { shahin_net_lock_release(); return 0; }
    shahin_net_lock_release();

    struct addrinfo hints, *res = NULL;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;
    if (getaddrinfo(h, port_buf, &hints, &res) != 0 || !res) return 0;

    ShahinOsSocket s = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (s == SHAHIN_INVALID_OS_SOCKET) { freeaddrinfo(res); return 0; }
    if (connect(s, res->ai_addr, (int)res->ai_addrlen) != 0) {
        shahin_os_close_socket(s);
        freeaddrinfo(res);
        return 0;
    }
    freeaddrinfo(res);

    shahin_net_lock_acquire();
    int64_t tok = shahin_sock_register_locked(s);
    shahin_net_lock_release();
    return tok;
}

int64_t shahin_tcp_send(int64_t token, void* data) {
    if (!data) return -1;
    const char* buf = (const char*)data;
    size_t total = strlen(buf);
    shahin_net_lock_acquire();
    ShahinSocketSlot* slot = shahin_sock_find_locked(token);
    if (!slot) { shahin_net_lock_release(); return -1; }
    ShahinOsSocket s = slot->sock;
    shahin_net_lock_release();

    size_t sent_all = 0;
    while (sent_all < total) {
        int n = send(s, buf + sent_all, (int)(total - sent_all), 0);
        if (n <= 0) return -1;
        sent_all += (size_t)n;
    }
    return (int64_t)sent_all;
}

char* shahin_tcp_recv(int64_t token, int64_t max_bytes) {
    if (max_bytes <= 0) return shahin_strdup("");
    if (max_bytes > MAX_STRING_LENGTH - 1) max_bytes = MAX_STRING_LENGTH - 1;
    shahin_net_lock_acquire();
    ShahinSocketSlot* slot = shahin_sock_find_locked(token);
    if (!slot) { shahin_net_lock_release(); return shahin_strdup(""); }
    ShahinOsSocket s = slot->sock;
    shahin_net_lock_release();

    char* buf = (char*)shahin_malloc(max_bytes + 1);
    if (!buf) return shahin_strdup("");
    int n = recv(s, buf, (int)max_bytes, 0);
    if (n <= 0) {
        buf[0] = '\0';
        return buf;
    }
    buf[n] = '\0';
    return buf;
}

int64_t shahin_tcp_close(int64_t token) {
    shahin_net_lock_acquire();
    ShahinSocketSlot* slot = shahin_sock_find_locked(token);
    if (!slot) { shahin_net_lock_release(); return -1; }
    ShahinOsSocket s = slot->sock;
    slot->active = 0;
    slot->sock = SHAHIN_INVALID_OS_SOCKET;
    shahin_net_lock_release();
    shahin_os_close_socket(s);
    return 0;
}

/* ============================================================
 * P3/F3: Safe Synchronization Primitives (Mutex & Atomics)
 * ============================================================ */
typedef struct {
#ifdef _WIN32
    SRWLOCK lock;
#else
    pthread_mutex_t lock;
#endif
    int64_t value;
} ShahinMutex;

void* shahin_mutex_new(int64_t initial) {
    ShahinMutex* m = (ShahinMutex*)malloc(sizeof(ShahinMutex));
    if (!m) return NULL;
#ifdef _WIN32
    InitializeSRWLock(&m->lock);
#else
    pthread_mutex_init(&m->lock, NULL);
#endif
    m->value = initial;
    return m;
}

void shahin_mutex_set(void* ptr, int64_t val) {
    ShahinMutex* m = (ShahinMutex*)ptr;
    if (!m) return;
#ifdef _WIN32
    AcquireSRWLockExclusive(&m->lock);
    m->value = val;
    ReleaseSRWLockExclusive(&m->lock);
#else
    shahin_pthread_lock_or_abort(&m->lock);
    m->value = val;
    shahin_pthread_unlock_or_abort(&m->lock);
#endif
}

int64_t shahin_mutex_get(void* ptr) {
    ShahinMutex* m = (ShahinMutex*)ptr;
    if (!m) return 0;
#ifdef _WIN32
    AcquireSRWLockExclusive(&m->lock);
    int64_t v = m->value;
    ReleaseSRWLockExclusive(&m->lock);
    return v;
#else
    shahin_pthread_lock_or_abort(&m->lock);
    int64_t v = m->value;
    shahin_pthread_unlock_or_abort(&m->lock);
    return v;
#endif
}

int64_t shahin_mutex_add(void* ptr, int64_t delta) {
    ShahinMutex* m = (ShahinMutex*)ptr;
    if (!m) return 0;
#ifdef _WIN32
    AcquireSRWLockExclusive(&m->lock);
    m->value += delta;
    int64_t v = m->value;
    ReleaseSRWLockExclusive(&m->lock);
    return v;
#else
    shahin_pthread_lock_or_abort(&m->lock);
    m->value += delta;
    int64_t v = m->value;
    shahin_pthread_unlock_or_abort(&m->lock);
    return v;
#endif
}

void shahin_mutex_free(void* ptr) {
    ShahinMutex* m = (ShahinMutex*)ptr;
    if (!m) return;
#ifndef _WIN32
    pthread_mutex_destroy(&m->lock);
#endif
    free(m);
}

int64_t shahin_cpu_count(void) {
#ifdef _WIN32
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    return info.dwNumberOfProcessors > 0 ? (int64_t)info.dwNumberOfProcessors : 1;
#else
    long n = sysconf(_SC_NPROCESSORS_ONLN);
    return n > 0 ? (int64_t)n : 1;
#endif
}

int64_t shahin_thread_id(void) {
#ifdef _WIN32
    return (int64_t)GetCurrentThreadId();
#else
    return (int64_t)(uintptr_t)pthread_self();
#endif
}

/* ============================================================
 * P3/F2: Real OS threads — generation-checked spawn/join handles.
 *
 * `shahin_thread_spawn(closure_fn, arg)` starts a real OS thread that
 * invokes the zero-capture closure function with `arg`; the worker's
 * return value is ignored. A positive generation-tagged handle is returned,
 * or 0 on failure/table exhaustion. `shahin_thread_join(handle)` waits for
 * that thread and clears the slot; unknown, zero, negative, stale or
 * already-joined handles fail closed with -1 (no double-join/UAF).
 * ============================================================ */
#define SHAHIN_MAX_THREADS 1024

typedef void (*ShahinThreadEntry)(int64_t);

#ifdef _WIN32
typedef HANDLE ShahinOsThreadHandle;
static SRWLOCK shahin_threads_lock = SRWLOCK_INIT;
static void shahin_threads_lock_acquire(void) { AcquireSRWLockExclusive(&shahin_threads_lock); }
static void shahin_threads_lock_release(void) { ReleaseSRWLockExclusive(&shahin_threads_lock); }
#else
typedef pthread_t ShahinOsThreadHandle;
static pthread_mutex_t shahin_threads_lock = PTHREAD_MUTEX_INITIALIZER;
static void shahin_threads_lock_acquire(void) { shahin_pthread_lock_or_abort(&shahin_threads_lock); }
static void shahin_threads_lock_release(void) { shahin_pthread_unlock_or_abort(&shahin_threads_lock); }
#endif

typedef struct {
    ShahinThreadEntry fn;
    int64_t arg;
} ShahinThreadStart;

typedef struct {
    ShahinOsThreadHandle handle;
    uint64_t generation;
    int active;
} ShahinThreadSlot;

static ShahinThreadSlot shahin_threads[SHAHIN_MAX_THREADS];

#ifdef _WIN32
static DWORD WINAPI shahin_thread_trampoline(LPVOID lp) {
    ShahinThreadStart* start = (ShahinThreadStart*)lp;
    ShahinThreadEntry fn = start->fn;
    int64_t arg = start->arg;
    free(start);
    if (fn) fn(arg);
    return 0;
}
#else
static void* shahin_thread_trampoline(void* lp) {
    ShahinThreadStart* start = (ShahinThreadStart*)lp;
    ShahinThreadEntry fn = start->fn;
    int64_t arg = start->arg;
    free(start);
    if (fn) fn(arg);
    return NULL;
}
#endif

int64_t shahin_thread_spawn(void* func, int64_t arg) {
    if (!func) return 0;
    ShahinThreadStart* start = (ShahinThreadStart*)malloc(sizeof(ShahinThreadStart));
    if (!start) return 0;
    start->fn = (ShahinThreadEntry)func;
    start->arg = arg;

    shahin_threads_lock_acquire();
    int slot_index = -1;
    for (int i = 0; i < SHAHIN_MAX_THREADS; i++) {
        if (!shahin_threads[i].active) {
            slot_index = i;
            break;
        }
    }
    if (slot_index < 0) {
        shahin_threads_lock_release();
        free(start);
        return 0;
    }
#ifdef _WIN32
    HANDLE handle = CreateThread(NULL, 0, shahin_thread_trampoline, start, 0, NULL);
    if (handle == NULL) {
        shahin_threads_lock_release();
        free(start);
        return 0;
    }
#else
    pthread_t handle;
    if (pthread_create(&handle, NULL, shahin_thread_trampoline, start) != 0) {
        shahin_threads_lock_release();
        free(start);
        return 0;
    }
#endif
    ShahinThreadSlot* slot = &shahin_threads[slot_index];
    slot->generation++;
    if (slot->generation == 0) slot->generation = 1;
    slot->handle = handle;
    slot->active = 1;
    int64_t token = (int64_t)((slot->generation << 16) | (uint64_t)(slot_index + 1));
    shahin_threads_lock_release();
    return token;
}

int64_t shahin_thread_join(int64_t token) {
    if (token <= 0) return -1;
    uint64_t raw = (uint64_t)token;
    uint64_t idx1 = raw & 0xFFFFULL;
    uint64_t gen = raw >> 16;
    if (idx1 == 0 || idx1 > SHAHIN_MAX_THREADS) return -1;

    shahin_threads_lock_acquire();
    ShahinThreadSlot* slot = &shahin_threads[idx1 - 1];
    if (!slot->active || slot->generation != gen) {
        shahin_threads_lock_release();
        return -1;
    }
#ifdef _WIN32
    HANDLE handle = slot->handle;
    slot->active = 0;
    slot->handle = NULL;
    shahin_threads_lock_release();
    DWORD wait = WaitForSingleObject(handle, INFINITE);
    CloseHandle(handle);
    return (wait == WAIT_OBJECT_0) ? 0 : -1;
#else
    pthread_t handle = slot->handle;
    slot->active = 0;
    shahin_threads_lock_release();
    return (pthread_join(handle, NULL) == 0) ? 0 : -1;
#endif
}

/* ============================================================
 * P3/F3: Ownership-guarded mutable cell (data-race-free surface)
 *
 * Cell tokens and exclusive guard tokens are opaque positive
 * generation-tagged identities in bounded 1024-slot tables.
 * Every value access requires a live guard token bound to the
 * cell index and generation; stale/double/free operations fail
 * closed. One runtime lock serializes metadata and value access.
 * ============================================================ */
#define SHAHIN_MAX_OWNED_CELLS 1024
#define SHAHIN_MAX_OWNED_GUARDS 1024

#ifdef _WIN32
static SRWLOCK shahin_cells_lock = SRWLOCK_INIT;
static void shahin_cells_lock_acquire(void) { AcquireSRWLockExclusive(&shahin_cells_lock); }
static void shahin_cells_lock_release(void) { ReleaseSRWLockExclusive(&shahin_cells_lock); }
static void shahin_cells_yield(void) { Sleep(0); }
#else
static pthread_mutex_t shahin_cells_lock = PTHREAD_MUTEX_INITIALIZER;
static void shahin_cells_lock_acquire(void) { shahin_pthread_lock_or_abort(&shahin_cells_lock); }
static void shahin_cells_lock_release(void) { shahin_pthread_unlock_or_abort(&shahin_cells_lock); }
static void shahin_cells_yield(void) { usleep(0); }
#endif

typedef struct {
    int active;
    uint64_t generation;
    int64_t value;
    int locked;
} ShahinOwnedCell;

typedef struct {
    int active;
    uint64_t generation;
    int cell_index;
    uint64_t cell_generation;
} ShahinOwnedGuard;

static ShahinOwnedCell shahin_owned_cells[SHAHIN_MAX_OWNED_CELLS];
static ShahinOwnedGuard shahin_owned_guards[SHAHIN_MAX_OWNED_GUARDS];

static uint64_t shahin_owned_next_generation(uint64_t g) {
    g++;
    if (g == 0 || g > 0x7FFFFFFFFFFFULL) g = 1;
    return g;
}

static ShahinOwnedCell* shahin_owned_cell_find_locked(int64_t token, int* out_index) {
    if (token <= 0) return NULL;
    uint64_t raw = (uint64_t)token;
    uint64_t idx1 = raw & 0xFFFFULL;
    uint64_t gen = raw >> 16;
    if (idx1 == 0 || idx1 > SHAHIN_MAX_OWNED_CELLS) return NULL;
    int idx = (int)(idx1 - 1);
    ShahinOwnedCell* cell = &shahin_owned_cells[idx];
    if (!cell->active || cell->generation != gen) return NULL;
    if (out_index) *out_index = idx;
    return cell;
}

static ShahinOwnedGuard* shahin_owned_guard_find_locked(int64_t token) {
    if (token <= 0) return NULL;
    uint64_t raw = (uint64_t)token;
    uint64_t idx1 = raw & 0xFFFFULL;
    uint64_t gen = raw >> 16;
    if (idx1 == 0 || idx1 > SHAHIN_MAX_OWNED_GUARDS) return NULL;
    ShahinOwnedGuard* guard = &shahin_owned_guards[idx1 - 1];
    if (!guard->active || guard->generation != gen) return NULL;
    return guard;
}

static ShahinOwnedCell* shahin_owned_guard_cell_locked(ShahinOwnedGuard* guard) {
    if (!guard || !guard->active) return NULL;
    if (guard->cell_index < 0 || guard->cell_index >= SHAHIN_MAX_OWNED_CELLS) return NULL;
    ShahinOwnedCell* cell = &shahin_owned_cells[guard->cell_index];
    if (!cell->active || cell->generation != guard->cell_generation || !cell->locked) return NULL;
    return cell;
}

int64_t shahin_owned_cell_new(int64_t initial) {
    shahin_cells_lock_acquire();
    for (int i = 0; i < SHAHIN_MAX_OWNED_CELLS; i++) {
        if (!shahin_owned_cells[i].active) {
            ShahinOwnedCell* cell = &shahin_owned_cells[i];
            cell->generation = shahin_owned_next_generation(cell->generation);
            cell->value = initial;
            cell->locked = 0;
            cell->active = 1;
            int64_t token = (int64_t)((cell->generation << 16) | (uint64_t)(i + 1));
            shahin_cells_lock_release();
            return token;
        }
    }
    shahin_cells_lock_release();
    return 0;
}

int64_t shahin_owned_cell_valid(int64_t cell_token) {
    shahin_cells_lock_acquire();
    ShahinOwnedCell* cell = shahin_owned_cell_find_locked(cell_token, NULL);
    int ok = cell != NULL ? 1 : 0;
    shahin_cells_lock_release();
    return (int64_t)ok;
}

int64_t shahin_owned_cell_try_lock(int64_t cell_token) {
    shahin_cells_lock_acquire();
    int cell_index = -1;
    ShahinOwnedCell* cell = shahin_owned_cell_find_locked(cell_token, &cell_index);
    if (!cell) {
        shahin_cells_lock_release();
        return 0;
    }
    if (cell->locked) {
        shahin_cells_lock_release();
        return 0;
    }
    int guard_index = -1;
    for (int i = 0; i < SHAHIN_MAX_OWNED_GUARDS; i++) {
        if (!shahin_owned_guards[i].active) {
            guard_index = i;
            break;
        }
    }
    if (guard_index < 0) {
        shahin_cells_lock_release();
        return 0;
    }
    ShahinOwnedGuard* guard = &shahin_owned_guards[guard_index];
    guard->generation = shahin_owned_next_generation(guard->generation);
    guard->cell_index = cell_index;
    guard->cell_generation = cell->generation;
    guard->active = 1;
    cell->locked = 1;
    int64_t token = (int64_t)((guard->generation << 16) | (uint64_t)(guard_index + 1));
    shahin_cells_lock_release();
    return token;
}

int64_t shahin_owned_cell_lock(int64_t cell_token) {
    for (;;) {
        int64_t guard_token = shahin_owned_cell_try_lock(cell_token);
        if (guard_token > 0) return guard_token;
        shahin_cells_lock_acquire();
        int ok = shahin_owned_cell_find_locked(cell_token, NULL) != NULL ? 1 : 0;
        shahin_cells_lock_release();
        if (!ok) return 0;
        shahin_cells_yield();
    }
}

int64_t shahin_owned_cell_read(int64_t guard_token) {
    shahin_cells_lock_acquire();
    ShahinOwnedGuard* guard = shahin_owned_guard_find_locked(guard_token);
    ShahinOwnedCell* cell = shahin_owned_guard_cell_locked(guard);
    int64_t value = cell ? cell->value : 0;
    shahin_cells_lock_release();
    return value;
}

int64_t shahin_owned_cell_write(int64_t guard_token, int64_t value) {
    shahin_cells_lock_acquire();
    ShahinOwnedGuard* guard = shahin_owned_guard_find_locked(guard_token);
    ShahinOwnedCell* cell = shahin_owned_guard_cell_locked(guard);
    if (!cell) {
        shahin_cells_lock_release();
        return 0;
    }
    cell->value = value;
    shahin_cells_lock_release();
    return 1;
}

int64_t shahin_owned_cell_add(int64_t guard_token, int64_t delta) {
    shahin_cells_lock_acquire();
    ShahinOwnedGuard* guard = shahin_owned_guard_find_locked(guard_token);
    ShahinOwnedCell* cell = shahin_owned_guard_cell_locked(guard);
    if (!cell) {
        shahin_cells_lock_release();
        return 0;
    }
    cell->value += delta;
    shahin_cells_lock_release();
    return 1;
}

int64_t shahin_owned_cell_unlock(int64_t guard_token) {
    shahin_cells_lock_acquire();
    ShahinOwnedGuard* guard = shahin_owned_guard_find_locked(guard_token);
    ShahinOwnedCell* cell = shahin_owned_guard_cell_locked(guard);
    if (!cell) {
        shahin_cells_lock_release();
        return 0;
    }
    guard->active = 0;
    cell->locked = 0;
    shahin_cells_lock_release();
    return 1;
}

int64_t shahin_owned_cell_release(int64_t cell_token) {
    shahin_cells_lock_acquire();
    ShahinOwnedCell* cell = shahin_owned_cell_find_locked(cell_token, NULL);
    if (!cell) {
        shahin_cells_lock_release();
        return 0;
    }
    if (cell->locked) {
        shahin_cells_lock_release();
        return 0;
    }
    cell->active = 0;
    shahin_cells_lock_release();
    return 1;
}

/* ============================================================
 * P3/F2: Socket timeout configuration (prevents indefinite hangs)
 * ============================================================ */
int64_t shahin_tcp_set_timeout(int64_t token, int64_t ms) {
    if (ms < 0) return -1;
    shahin_net_lock_acquire();
    ShahinSocketSlot* slot = shahin_sock_find_locked(token);
    if (!slot) { shahin_net_lock_release(); return -1; }
    ShahinOsSocket s = slot->sock;
    shahin_net_lock_release();
#ifdef _WIN32
    DWORD tv = (DWORD)ms;
    int r1 = setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (const char*)&tv, sizeof(tv));
    int r2 = setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, (const char*)&tv, sizeof(tv));
    return (r1 == 0 && r2 == 0) ? 0 : -1;
#else
    struct timeval tv;
    tv.tv_sec = ms / 1000;
    tv.tv_usec = (ms % 1000) * 1000;
    int r1 = setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    int r2 = setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
    return (r1 == 0 && r2 == 0) ? 0 : -1;
#endif
}

/* ============================================================
 * P3/F3: Safe Bounded Thread-Safe Channel (int64_t ring buffer)
 * + Real OS multi-threaded contention harness for SRWLOCK proof.
 * ============================================================ */
#define SHAHIN_CHANNEL_MAX_CAP 1048576

typedef struct {
#ifdef _WIN32
    SRWLOCK lock;
#else
    pthread_mutex_t lock;
#endif
    int64_t* buf;
    int64_t cap;
    int64_t head;
    int64_t tail;
    int64_t len;
    int closed;
} ShahinChannel;

static void shahin_ch_lock(ShahinChannel* ch) {
#ifdef _WIN32
    AcquireSRWLockExclusive(&ch->lock);
#else
    shahin_pthread_lock_or_abort(&ch->lock);
#endif
}

static void shahin_ch_unlock(ShahinChannel* ch) {
#ifdef _WIN32
    ReleaseSRWLockExclusive(&ch->lock);
#else
    shahin_pthread_unlock_or_abort(&ch->lock);
#endif
}

void* shahin_channel_new(int64_t capacity) {
    if (capacity <= 0) capacity = 16;
    if (capacity > SHAHIN_CHANNEL_MAX_CAP) capacity = SHAHIN_CHANNEL_MAX_CAP;
    ShahinChannel* ch = (ShahinChannel*)calloc(1, sizeof(ShahinChannel));
    if (!ch) return NULL;
    ch->buf = (int64_t*)calloc((size_t)capacity, sizeof(int64_t));
    if (!ch->buf) { free(ch); return NULL; }
#ifdef _WIN32
    InitializeSRWLock(&ch->lock);
#else
    pthread_mutex_init(&ch->lock, NULL);
#endif
    ch->cap = capacity;
    return ch;
}

int64_t shahin_channel_send(void* ptr, int64_t val) {
    ShahinChannel* ch = (ShahinChannel*)ptr;
    if (!ch) return -1;
    shahin_ch_lock(ch);
    if (ch->closed || ch->len == ch->cap) {
        shahin_ch_unlock(ch);
        return -1;
    }
    ch->buf[ch->tail] = val;
    ch->tail = (ch->tail + 1) % ch->cap;
    ch->len++;
    shahin_ch_unlock(ch);
    return 0;
}

int64_t shahin_channel_recv(void* ptr) {
    ShahinChannel* ch = (ShahinChannel*)ptr;
    if (!ch) return 0;
    shahin_ch_lock(ch);
    if (ch->len == 0) {
        shahin_ch_unlock(ch);
        return 0;
    }
    int64_t val = ch->buf[ch->head];
    ch->head = (ch->head + 1) % ch->cap;
    ch->len--;
    shahin_ch_unlock(ch);
    return val;
}

int64_t shahin_channel_len(void* ptr) {
    ShahinChannel* ch = (ShahinChannel*)ptr;
    if (!ch) return 0;
    shahin_ch_lock(ch);
    int64_t n = ch->len;
    shahin_ch_unlock(ch);
    return n;
}

void shahin_channel_close(void* ptr) {
    ShahinChannel* ch = (ShahinChannel*)ptr;
    if (!ch) return;
    shahin_ch_lock(ch);
    ch->closed = 1;
    shahin_ch_unlock(ch);
}

void shahin_channel_free(void* ptr) {
    ShahinChannel* ch = (ShahinChannel*)ptr;
    if (!ch) return;
#ifndef _WIN32
    pthread_mutex_destroy(&ch->lock);
#endif
    free(ch->buf);
    free(ch);
}

typedef struct {
    void* mutex_ptr;
    int64_t iters;
} ShahinContentionArg;

#ifdef _WIN32
static DWORD WINAPI shahin_contention_worker(LPVOID lp) {
    ShahinContentionArg* a = (ShahinContentionArg*)lp;
    for (int64_t i = 0; i < a->iters; i++) {
        shahin_mutex_add(a->mutex_ptr, 1);
    }
    return 0;
}
#else
static void* shahin_contention_worker(void* lp) {
    ShahinContentionArg* a = (ShahinContentionArg*)lp;
    for (int64_t i = 0; i < a->iters; i++) {
        shahin_mutex_add(a->mutex_ptr, 1);
    }
    return NULL;
}
#endif

int64_t shahin_thread_contention_test(int64_t threads, int64_t iters, void* mutex_ptr) {
    if (!mutex_ptr || threads <= 0 || iters <= 0) return -1;
    if (threads > 64) threads = 64;
    if (iters > 1000000) iters = 1000000;
    ShahinContentionArg arg = { mutex_ptr, iters };
#ifdef _WIN32
    HANDLE handles[64];
    int started = 0;
    for (int64_t i = 0; i < threads; i++) {
        handles[i] = CreateThread(NULL, 0, shahin_contention_worker, &arg, 0, NULL);
        if (handles[i] != NULL) started++;
    }
    if (started > 0) {
        WaitForMultipleObjects((DWORD)started, handles, TRUE, INFINITE);
    }
    for (int i = 0; i < started; i++) CloseHandle(handles[i]);
    return (started == threads) ? 0 : -1;
#else
    pthread_t handles[64];
    int started = 0;
    for (int64_t i = 0; i < threads; i++) {
        if (pthread_create(&handles[i], NULL, shahin_contention_worker, &arg) == 0) started++;
    }
    for (int i = 0; i < started; i++) pthread_join(handles[i], NULL);
    return (started == threads) ? 0 : -1;
#endif
}
