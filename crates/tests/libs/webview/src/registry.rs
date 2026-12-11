use crate::fixtures::*;
use crate::harness::Harness;

pub type FixtureFn = fn(&Harness);

pub static FIXTURES: &[(&str, FixtureFn)] = &[
    (
        "Callback_CreationOutsideSta",
        callback_lifetime::creation_outside_sta,
    ),
    (
        "Callback_CreationAndFailure",
        callback_lifetime::creation_and_failure,
    ),
    (
        "Callback_NativeCaptureLifetime",
        callback_lifetime::native_capture_lifetime,
    ),
    ("Navigation_LifecycleOrder", navigation::lifecycle_order),
    ("Navigation_DocumentTitle", navigation::document_title),
    ("Navigation_DataUri", navigation::data_uri),
    (
        "Navigation_HistoryBackForward",
        navigation::history_back_forward,
    ),
    ("Navigation_Reload", navigation::reload),
    (
        "Script_ExecuteReturnsValue",
        scripting::execute_returns_value,
    ),
    ("Script_ExecuteWithResult", scripting::execute_with_result),
    ("Script_OnDocumentCreated", scripting::on_document_created),
    ("Ipc_PageToHost", ipc::page_to_host),
    ("Ipc_HostToPageRoundTrip", ipc::host_to_page_round_trip),
    ("Ipc_JsonRoundTrip", ipc::json_round_trip),
    ("DevTools_CallReturnsJson", devtools::call_returns_json),
    ("DevTools_EventReceived", devtools::event_received),
    (
        "Download_DeferredAndSubscriptions",
        download::deferred_download_and_subscriptions,
    ),
    (
        "Protocol_WebResourceServedFromMemory",
        protocol::web_resource_served_from_memory,
    ),
    (
        "Protocol_FiltersAreIndependentOfSubscriptions",
        protocol::filters_are_independent_of_subscriptions,
    ),
    (
        "Protocol_DeferredResourceResponse",
        protocol::deferred_resource_response,
    ),
    (
        "Protocol_CloseWithDeferredResource",
        protocol::close_with_deferred_resource,
    ),
    (
        "Protocol_VirtualHostServesFolder",
        protocol::virtual_host_serves_folder,
    ),
    (
        "Protocol_NavigateWithRequestPost",
        protocol::navigate_with_request_post,
    ),
    ("Cookie_AddAndGet", cookies::add_and_get),
    ("Cookie_AddThenDeleteAll", cookies::add_then_delete_all),
    ("Controller_ZoomRoundTrip", controller::zoom_round_trip),
    ("Controller_VisibilityToggle", controller::visibility_toggle),
    (
        "Controller_BackgroundColorRoundTrip",
        controller::background_color_round_trip,
    ),
    (
        "Controller_RasterizationScaleRoundTrip",
        controller::rasterization_scale_round_trip,
    ),
    (
        "Controller_DetectMonitorScaleChanges",
        controller::detect_monitor_scale_changes_round_trip,
    ),
    (
        "Settings_DisableScriptBlocksExecution",
        settings::disable_script_blocks_execution,
    ),
    (
        "Settings_UserAgentRoundTrip",
        settings::user_agent_round_trip,
    ),
    (
        "Settings_CallerDefinedInterfaces",
        settings::caller_defined_interfaces,
    ),
    (
        "Settings_WebMessageEnabledGatesIpc",
        settings::web_message_enabled_gates_ipc,
    ),
    ("Profile_PrivateMode", profile::private_mode),
    (
        "Profile_ClearBrowsingDataCompletion",
        profile::clear_browsing_data_completion,
    ),
    (
        "Profile_ColorSchemeRoundTrip",
        profile::color_scheme_round_trip,
    ),
    (
        "Profile_DefaultDownloadFolderPath",
        profile::default_download_folder_path,
    ),
    (
        "Environment_WithOptions",
        environment::with_options_creates_environment,
    ),
    (
        "FrameworkHost_CreateAndClose",
        system_host::framework_host_creates_and_closes,
    ),
    (
        "FrameworkHost_RejectsNullParent",
        system_host::framework_host_rejects_null_parent,
    ),
    ("SystemHost_CreateAndClose", system_host::creates_and_closes),
    (
        "SystemHost_CloseDuringCreation",
        system_host::close_during_creation_cancels_and_destroys,
    ),
];
