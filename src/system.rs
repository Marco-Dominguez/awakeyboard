//! Servicios de macOS: batería, inicio de sesión, avisos, permiso y reinicio de la app.

use std::process::Command;

use block2::RcBlock;
use objc2::{
    class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::*;
use objc2_user_notifications::*;

const LOW_BATTERY_PERCENT: isize = 20;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> *mut AnyObject;
    fn IOPSCopyPowerSourcesList(info: *const AnyObject) -> *mut NSArray<AnyObject>;
    fn IOPSGetPowerSourceDescription(
        info: *const AnyObject,
        source: *const AnyObject,
    ) -> *const NSDictionary<NSString, AnyObject>;
}

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// Con batería y por debajo del mínimo. Una Mac sin batería nunca lo está.
pub fn low_battery() -> bool {
    unsafe {
        let Some(info) = Retained::from_raw(IOPSCopyPowerSourcesInfo()) else { return false };
        let Some(sources) = Retained::from_raw(IOPSCopyPowerSourcesList(&*info)) else { return false };
        sources.iter().any(|source| {
            let Some(description) = IOPSGetPowerSourceDescription(&*info, &*source).as_ref() else { return false };
            let text = |key: &str| {
                let value = description.objectForKey(&NSString::from_str(key))?;
                Some(value.downcast::<NSString>().ok()?.to_string())
            };
            let number = |key: &str| {
                let value = description.objectForKey(&NSString::from_str(key))?;
                Some(value.downcast::<NSNumber>().ok()?.as_isize())
            };
            text("Type").as_deref() == Some("InternalBattery")
                && text("Power Source State").as_deref() == Some("Battery Power")
                && matches!((number("Current Capacity"), number("Max Capacity")),
                            (Some(now), Some(max)) if now * 100 < max * LOW_BATTERY_PERCENT)
        })
    }
}

fn login_item() -> Retained<AnyObject> {
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}

pub fn opens_at_login() -> bool {
    let status: isize = unsafe { msg_send![&login_item(), status] };
    status == 1
}

pub fn set_opens_at_login(on: bool) -> Result<(), String> {
    let item = login_item();
    let result: Result<(), Retained<NSError>> = unsafe {
        if on { msg_send![&item, registerAndReturnError: _] } else { msg_send![&item, unregisterAndReturnError: _] }
    };
    result.map_err(|error| error.localizedDescription().to_string())
}

/// Las notificaciones solo existen dentro de una .app; el binario suelto abortaría.
fn notifications() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier().map(|_| UNUserNotificationCenter::currentNotificationCenter())
}

pub fn request_notifications() {
    if let Some(center) = notifications() {
        let done = RcBlock::new(|_: Bool, _: *mut NSError| {});
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &done);
    }
}

pub fn notify(text: &str) {
    if let Some(center) = notifications() {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str("awakeyboard se apagó"));
        content.setBody(&NSString::from_str(text));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str("stopped"),
            &content,
            None,
        );
        center.addNotificationRequest_withCompletionHandler(&request, None);
    }
}

pub fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub fn open_accessibility_settings() {
    open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
}

/// Abre la app de nuevo en cuanto termine este proceso; quien llama debe cerrarla.
pub fn reopen_after_exit() -> std::io::Result<()> {
    Command::new("/bin/sh")
        .args(["-c", "while kill -0 \"$0\" 2>/dev/null; do sleep 0.2; done; exec /usr/bin/open \"$1\""])
        .arg(std::process::id().to_string())
        .arg(NSBundle::mainBundle().bundlePath().to_string())
        .spawn()
        .map(|_| ())
}
