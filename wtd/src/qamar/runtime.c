#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>

/**
 * Shahin Runtime - Core functions for the Shahin language
 * Provides support for prints, memory management and safety checks.
 */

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

// --- Printing Functions ---

void print_i64(int64_t val) {
    printf("%lld\n", (long long)val);
}

void print_i32(int32_t val) {
    printf("%d\n", val);
}

void print_float(float val) {
    printf("%f\n", val);
}

void print_double(double val) {
    printf("%f\n", val);
}

void print_ptr(void* ptr) {
    printf("%p\n", ptr);
}

void print_str(const char* s) {
    if (s) {
        printf("%s\n", s);
    }
}

// --- Memory Management ---

void* shahin_malloc(int64_t size) {
    return malloc(size);
}

void shahin_free(void* ptr) {
    free(ptr);
}

// --- File I/O ---

int64_t shahin_file_write(const char* filename, const char* content) {
    if (!filename || !content) return -1;
    FILE* f = fopen(filename, "w");
    if (!f) return -1;
    size_t written = fprintf(f, "%s", content);
    fclose(f);
    return (int64_t)written;
}

char* shahin_file_read(const char* filename) {
    if (!filename) return NULL;
    FILE* f = fopen(filename, "rb");
    if (!f) return NULL;
    
    fseek(f, 0, SEEK_END);
    long size = ftell(f);
    fseek(f, 0, SEEK_SET);
    
    char* buffer = (char*)malloc(size + 1);
    if (buffer) {
        fread(buffer, 1, size, f);
        buffer[size] = '\0';
    }
    fclose(f);
    return buffer;
}

int64_t shahin_file_exists(const char* filename) {
    if (!filename) return 0;
    FILE* f = fopen(filename, "r");
    if (f) {
        fclose(f);
        return 1;
    }
    return 0;
}
