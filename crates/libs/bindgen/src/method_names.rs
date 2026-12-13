use super::*;

#[derive(Default)]
pub struct MethodNames {
    map: HashMap<String, u32>,
}

impl MethodNames {
    pub fn new() -> Self {
        Self {
            map: HashMap::default(),
        }
    }

    pub fn add(&mut self, method: MethodDef) -> TokenStream {
        let name = method_def_special_name(method);
        let overload = self.map.entry(name.clone()).or_insert(0);
        *overload += 1;
        Self::write_name(&name, *overload)
    }

    /// Returns the most recently assigned name in this method's overload group.
    pub fn last_name(&self, method: MethodDef) -> TokenStream {
        let name = method_def_special_name(method);
        Self::write_name(&name, self.map[&name])
    }

    fn write_name(name: &str, overload: u32) -> TokenStream {
        if overload > 1 {
            format!("{name}{overload}").parse().unwrap()
        } else {
            to_ident(name)
        }
    }
}

fn method_def_special_name(row: MethodDef) -> String {
    let name = row.name();
    if row.flags().contains(MethodAttributes::SpecialName) {
        if name.starts_with("get") {
            name[4..].to_string()
        } else if name.starts_with("put") {
            format!("Set{}", &name[4..])
        } else if name.starts_with("add") {
            name[4..].to_string()
        } else if name.starts_with("remove") {
            format!("Remove{}", &name[7..])
        } else {
            name.to_string()
        }
    } else {
        method_overload_name(row)
    }
}

/// Returns the metadata overload name, or the native name for positional overloads.
pub fn method_overload_name(row: MethodDef) -> String {
    let name = row.name();
    if let Some(attribute) = row.find_attribute("OverloadAttribute") {
        for (_, arg) in attribute.value() {
            if let Value::Utf8(overload) = arg {
                // Detect generated overload and revert back to original name.
                if let Some(suffix) = overload.strip_prefix(name)
                    && suffix.parse::<u32>().is_ok()
                {
                    return name.to_string();
                }

                return overload;
            }
        }
    }
    name.to_string()
}
