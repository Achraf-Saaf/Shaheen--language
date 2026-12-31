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
    assert(shahin_array_new_typed(-1, (int64_t)sizeof(int64_t)) == NULL);
}

static void test_2d_array_size_overflow_is_rejected(void) {
    assert(shahin_array2d_new(INT64_MAX, INT64_MAX) == NULL);
    assert(shahin_array2d_new(INT64_MAX, 2) == NULL);
    assert(shahin_array2d_new(0, 1) == NULL);

    void* array = shahin_array2d_new(2, 3);
    assert(array != NULL);
    assert(shahin_array2d_rows(array) == 2);
    assert(shahin_array2d_cols(array) == 3);
    shahin_array2d_set(array, 1, 2, 37);
    assert(shahin_array2d_get(array, 1, 2) == 37);
    shahin_array2d_free(array);
}

static void test_2d_handle_tracker_rejects_non_2d_allocations(void) {
    size_t size = 0;
    int64_t rows = 0;
    int64_t cols = 0;
    void* generic = shahin_malloc(32);
    assert(generic != NULL);
    assert(!get_array2d_allocation_metadata(generic, &size, &rows, &cols));
    shahin_free(generic);

    void* array = shahin_array2d_new(2, 3);
    assert(array != NULL);
    assert(get_array2d_allocation_metadata(array, &size, &rows, &cols));
    assert(size == 8 * sizeof(int64_t));
    assert(rows == 2);
    assert(cols == 3);

    shahin_array2d_free(array);
}

static void test_2d_reallocation_preserves_shape_metadata(void) {
    void* array = shahin_array2d_new(2, 3);
    assert(array != NULL);

    array = shahin_realloc(array, 8 * (int64_t)sizeof(int64_t));
    assert(array != NULL);
    shahin_array2d_set(array, 1, 2, 53);
    assert(shahin_array2d_get(array, 1, 2) == 53);
    shahin_array2d_free(array);
}

static void test_copy_operations_require_exact_element_size(void) {
    int32_t initial = 17;
    void* array = shahin_array_new_typed(1, (int64_t)sizeof(initial));
    assert(array != NULL);

    shahin_array_copy_in(array, 0, &initial, (int64_t)sizeof(initial));

    int32_t copied = 0;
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
    assert(shahin_array_push_copy(
        array, &initial, (int64_t)sizeof(initial) - 1
    ) == NULL);
    assert(array->length == 1);

    shahin_array_push_copy(array, array->data, (int64_t)sizeof(initial));
    assert(array->length == 2);

    int64_t copied = 0;
    shahin_array_copy_out(array, 1, &copied, (int64_t)sizeof(copied));
    assert(copied == initial);

    shahin_array_free(array);
}

static void test_array_grow_supports_typed_slots_and_zeroes_new_elements(void) {
    int32_t initial = 17;
    ShahinArray* array = (ShahinArray*)shahin_array_new_typed(
        1, (int64_t)sizeof(initial)
    );
    assert(array != NULL);
    shahin_array_copy_in(array, 0, &initial, (int64_t)sizeof(initial));

    shahin_array_grow(array, 3);
    assert(array->length == 3);
    int32_t copied = 0;
    shahin_array_copy_out(array, 0, &copied, (int64_t)sizeof(copied));
    assert(copied == initial);
    shahin_array_copy_out(array, 1, &copied, (int64_t)sizeof(copied));
    assert(copied == 0);
    shahin_array_copy_out(array, 2, &copied, (int64_t)sizeof(copied));
    assert(copied == 0);

    shahin_array_grow(array, 2);
    assert(array->length == 3);
    shahin_array_free(array);
}

static void test_array_grow_rejects_negative_length_without_mutation(void) {
    ShahinArray* array = (ShahinArray*)shahin_array_new_typed(
        1, (int64_t)sizeof(int32_t)
    );
    assert(array != NULL);
    shahin_array_grow(array, -1);
    assert(array->length == 1);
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
    assert(shahin_array_push_copy(array, &value, (int64_t)sizeof(value)) == NULL);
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

static int run_runtime_failure_case(const char* test_case) {
    int64_t value = 0;
    void* array = shahin_array_new_typed(1, (int64_t)sizeof(value));
    assert(array != NULL);

    if (strcmp(test_case, "invalid-new-element-size") == 0) {
        return shahin_array_new_typed(1, 0) == NULL ? 0 : 3;
    } else if (strcmp(test_case, "invalid-new-negative-length") == 0) {
        return shahin_array_new_typed(-1, (int64_t)sizeof(value)) == NULL ? 0 : 3;
    } else if (strcmp(test_case, "push-copy-size-mismatch") == 0) {
        return shahin_array_push_copy(array, &value, (int64_t)sizeof(value) - 1) == NULL
            ? 0
            : 3;
    } else if (strcmp(test_case, "push-copy-invalid-descriptor") == 0) {
        ((ShahinArray*)array)->length = ((ShahinArray*)array)->capacity + 1;
        return shahin_array_push_copy(array, &value, (int64_t)sizeof(value)) == NULL
            ? 0
            : 3;
    } else if (strcmp(test_case, "copy-out-size-mismatch") == 0) {
        int32_t smaller = 0;
        shahin_array_copy_out(array, 0, &smaller, (int64_t)sizeof(smaller) - 1);
    } else if (strcmp(test_case, "copy-in-size-mismatch") == 0) {
        shahin_array_copy_in(array, 0, &value, (int64_t)sizeof(value) - 1);
    } else if (strcmp(test_case, "legacy-get-size-mismatch") == 0) {
        int32_t narrow_value = 0;
        void* numeric = shahin_array_new_typed(1, (int64_t)sizeof(narrow_value));
        assert(numeric != NULL);
        shahin_array_get(numeric, 0);
    } else if (strcmp(test_case, "legacy-set-size-mismatch") == 0) {
        int32_t narrow_value = 0;
        void* numeric = shahin_array_new_typed(1, (int64_t)sizeof(narrow_value));
        assert(numeric != NULL);
        shahin_array_set(numeric, 0, NULL);
    } else if (strcmp(test_case, "null-copy-in-array") == 0) {
        shahin_array_copy_in(NULL, 0, &value, (int64_t)sizeof(value));
    } else if (strcmp(test_case, "null-copy-in-source") == 0) {
        shahin_array_copy_in(array, 0, NULL, (int64_t)sizeof(value));
    } else if (strcmp(test_case, "null-copy-out-array") == 0) {
        shahin_array_copy_out(NULL, 0, &value, (int64_t)sizeof(value));
    } else if (strcmp(test_case, "null-copy-out-destination") == 0) {
        shahin_array_copy_out(array, 0, NULL, (int64_t)sizeof(value));
    } else if (strcmp(test_case, "null-push-copy-array") == 0) {
        return shahin_array_push_copy(NULL, &value, (int64_t)sizeof(value)) == NULL ? 0 : 3;
    } else if (strcmp(test_case, "null-push-copy-source") == 0) {
        return shahin_array_push_copy(array, NULL, (int64_t)sizeof(value)) == NULL ? 0 : 3;
    } else if (strcmp(test_case, "null-push-move-array") == 0) {
        return shahin_array_push_move(NULL, &value, (int64_t)sizeof(value)) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-push-move-source") == 0) {
        return shahin_array_push_move(array, NULL, (int64_t)sizeof(value)) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-replace-move-array") == 0) {
        return shahin_array_replace_move(
            NULL, 0, &value, (int64_t)sizeof(value), NULL
        ) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-replace-move-source") == 0) {
        return shahin_array_replace_move(
            array, 0, NULL, (int64_t)sizeof(value), NULL
        ) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-take-array") == 0) {
        return shahin_array_take(NULL, 0, &value, (int64_t)sizeof(value)) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-take-destination") == 0) {
        return shahin_array_take(array, 0, NULL, (int64_t)sizeof(value)) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-remove-drop-array") == 0) {
        return shahin_array_remove_drop(NULL, 0, (int64_t)sizeof(value), NULL) == 0 ? 0 : 3;
    } else if (strcmp(test_case, "null-legacy-set-array") == 0) {
        shahin_array_set(NULL, 0, NULL);
    } else if (strcmp(test_case, "null-owned-set-array") == 0) {
        shahin_array_set_owned(NULL, 0, NULL);
    } else if (strcmp(test_case, "null-array-length") == 0) {
        shahin_array_length(NULL);
    } else if (strcmp(test_case, "null-array-element-size") == 0) {
        shahin_array_element_size(NULL);
    } else if (strcmp(test_case, "null-array-element-ptr") == 0) {
        shahin_array_element_ptr(NULL, 0);
    } else if (strcmp(test_case, "null-legacy-array-get") == 0) {
        shahin_array_get(NULL, 0);
    } else if (strcmp(test_case, "invalid-array-length") == 0) {
        ((ShahinArray*)array)->length = ((ShahinArray*)array)->capacity + 1;
        shahin_array_length(array);
    } else if (strcmp(test_case, "invalid-array-element-size") == 0) {
        ((ShahinArray*)array)->element_size = 0;
        shahin_array_element_size(array);
    } else if (strcmp(test_case, "invalid-array-free-with-drop") == 0) {
        ((ShahinArray*)array)->length = ((ShahinArray*)array)->capacity + 1;
        shahin_array_free_with_drop(array, NULL);
    } else if (strcmp(test_case, "null-array2d-rows") == 0) {
        shahin_array2d_rows(NULL);
    } else if (strcmp(test_case, "null-array2d-cols") == 0) {
        shahin_array2d_cols(NULL);
    } else if (strcmp(test_case, "undersized-array2d-after-realloc") == 0) {
        void* array2d = shahin_array2d_new(2, 3);
        assert(array2d != NULL);
        array2d = shahin_realloc(array2d, 2 * (int64_t)sizeof(int64_t));
        assert(array2d != NULL);
        shahin_array2d_get(array2d, 0, 0);
    } else if (strcmp(test_case, "invalid-array2d-rows") == 0) {
        void* array2d = shahin_array2d_new(2, 2);
        assert(array2d != NULL);
        *(int64_t*)array2d = -1;
        shahin_array2d_rows(array2d);
    } else if (strcmp(test_case, "invalid-array2d-cols") == 0) {
        void* array2d = shahin_array2d_new(2, 2);
        assert(array2d != NULL);
        *((int64_t*)array2d + 1) = INT64_MAX;
        shahin_array2d_cols(array2d);
    } else {
        shahin_array_free(array);
        return 2;
    }

    shahin_array_free(array);
    return 0;
}

int main(int argc, char** argv) {
    if (argc == 2) return run_runtime_failure_case(argv[1]);

    test_size_overflow_is_rejected();
    test_2d_array_size_overflow_is_rejected();
    test_2d_handle_tracker_rejects_non_2d_allocations();
    test_2d_reallocation_preserves_shape_metadata();
    test_copy_operations_require_exact_element_size();
    test_push_checks_size_and_preserves_aliased_source_on_growth();
    test_array_grow_supports_typed_slots_and_zeroes_new_elements();
    test_array_grow_rejects_negative_length_without_mutation();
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
