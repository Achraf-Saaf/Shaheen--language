pub struct NameSanitizer;

impl NameSanitizer {
    pub fn sanitize(name: &str) -> String {
        match name {
            "main"
            | "print_i64"
            | "print_str"
            | "read_i64"
            | "read_double"
            | "read_str"
            | "shahin_malloc"
            | "shahin_free"
            | "shahin_copy_memory"
            | "shahin_memory_copy"
            | "shahin_zero_memory"
            | "shahin_memory_equal"
            | "shahin_realloc"
            | "shahin_array_new"
            | "shahin_array_get"
            | "shahin_array_set"
            | "shahin_array_length"
            | "shahin_array_element_size"
            | "shahin_array_element_ptr"
            | "shahin_array_element_ref"
            | "shahin_array_push_move"
            | "shahin_array_free_with_drop"
            | "shahin_array_replace_move"
            | "shahin_array_take"
            | "shahin_array_remove_drop"
            | "shahin_dict_new"
            | "shahin_dict_new_owned"
            | "shahin_dict_add"
            | "shahin_dict_add_owned"
            | "shahin_dict_get"
            | "shahin_dict_contains"
            | "shahin_dict_delete"
            | "shahin_dict_count"
            | "shahin_dict_free"
            | "shahin_file_write"
            | "shahin_file_read"
            | "shahin_file_exists"
            | "shahin_strlen"
            | "shahin_string_substring"
            | "shahin_string_concat"
            | "shahin_string_empty"
            | "shahin_string_find"
            | "shahin_string_replace"
            | "shahin_string_to_number"
            | "shahin_number_to_string"
            | "shahin_get_time"
            | "shahin_str_compare"
            | "shahin_str_copy"
            | "shahin_char_at"
            | "shahin_char_to_string"
            | "shahin_string_to_double"
            | "shahin_struct_size"
            | "shahin_type_size"
            | "shahin_array_push"
            | "shahin_array_free"
            | "shahin_array2d_new"
            | "shahin_array2d_get"
            | "shahin_array2d_set"
            | "shahin_array2d_rows"
            | "shahin_array2d_cols"
            | "shahin_array2d_free"
            | "shahin_str_merge"
            | "shahin_show_error" => return name.to_string(),
            _ => {}
        }

        let mut result = String::new();
        result.push_str("w_");
        for c in name.chars() {
            if c.is_ascii_alphanumeric() || c == '_' {
                result.push(c);
            } else {
                result.push_str(&format!("x{:x}", c as u32));
            }
        }
        if result.len() > 2 && result.chars().nth(2).map_or(false, |c| c.is_ascii_digit()) {
            result.insert(2, '_');
        }
        result
    }
}
