windows_core::link!("test.dll" "system" fn Fixed(count : u32) -> u32);
windows_core::link!("test.dll" "C" fn OnlyVariadic(...) -> u32);
windows_core::link!("test.dll" "C" fn VariadicC(count : u32, ...) -> u32);
windows_core::link!("test.dll" "system" fn VariadicSystem(count : u32, ...) -> u32);
windows_core::link!("msvcrt.dll" "C" fn sprintf(buffer : *mut i8, format : *const i8, ...) -> i32);
