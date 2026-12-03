//! The fuzz target `gotmpl_template`: `podcrates_fuzz::targets::gotmpl_template` says what it checks.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| podcrates_fuzz::targets::gotmpl_template(data));
