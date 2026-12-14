use windows_rdl::formatter::format;

#[test]
fn attributes_are_sorted_at_each_owner() {
    let source = r#"
        #[z] #[a] mod Test {
            #[library("test.dll")] #[arch(X64)]
            extern fn Call(
                #[retval] #[out] result: *mut *mut i32,
                #[opt] #[r#in] value: i32
            ) -> #[z] #[a] i32;
            #[z] #[a] struct Outer {
                #[z] #[a] field: #[z] #[a] struct { value: u32, },
            }
        }
    "#;
    let expected = "\
#[a]
#[z]
mod Test {
    #[arch(X64)]
    #[library(\"test.dll\")]
    extern fn Call(#[out] #[retval] result: *mut *mut i32, #[in] #[opt] value: i32) -> #[a] #[z] i32;
    #[a]
    #[z]
    struct Outer {
        #[a]
        #[z]
        field: #[a] #[z] struct {
            value: u32,
        },
    }
}
";
    assert_eq!(format(source), expected);
    assert_eq!(format(expected), expected);
}

#[test]
fn repeated_attributes_keep_their_order_and_arguments() {
    let source = r#"
        #[library("z.dll")] #[arch(X64)] #[library("a.dll")] #[arch(X86)]
        extern fn Call(
            #[tag(second, 2)] #[buffer(first)]
            #[tag(second, 1)] value: *mut u8
        );
    "#;
    let expected = "\
#[arch(X64)]
#[arch(X86)]
#[library(\"z.dll\")]
#[library(\"a.dll\")]
extern fn Call(#[buffer(first)] #[tag(second, 2)] #[tag(second, 1)] value: *mut u8);
";
    assert_eq!(format(source), expected);
    assert_eq!(format(expected), expected);
}

#[test]
fn qualified_names_and_parameter_boundaries() {
    let source = "extern fn Call(#[Z::A(2, 1)] #[A::Z] #[A::A] first: i32, \
                  #[retval] #[out] second: *mut *mut i32);";
    assert_eq!(
        format(source),
        "extern fn Call(#[A::A] #[A::Z] #[Z::A(2, 1)] first: i32, \
         #[out] #[retval] second: *mut *mut i32);\n"
    );
    assert_eq!(
        format("extern fn Call(#[retval] #[out] value: *mut *mut i32);"),
        format("extern fn Call(#[out] #[retval] value: *mut *mut i32);")
    );
}

#[test]
fn delimiterless_groups_are_formatted_inline() {
    use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

    let group = |source: &str| {
        let stream: TokenStream = source.parse().unwrap();
        TokenTree::Group(Group::new(Delimiter::None, stream))
    };

    let field = group("value: u32,");
    let body: TokenStream = [field].into_iter().collect();
    let mut tokens: TokenStream = "struct Test".parse().unwrap();
    tokens.extend([TokenTree::Group(Group::new(Delimiter::Brace, body))]);
    let tokens: TokenStream = [TokenTree::Group(Group::new(Delimiter::None, tokens))]
        .into_iter()
        .chain([group("const X: i32 = 1;")])
        .collect();

    let expected = "\
struct Test {
    value: u32,
}
const X: i32 = 1;
";
    assert_eq!(windows_rdl::formatter::format_tokens(tokens), expected);

    let mut tokens: TokenStream = "#[z]".parse().unwrap();
    tokens.extend([group("#[a]")]);
    tokens.extend("struct S {}".parse::<TokenStream>().unwrap());
    assert_eq!(
        windows_rdl::formatter::format_tokens(tokens),
        "#[a]\n#[z]\nstruct S {}\n"
    );
}
