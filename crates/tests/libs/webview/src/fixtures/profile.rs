use windows_webview::{ControllerOptions, PreferredColorScheme};
use windows_window::Window;

use crate::harness::Harness;

pub fn clear_browsing_data_completion(harness: &Harness) {
    let profile = harness.webview().profile().unwrap();
    let capture = std::rc::Rc::new(());
    let weak = std::rc::Rc::downgrade(&capture);
    let completed = Harness::complete(|handler| {
        profile.clear_browsing_data_all(move |result| {
            drop(capture);
            handler(result);
        })
    });
    harness.check("Profile_ClearCompleted", matches!(completed, Some(Ok(()))));
    harness.check("Profile_ClearCaptureReleased", weak.upgrade().is_none());
}

pub fn private_mode(harness: &Harness) {
    let Ok(window) = Window::new("selftest-private").size(640, 480).create() else {
        harness.check("Profile_Window", false);
        return;
    };

    let options = ControllerOptions::new().in_private_mode(true);
    let Some(Ok(controller)) = Harness::complete(|handler| {
        harness
            .environment()
            .create_controller_with_options_for_hwnd(window.hwnd(), &options, handler)
    }) else {
        harness.check("Profile_Controller", false);
        return;
    };

    let Ok(webview) = controller.webview() else {
        harness.check("Profile_WebView", false);
        return;
    };

    match webview.profile() {
        Ok(profile) => harness.check(
            "Profile_PrivateMode",
            profile.is_in_private_mode() == Ok(true),
        ),
        Err(_) => harness.check("Profile_PrivateMode", false),
    }

    let _ = controller.close();
}

pub fn color_scheme_round_trip(harness: &Harness) {
    let Ok(profile) = harness.webview().profile() else {
        harness.check("Profile_ColorScheme_Get", false);
        return;
    };

    let original = profile.preferred_color_scheme().unwrap();

    harness.check(
        "Profile_ColorScheme_SetDark",
        profile
            .set_preferred_color_scheme(PreferredColorScheme::Dark)
            .is_ok(),
    );
    harness.check(
        "Profile_ColorScheme_GetterDark",
        profile.preferred_color_scheme() == Ok(PreferredColorScheme::Dark),
    );
    harness.navigate_html("<!DOCTYPE html><html></html>");
    harness.check("Profile_ColorScheme_PageDark", prefers_dark(harness));

    harness.check(
        "Profile_ColorScheme_SetLight",
        profile
            .set_preferred_color_scheme(PreferredColorScheme::Light)
            .is_ok(),
    );
    harness.navigate_html("<!DOCTYPE html><html></html>");
    harness.check("Profile_ColorScheme_PageLight", !prefers_dark(harness));

    let _ = profile.set_preferred_color_scheme(original);
}

fn prefers_dark(harness: &Harness) -> bool {
    matches!(
        harness.execute_script("matchMedia('(prefers-color-scheme: dark)').matches"),
        Some(Ok(value)) if value == "true"
    )
}

pub fn default_download_folder_path(harness: &Harness) {
    let Ok(profile) = harness.webview().profile() else {
        harness.check("Profile_DownloadFolder_Get", false);
        return;
    };
    harness.check(
        "Profile_DownloadFolder_NonEmpty",
        profile
            .default_download_folder_path()
            .is_ok_and(|path| !path.is_empty()),
    );
}
