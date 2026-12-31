//! Preferencias guardadas. Los controles de la ventana se enlazan a estas mismas claves.

use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::*;

use crate::usage::Limits;

pub const DEFAULT_MINUTES: &str = "defaultMinutes";
pub const SHOW_TIME: &str = "showTime";
pub const NUDGE_EVERY: &str = "nudgeEvery";
pub const SENSITIVITY: &str = "sensitivity";
pub const RESUME_AFTER: &str = "resumeAfter";
pub const KEEP_DISPLAY_ON: &str = "keepDisplayOn";
pub const SCHEDULE: &str = "schedule";
pub const SCHEDULE_FROM: &str = "scheduleFrom";
pub const SCHEDULE_TO: &str = "scheduleTo";
pub const STOP_ON_LOW_BATTERY: &str = "stopOnLowBattery";
pub const NOTIFY: &str = "notify";
pub const AUTO_UPDATE_CHECK: &str = "autoUpdateCheck";
const APPS: &str = "apps";

/// Clave de cada día; domingo = 0.
pub fn day_key(weekday: usize) -> String {
    format!("day{weekday}")
}

fn defaults() -> Retained<NSUserDefaults> {
    NSUserDefaults::standardUserDefaults()
}

pub fn flag(key: &str) -> bool {
    defaults().boolForKey(&NSString::from_str(key))
}

pub fn number(key: &str) -> isize {
    defaults().integerForKey(&NSString::from_str(key))
}

/// Minutos desde la medianoche de una hora guardada.
pub fn minutes(key: &str) -> u32 {
    defaults()
        .objectForKey(&NSString::from_str(key))
        .and_then(|value| value.downcast::<NSDate>().ok())
        .map_or(0, |date| minutes_of_day(&date))
}

pub fn minutes_of_day(date: &NSDate) -> u32 {
    let calendar = NSCalendar::currentCalendar();
    let part = |unit| calendar.component_fromDate(unit, date) as u32;
    part(NSCalendarUnit::Hour) * 60 + part(NSCalendarUnit::Minute)
}

/// Identificadores de las apps que deben estar abiertas para simular.
pub fn apps() -> Vec<String> {
    defaults()
        .stringArrayForKey(&NSString::from_str(APPS))
        .map(|apps| apps.iter().map(|app| app.to_string()).collect())
        .unwrap_or_default()
}

pub fn set_apps(apps: &[String]) {
    let apps: Vec<_> = apps.iter().map(|app| NSString::from_str(app)).collect();
    let apps = NSArray::from_retained_slice(&apps);
    unsafe { defaults().setObject_forKey(Some(&apps), &NSString::from_str(APPS)) };
}

pub fn limits() -> Limits {
    let (presses, moving) = match number(SENSITIVITY) {
        0 => (12, 5),
        2 => (3, 3),
        _ => (5, 3),
    };
    Limits { presses, moving, resume_after: number(RESUME_AFTER).max(1) as u32 }
}

/// Valores iniciales; no se escriben en disco hasta que alguien los cambia.
pub fn register_defaults() {
    // shortcut: las horas se guardan como instantes; al cambiar de zona horaria se desplazan.
    // Guardar minutos si alguien viaja con el horario activado.
    let calendar = NSCalendar::currentCalendar();
    let at = |hour| {
        calendar
            .dateBySettingHour_minute_second_ofDate_options(hour, 0, 0, &NSDate::now(), NSCalendarOptions(0))
            .expect("hora válida")
    };
    let mut values: Vec<(String, Retained<AnyObject>)> = [
        (DEFAULT_MINUTES, 0),
        (NUDGE_EVERY, 30),
        (SENSITIVITY, 1),
        (RESUME_AFTER, 60),
        (KEEP_DISPLAY_ON, 1),
        (NOTIFY, 1),
        (AUTO_UPDATE_CHECK, 1),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), NSNumber::new_isize(value).into()))
    .collect();
    values.push((SCHEDULE_FROM.to_string(), at(9).into()));
    values.push((SCHEDULE_TO.to_string(), at(18).into()));
    values.extend((1..=5).map(|day| (day_key(day), NSNumber::new_isize(1).into())));

    let keys: Vec<_> = values.iter().map(|(key, _)| NSString::from_str(key)).collect();
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let objects: Vec<_> = values.iter().map(|(_, value)| value.clone()).collect();
    unsafe { defaults().registerDefaults(&NSDictionary::from_retained_objects(&keys, &objects)) };
}
