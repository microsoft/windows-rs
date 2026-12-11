use crate::harness::Harness;

pub fn execute_returns_value(harness: &Harness) {
    harness.check(
        "Script_Execute_NavReady",
        harness.navigate_html("<!DOCTYPE html><html></html>"),
    );

    let result = harness.execute_script("1 + 2");
    harness.check(
        "Script_Execute_Result",
        matches!(result, Some(Ok(ref value)) if value == "3"),
    );
}

pub fn execute_with_result(harness: &Harness) {
    harness.check(
        "Script_Result_NavReady",
        harness.navigate_html("<!DOCTYPE html><html></html>"),
    );
    let webview = harness.webview();
    let Some(Ok(result)) =
        Harness::complete(|handler| webview.execute_script_with_result("1 + 2", handler))
    else {
        harness.check("Script_Result_Completion", false);
        return;
    };
    harness.check(
        "Script_Result_Succeeded",
        matches!(result.succeeded(), Ok(true)),
    );
    harness.check(
        "Script_Result_Json",
        matches!(result.json(), Ok(value) if value == "3"),
    );

    let Some(Ok(result)) = Harness::complete(|handler| {
        webview.execute_script_with_result("throw new Error('selftest script exception')", handler)
    }) else {
        harness.check("Script_Exception_Completion", false);
        return;
    };
    harness.check(
        "Script_Exception_Failed",
        matches!(result.succeeded(), Ok(false)),
    );
    let Ok(Some(exception)) = result.exception() else {
        harness.check("Script_Exception_Present", false);
        return;
    };
    let Ok(message) = exception.message() else {
        harness.check("Script_Exception_Message", false);
        return;
    };
    drop(result);
    harness.check(
        "Script_Exception_Retained",
        matches!(exception.message(), Ok(retained) if retained == message
            && retained.starts_with("Error: selftest script exception")),
    );
    harness.check(
        "Script_Exception_Name",
        matches!(exception.name(), Ok(name) if name == "Error"),
    );
}

pub fn on_document_created(harness: &Harness) {
    let webview = harness.webview();
    let Some(Ok(id)) = Harness::complete(|handler| {
        webview.add_script_to_execute_on_document_created("window.__selftest = 42;", handler)
    }) else {
        harness.check("Script_DocCreated_Add", false);
        return;
    };

    harness.check(
        "Script_DocCreated_Nav",
        harness.navigate_html("<!DOCTYPE html><html></html>"),
    );

    let result = harness.execute_script("window.__selftest");
    harness.check(
        "Script_DocCreated_Value",
        matches!(result, Some(Ok(ref value)) if value == "42"),
    );

    let _ = webview.remove_script_to_execute_on_document_created(&id);
}
