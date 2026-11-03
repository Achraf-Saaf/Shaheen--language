#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "../src/qamar/runtime.c"

static int drop_count;

static void drop_pointer_slot(void* slot) {
    void** value = (void**)slot;
    if (*value != NULL) {
        free(*value);
        *value = NULL;
        drop_count++;
    }
}

static void drop_pointer_value(void* value) {
    if (value != NULL) {
        free(value);
        drop_count++;
    }
}

static void test_size_overflow_is_rejected(void) {
    assert(shahin_array_new_typed(INT64_MAX, 2) == NULL);
    assert(shahin_array_new_typed(1, 0) == NULL);
    assert(shahin_array_new_typed(1, -1) == NULL);
}

static void test_copy_operations_require_exact_element_size(void) {
    int32_t initial = 17;
    void* array = shahin_array_new_typed(1, (int64_t)sizeof(initial));
    assert(array != NULL);

    shahin_array_copy_in(array, 0, &initial, (int64_t)sizeof(initial));

    int32_t copied = -1;
    shahin_array_copy_out(array, 0, &copied, (int64_t)sizeof(copied) - 1);
    assert(copied == -1);

    int64_t oversized = 99;
    shahin_array_copy_in(array, 0, &oversized, (int64_t)sizeof(oversized));
    shahin_array_copy_out(array, 0, &copied, (int64_t)sizeof(copied));
    assert(copied == initial);
    assert(shahin_array_element_ptr(array, 0) != NULL);

    shahin_array_free(array);
}

static void test_push_checks_size_and_preserves_aliased_source_on_growth(void) {
    int64_t initial = 41;
    ShahinArray* array = (ShahinArray*)shahin_array_new_typed(
        1,
        (int64_t)sizeof(initial)
    );
    assert(array != NULL);

    shahin_array_copy_in(array, 0, &initial, (int64_t)sizeof(initial));
    shahin_array_push_copy(array, &initial, (int64_t)sizeof(initial) - 1);
    assert(array->length == 1);

    shahin_array_push_copy(array, array->data, (int64_t)sizeof(initial));
    assert(array->length == 2);

    int64_t copied = 0;
    shahin_array_copy_out(array, 1, &copied, (int64_t)sizeof(copied));
    assert(copied == initial);

    shahin_array_free(array);
}

static void test_corrupt_capacity_is_rejected_before_growth(void) {
    ShahinArray* array = (ShahinArray*)shahin_array_new_typed(
        1,
        (int64_t)sizeof(int64_t)
    );
    assert(array != NULL);

    array->length = INT64_MAX;
    array->capacity = INT64_MAX;
    int64_t value = 3;
    assert(shahin_array_length(array) == 0);
    assert(shahin_array_push_copy(array, &value, (int64_t)sizeof(value)) == array);
    assert(array->length == INT64_MAX);

    array->length = 1;
    array->capacity = 1;
    shahin_array_free(array);
}

static void test_legacy_access_rejects_non_pointer_elements(void) {
    int32_t value = 23;
    void* array = shahin_array_new_typed(1, (int64_t)sizeof(value));
    assert(array != NULL);

    shahin_array_copy_in(array, 0, &value, (int64_t)sizeof(value));
    assert(shahin_array_get(array, 0) == NULL);
    shahin_array_set(array, 0, (void*)(uintptr_t)1);

    int32_t copied = 0;
    shahin_array_copy_out(array, 0, &copied, (int64_t)sizeof(copied));
    assert(copied == value);
    shahin_array_free(array);
}

static void test_untyped_drop_does_not_free_numeric_payloads(void) {
    int32_t value = 23;
    void* array = shahin_array_new_typed(1, (int64_t)sizeof(value));
    assert(array != NULL);
    shahin_array_copy_in(array, 0, &value, (int64_t)sizeof(value));

    shahin_array_drop_elements(array);
}

static void test_dictionary_drop_preserves_opaque_values(void) {
    shahin_dict_t* dict = shahin_dict_new();
    assert(dict != NULL);
    shahin_dict_add(dict, "key", (void*)(uintptr_t)1);
    assert(shahin_dict_count(dict) == 1);

    shahin_dict_free(dict);
}

static void test_array_move_replace_take_remove_and_free(void) {
    drop_count = 0;
    const int64_t element_size = (int64_t)sizeof(void*);
    void* array = shahin_array_new_typed(0, element_size);
    assert(array != NULL);

    void* first = malloc(8);
    assert(first != NULL);
    assert(shahin_array_push_move(array, &first, element_size) == 1);
    assert(first == NULL);

    void* second = malloc(8);
    assert(second != NULL);
    assert(shahin_array_push_move(array, &second, element_size) == 1);
    assert(second == NULL);

    void* third = malloc(8);
    void* third_value = third;
    assert(third != NULL);
    assert(shahin_array_push_move(array, &third, element_size) == 1);
    assert(third == NULL);

    void* replacement = malloc(8);
    assert(replacement != NULL);
    assert(shahin_array_replace_move(
        array, 0, &replacement, element_size, drop_pointer_slot
    ) == 1);
    assert(replacement == NULL);
    assert(drop_count == 1);

    void* taken = NULL;
    assert(shahin_array_take(array, 1, &taken, element_size) == 1);
    assert(taken != NULL);
    assert(*(void**)shahin_array_element_ptr(array, 1) == NULL);
    drop_pointer_value(taken);
    assert(drop_count == 2);

    assert(shahin_array_remove_drop(array, 0, element_size, drop_pointer_slot) == 1);
    assert(drop_count == 3);
    assert(shahin_array_length(array) == 2);
    assert(*(void**)shahin_array_element_ptr(array, 0) == NULL);
    assert(*(void**)shahin_array_element_ptr(array, 1) == third_value);

    shahin_array_free_with_drop(array, drop_pointer_slot);
    assert(drop_count == 4);
}

static void test_array_push_move_from_live_slot_clears_source(void) {
    drop_count = 0;
    const int64_t element_size = (int64_t)sizeof(void*);
    void* array = shahin_array_new_typed(0, element_size);
    assert(array != NULL);

    void* value = malloc(8);
    void* expected = value;
    assert(value != NULL);
    assert(shahin_array_push_move(array, &value, element_size) == 1);
    assert(value == NULL);
    assert(shahin_array_push_move(
        array, shahin_array_element_ptr(array, 0), element_size
    ) == 1);
    assert(*(void**)shahin_array_element_ptr(array, 0) == NULL);
    assert(*(void**)shahin_array_element_ptr(array, 1) == expected);

    shahin_array_free_with_drop(array, drop_pointer_slot);
    assert(drop_count == 1);
}

static void test_legacy_push_appends_pointer_value(void) {
    drop_count = 0;
    void* array = shahin_array_new(0);
    void* value = malloc(8);
    assert(array != NULL && value != NULL);

    assert(shahin_array_push(array, value) == array);
    assert(shahin_array_length(array) == 1);
    assert(shahin_array_get(array, 0) == value);

    shahin_array_free_with_drop(array, drop_pointer_slot);
    assert(drop_count == 1);
}

static void test_owned_dictionary_drops_replaced_deleted_and_remaining_values(void) {
    drop_count = 0;
    shahin_dict_t* dict = shahin_dict_new_owned(drop_pointer_value);
    assert(dict != NULL);

    void* first = malloc(8);
    void* replacement = malloc(8);
    void* removed = malloc(8);
    assert(first != NULL && replacement != NULL && removed != NULL);
    assert(shahin_dict_add_owned(dict, "first", first, drop_pointer_value) == 1);
    assert(shahin_dict_add_owned(dict, "first", replacement, drop_pointer_value) == 1);
    assert(drop_count == 1);
    assert(shahin_dict_add_owned(dict, "second", removed, drop_pointer_value) == 1);
    shahin_dict_delete(dict, "second");
    assert(drop_count == 2);

    shahin_dict_free(dict);
    assert(drop_count == 3);
}

int main(void) {
    test_size_overflow_is_rejected();
    test_copy_operations_require_exact_element_size();
    test_push_checks_size_and_preserves_aliased_source_on_growth();
    test_corrupt_capacity_is_rejected_before_growth();
    test_legacy_access_rejects_non_pointer_elements();
    test_untyped_drop_does_not_free_numeric_payloads();
    test_dictionary_drop_preserves_opaque_values();
    test_array_move_replace_take_remove_and_free();
    test_array_push_move_from_live_slot_clears_source();
    test_legacy_push_appends_pointer_value();
    test_owned_dictionary_drops_replaced_deleted_and_remaining_values();
    return 0;
}
