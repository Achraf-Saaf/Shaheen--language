mod common;
mod golden;

#[test]
fn golden_basic_move() {
    golden::run_golden_test("tests/golden/ownership/basic_move");
}

#[test]
fn golden_use_after_move() {
    golden::run_golden_test("tests/golden/ownership/use_after_move");
}

#[test]
fn golden_borrow_after_move() {
    golden::run_golden_test("tests/golden/ownership/borrow_after_move");
}

#[test]
fn golden_valid_move() {
    golden::run_golden_test("tests/golden/ownership/valid_move");
}

#[test]
fn golden_double_move() {
    golden::run_golden_test("tests/golden/ownership/double_move");
}

#[test]
fn golden_partial_field_move() {
    golden::run_golden_test("tests/golden/ownership/partial_field_move");
}

#[test]
fn golden_field_access_after_move() {
    golden::run_golden_test("tests/golden/ownership/field_access_after_move");
}

#[test]
fn golden_reassign_after_move() {
    golden::run_golden_test("tests/golden/ownership/reassign_after_move");
}

#[test]
fn golden_function_transfer() {
    golden::run_golden_test("tests/golden/ownership/function_transfer");
}

#[test]
fn golden_error_function_transfer() {
    golden::run_golden_test("tests/golden/ownership/error_function_transfer");
}

#[test]
fn golden_argument_read_is_legal() {
    golden::run_golden_test("tests/golden/ownership/argument_read_is_legal");
}

#[test]
fn golden_mut_borrow_move() {
    golden::run_golden_test("tests/golden/ownership/mut_borrow_move");
}
