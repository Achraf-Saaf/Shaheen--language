use crate::modules::StdlibModule;

#[test]
fn stdlib_basic_io_roundtrip() {
    let stdlib = StdlibModule;
    let tmp = std::env::temp_dir().join("shahin_stdlib_test.txt");
    let path = tmp.to_str().unwrap();
    // write
    let res = stdlib.write_string(path, "hello");
    assert!(res.is_ok());
    // read
    let read = stdlib.read_to_string(path).expect("read should succeed");
    assert_eq!(read, "hello");
}

#[test]
fn stdlib_prints_no_panic() {
    let stdlib = StdlibModule;
    // Just ensure it can print without panicking
    stdlib.println("hello world");
}
