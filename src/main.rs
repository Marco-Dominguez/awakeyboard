mod input;
mod prefs;
mod schedule;
mod settings;
mod system;
mod update;
mod usage;

use std::{
    cell::{Cell, OnceCell, RefCell},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use dispatch2::DispatchQueue;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::*;

use prefs::Prefs;
use update::Version;
use usage::Usage;

/// Minutos de cada botón; 0 = indefinidamente.
const CHIPS: [[(&str, isize); 4]; 2] = [
    [("15 min", 15), ("30 min", 30), ("1 h", 60), ("2 h", 120)],
    [("4 h", 240), ("8 h", 480), ("12 h", 720), ("∞", 0)],
];
/// Marca de una sesión con hora de fin ("Hasta" u horario), que no corresponde a ningún botón.
const UNTIL: isize = -1;
/// Segundos seguidos con las apps cerradas antes de apagar: tolera que una se reinicie.
const APPS_CLOSED_GRACE: u32 = 30;
const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);

struct Session {
    chip: isize,
    ends: Option<SystemTime>,
    usage: Usage,
    paused: bool,
    counters: (u32, u32),
    nudge_in: u32,
    apps_closed_secs: u32,
    timer: Retained<NSTimer>,
    keeps_display_on: bool,
    awake: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

struct Ui {
    item: Retained<NSStatusItem>,
    popover: Retained<NSPopover>,
    status: Retained<NSTextField>,
    switch: Retained<NSSwitch>,
    chips: Vec<Retained<NSButton>>,
    until: Retained<NSDatePicker>,
    permission: Retained<NSButton>,
    update: Retained<NSButton>,
}

#[derive(Default)]
struct Ivars {
    ui: OnceCell<Ui>,
    prefs: OnceCell<Prefs>,
    session: RefCell<Option<Session>>,
    /// Por qué se apagó o no pudo encenderse.
    notice: RefCell<Option<&'static str>>,
    /// Tramo del horario que el usuario apagó a mano (minuto en que empezó).
    dismissed_schedule: Cell<Option<u64>>,
    /// El permiso ya estaba concedido al abrir, así que reiniciar no arreglaría nada.
    trusted_at_launch: Cell<bool>,
    new_version: Cell<Option<Version>>,
    updating: Cell<bool>,
    update_checked: Cell<Option<Instant>>,
    drawn: RefCell<String>,
}

thread_local! {
    /// Para volver a la app desde el trabajo en segundo plano; solo existe en el hilo principal.
    static APP: OnceCell<Retained<App>> = const { OnceCell::new() };
}

/// Ejecuta `work` fuera del hilo principal y entrega su resultado a la app en él.
fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&App, T) + Send + 'static,
) {
    std::thread::spawn(move || {
        let result = work();
        DispatchQueue::main().exec_async(move || APP.with(|app| done(app.get().expect("app creada en main"), result)));
    });
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct App;

    unsafe impl NSObjectProtocol for App {}

    unsafe impl NSApplicationDelegate for App {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _: &NSNotification) {
            self.launched();
        }
    }

    unsafe impl NSPopoverDelegate for App {
        /// Sin esto seguiríamos siendo la app activa, sin ventanas, y se perdería lo que se teclee.
        #[unsafe(method(popoverDidClose:))]
        fn popover_did_close(&self, _: &NSNotification) {
            if !self.ivars().prefs.get().is_some_and(|prefs| prefs.window.isVisible()) {
                NSApplication::sharedApplication(self.mtm()).hide(None);
            }
        }
    }

    unsafe impl NSWindowDelegate for App {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _: &NSNotification) {
            NSApplication::sharedApplication(self.mtm()).hide(None);
        }
    }

    impl App {
        #[unsafe(method(togglePopover:))]
        fn toggle_popover(&self, _: Option<&AnyObject>) {
            let ui = self.ui();
            if ui.popover.isShown() {
                return ui.popover.close();
            }
            if let Some(button) = ui.item.button(self.mtm()) {
                ui.until.setDateValue(&NSDate::dateWithTimeIntervalSinceNow(3600.0));
                self.refresh();
                ui.popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), &button, NSRectEdge::MinY);
                if ui.popover.isShown() {
                    self.activate();
                }
            }
        }

        #[unsafe(method(switchChanged:))]
        fn switch_changed(&self, switch: &NSSwitch) {
            if switch.state() == NSControlStateValueOn {
                self.start_minutes(settings::number(settings::DEFAULT_MINUTES));
            } else {
                self.stop_by_user();
            }
        }

        #[unsafe(method(chipClicked:))]
        fn chip_clicked(&self, button: &NSButton) {
            let minutes = button.tag();
            if self.ivars().session.borrow().as_ref().is_some_and(|s| s.chip == minutes) {
                self.stop_by_user();
            } else {
                self.start_minutes(minutes);
            }
        }

        #[unsafe(method(untilClicked:))]
        fn until_clicked(&self, _: &NSButton) {
            let now = SystemTime::now();
            let picked = self.ui().until.dateValue().timeIntervalSinceNow();
            self.start(UNTIL, Some(now + Duration::from_secs_f64(secs_until(picked))));
        }

        #[unsafe(method(openPreferences:))]
        fn open_preferences(&self, _: Option<&AnyObject>) {
            self.show_preferences();
        }

        #[unsafe(method(openAccessibility:))]
        fn open_accessibility(&self, _: &NSButton) {
            input::request_access();
            system::open_accessibility_settings();
        }

        #[unsafe(method(loginChanged:))]
        fn login_changed(&self, checkbox: &NSButton) {
            if let Err(error) = system::set_opens_at_login(checkbox.state() == NSControlStateValueOn) {
                self.alert("No se pudo cambiar el inicio de sesión", &error);
            }
            self.refresh_preferences();
        }

        #[unsafe(method(addApp:))]
        fn add_app(&self, _: &NSButton) {
            let mut apps = settings::apps();
            for app in prefs::pick_apps(self.mtm()) {
                if !apps.contains(&app) {
                    apps.push(app);
                }
            }
            settings::set_apps(&apps);
            self.refresh_preferences();
        }

        #[unsafe(method(removeApp:))]
        fn remove_app(&self, button: &NSButton) {
            let mut apps = settings::apps();
            if (button.tag() as usize) < apps.len() {
                apps.remove(button.tag() as usize);
            }
            settings::set_apps(&apps);
            self.refresh_preferences();
        }

        #[unsafe(method(updateClicked:))]
        fn update_clicked(&self, _: &NSButton) {
            match self.ivars().new_version.get() {
                Some(version) => self.install_update(version),
                None => self.check_for_updates(true),
            }
        }

        /// Cada segundo, solo mientras está encendida.
        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) {
            self.advance();
        }

        /// Cada 20 segundos, siempre: horario, batería y actualizaciones.
        #[unsafe(method(housekeeping:))]
        fn housekeeping(&self, _: &NSTimer) {
            self.keep_house();
        }

        /// Cada 2 segundos hasta que se concede el permiso.
        #[unsafe(method(waitForAccess:))]
        fn wait_for_access(&self, timer: &NSTimer) {
            if input::has_access() {
                timer.invalidate();
                self.refresh();
                self.refresh_preferences();
            } else if input::is_trusted() && !self.ivars().trusted_at_launch.get() {
                // macOS no avisa del permiso a un proceso que ya estaba abierto.
                timer.invalidate();
                self.relaunch();
            }
        }
    }
);

/// Una hora que ya pasó hoy se entiende como la de mañana.
fn secs_until(picked: f64) -> f64 {
    picked.rem_euclid(86_400.0)
}

fn format_left(left: Duration) -> String {
    let minutes = left.as_secs().div_ceil(60);
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Si alguna de las apps elegidas está abierta; sin ninguna elegida, siempre.
fn required_app_is_open() -> bool {
    let apps = settings::apps();
    apps.is_empty()
        || apps.iter().any(|app| {
            !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(app)).is_empty()
        })
}

fn stay_awake(display: bool) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let options = if display {
        NSActivityOptions::UserInitiated | NSActivityOptions::IdleDisplaySleepDisabled
    } else {
        NSActivityOptions::UserInitiated
    };
    NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &NSString::from_str("Simulando actividad"))
}

impl App {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        unsafe { msg_send![super(this), init] }
    }

    fn ui(&self) -> &Ui {
        self.ivars().ui.get().expect("la interfaz se crea al arrancar")
    }

    fn launched(&self) {
        settings::register_defaults();
        let _ = self.ivars().ui.set(self.build_ui());
        self.refresh();
        self.every(20.0, sel!(housekeeping:)).setTolerance(5.0);
        self.keep_house();

        self.ivars().trusted_at_launch.set(input::is_trusted());
        if !input::has_access() {
            self.every(2.0, sel!(waitForAccess:));
            self.show_preferences();
        }
    }

    fn every(&self, seconds: f64, action: Sel) -> Retained<NSTimer> {
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(seconds, self, action, None, true)
        }
    }

    #[allow(deprecated)]
    fn activate(&self) {
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
    }

    fn show_preferences(&self) {
        let prefs = self.ivars().prefs.get_or_init(|| {
            let prefs = Prefs::new(self, self.mtm());
            prefs.window.setDelegate(Some(ProtocolObject::from_ref(self)));
            prefs
        });
        prefs.refresh(self, self.mtm());
        // La ventana se muestra antes de cerrar el menú: así su cierre no oculta la app.
        prefs.window.makeKeyAndOrderFront(None);
        self.ui().popover.close();
        self.activate();
    }

    fn refresh_preferences(&self) {
        if let Some(prefs) = self.ivars().prefs.get() {
            prefs.refresh(self, self.mtm());
        }
    }

    fn alert(&self, title: &str, detail: &str) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(detail));
        self.activate();
        alert.runModal();
    }

    fn relaunch(&self) {
        match system::reopen_after_exit() {
            Ok(()) => NSApplication::sharedApplication(self.mtm()).terminate(None),
            Err(error) => self.alert("Cierra y vuelve a abrir awakeyboard", &error.to_string()),
        }
    }

    fn start_minutes(&self, minutes: isize) {
        let ends = (minutes > 0).then(|| SystemTime::now() + Duration::from_secs(minutes as u64 * 60));
        self.start(minutes, ends);
    }

    /// Motivo por el que ahora no se puede simular.
    fn blocker(&self) -> Option<&'static str> {
        if !input::has_access() {
            Some("Falta el permiso de Accesibilidad.")
        } else if settings::flag(settings::STOP_ON_LOW_BATTERY) && system::low_battery() {
            Some("Batería baja: conecta la Mac para encenderla.")
        } else if !required_app_is_open() {
            Some("Ninguna de tus apps elegidas está abierta.")
        } else {
            None
        }
    }

    fn start(&self, chip: isize, ends: Option<SystemTime>) {
        self.end_session();
        let blocker = self.blocker();
        self.ivars().notice.replace(blocker);
        if blocker.is_some() {
            return self.refresh();
        }
        if settings::flag(settings::NOTIFY) {
            system::request_notifications();
        }
        let timer = self.every(1.0, sel!(tick:));
        timer.setTolerance(0.1);
        let keeps_display_on = settings::flag(settings::KEEP_DISPLAY_ON);
        *self.ivars().session.borrow_mut() = Some(Session {
            chip,
            ends,
            usage: Usage::default(),
            paused: false,
            counters: input::counters(),
            nudge_in: 0,
            apps_closed_secs: 0,
            timer,
            keeps_display_on,
            awake: stay_awake(keeps_display_on),
        });
        self.refresh();
    }

    fn end_session(&self) {
        if let Some(session) = self.ivars().session.take() {
            session.timer.invalidate();
            unsafe { NSProcessInfo::processInfo().endActivity(&session.awake) };
        }
    }

    fn stop_by_user(&self) {
        self.ivars().dismissed_schedule.set(self.active_schedule().map(|(started, _)| started));
        self.ivars().notice.take();
        self.end_session();
        self.refresh();
    }

    fn stop_because(&self, reason: &'static str) {
        self.end_session();
        self.ivars().notice.replace(Some(reason));
        if settings::flag(settings::NOTIFY) {
            system::notify(reason);
        }
        self.refresh();
    }

    fn advance(&self) {
        let stop = {
            let mut session = self.ivars().session.borrow_mut();
            let Some(s) = session.as_mut() else { return };
            let now = input::counters();
            let presses = now.0.wrapping_sub(s.counters.0);
            let moved = now.1 != s.counters.1;
            s.counters = now;
            s.paused = s.usage.sample(presses, moved, settings::limits());

            let display = settings::flag(settings::KEEP_DISPLAY_ON);
            if display != s.keeps_display_on {
                let old = std::mem::replace(&mut s.awake, stay_awake(display));
                unsafe { NSProcessInfo::processInfo().endActivity(&old) };
                s.keeps_display_on = display;
            }

            s.apps_closed_secs = if required_app_is_open() { 0 } else { s.apps_closed_secs + 1 };
            if s.ends.is_some_and(|ends| ends <= SystemTime::now()) {
                Some("Terminó el tiempo elegido.")
            } else if s.apps_closed_secs >= APPS_CLOSED_GRACE {
                Some("Se cerraron todas tus apps elegidas.")
            } else {
                if s.paused {
                    s.nudge_in = 0;
                } else if s.nudge_in == 0 && s.usage.is_quiet() && !input::modifiers_held() {
                    input::nudge_mouse();
                    s.nudge_in = settings::number(settings::NUDGE_EVERY).max(5) as u32;
                }
                s.nudge_in = s.nudge_in.saturating_sub(1);
                None
            }
        };
        match stop {
            Some(reason) => self.stop_because(reason),
            None => self.refresh(),
        }
    }

    /// Minuto en que empezó el tramo actual del horario y cuándo termina.
    fn active_schedule(&self) -> Option<(u64, SystemTime)> {
        if !settings::flag(settings::SCHEDULE) {
            return None;
        }
        let date = NSDate::now();
        let weekday = NSCalendar::currentCalendar().component_fromDate(NSCalendarUnit::Weekday, &date) as usize - 1;
        let active = schedule::active(
            std::array::from_fn(|day| settings::flag(&settings::day_key(day))),
            settings::minutes(settings::SCHEDULE_FROM),
            settings::minutes(settings::SCHEDULE_TO),
            weekday,
            settings::minutes_of_day(&date),
        )?;
        let minute = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 60;
        let ends = UNIX_EPOCH + Duration::from_secs((minute + active.left as u64) * 60);
        Some((minute - active.elapsed as u64, ends))
    }

    fn keep_house(&self) {
        let ivars = self.ivars();
        let running = ivars.session.borrow().is_some();
        if running {
            if settings::flag(settings::STOP_ON_LOW_BATTERY) && system::low_battery() {
                self.stop_because("Batería por debajo de 20 %.");
            }
        } else if let Some((started, ends)) = self.active_schedule()
            && ivars.dismissed_schedule.get() != Some(started)
            && self.blocker().is_none()
        {
            self.start(UNTIL, Some(ends));
        }

        if settings::flag(settings::AUTO_UPDATE_CHECK)
            && ivars.update_checked.get().is_none_or(|checked| checked.elapsed() >= UPDATE_CHECK_EVERY)
        {
            self.check_for_updates(false);
        }
    }

    fn update_status(&self, text: &str) {
        if let Some(prefs) = self.ivars().prefs.get() {
            prefs.update_status.setStringValue(&NSString::from_str(text));
            prefs.update_button.setEnabled(!self.ivars().updating.get());
            prefs.update_button.setTitle(&NSString::from_str(&match self.ivars().new_version.get() {
                Some(version) => format!("Actualizar a {}", update::text(version)),
                None => "Buscar actualizaciones".to_string(),
            }));
        }
        self.refresh();
    }

    fn check_for_updates(&self, manual: bool) {
        if self.ivars().updating.replace(true) {
            return;
        }
        self.ivars().update_checked.set(Some(Instant::now()));
        self.update_status("Buscando actualizaciones…");
        in_background(update::latest, move |app, result| {
            app.ivars().updating.set(false);
            let current = update::current();
            let status = match result {
                Ok(Some(latest)) if latest > current => {
                    app.ivars().new_version.set(Some(latest));
                    format!("Hay una versión nueva: {}. Tienes la {}.", update::text(latest), update::text(current))
                }
                Ok(Some(_)) => format!("Tienes la versión más reciente ({}).", update::text(current)),
                Ok(None) => format!("Versión {}. Todavía no hay versiones publicadas.", update::text(current)),
                Err(error) if manual => error,
                Err(_) => format!("Versión {}", update::text(current)),
            };
            app.update_status(&status);
        });
    }

    fn install_update(&self, version: Version) {
        if self.ivars().updating.replace(true) {
            return;
        }
        self.update_status(&format!("Descargando la versión {}…", update::text(version)));
        let path = std::path::PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
        in_background(move || update::install(version, &path), |app, result| {
            app.ivars().updating.set(false);
            match result {
                Ok(()) => app.relaunch(),
                Err(error) => {
                    app.update_status(&error);
                    app.alert("No se pudo actualizar", &error);
                }
            }
        });
    }

    fn refresh(&self) {
        let Some(ui) = self.ivars().ui.get() else { return };
        let session = self.ivars().session.borrow();
        let mut time = String::new();
        let (icon, text) = match session.as_ref() {
            None => match *self.ivars().notice.borrow() {
                Some(notice) => ("keyboard", format!("Apagado. {notice}")),
                None => ("keyboard", "Apagado".to_string()),
            },
            Some(s) => {
                let left = match s.ends {
                    Some(ends) => {
                        let left = format_left(ends.duration_since(SystemTime::now()).unwrap_or_default());
                        if settings::flag(settings::SHOW_TIME) {
                            time = format!(" {left}");
                        }
                        format!("quedan {left}")
                    }
                    None => "sin límite".to_string(),
                };
                if s.paused {
                    ("pause.circle", format!("En pausa, estás usando la Mac · {left}"))
                } else {
                    ("keyboard.fill", format!("Simulando actividad · {left}"))
                }
            }
        };

        // Solo se redibuja cuando algo cambia, no en cada segundo.
        let drawn = format!("{text}{time}");
        if *self.ivars().drawn.borrow() != drawn {
            ui.status.setStringValue(&NSString::from_str(&text));
            if let Some(button) = ui.item.button(self.mtm()) {
                let label = NSString::from_str(&format!("awakeyboard: {text}"));
                button.setImage(
                    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(icon), Some(&label))
                        .as_deref(),
                );
                button.setImagePosition(NSCellImagePosition::ImageLeading);
                button.setTitle(&NSString::from_str(&time));
                button.setToolTip(Some(&label));
            }
            self.ivars().drawn.replace(drawn);
        }
        ui.switch.setState(if session.is_some() { NSControlStateValueOn } else { NSControlStateValueOff });
        for chip in &ui.chips {
            let on = session.as_ref().is_some_and(|s| s.chip == chip.tag());
            chip.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        }
        ui.permission.setHidden(input::has_access());
        match self.ivars().new_version.get() {
            Some(version) if !self.ivars().updating.get() => {
                ui.update.setTitle(&NSString::from_str(&format!("Actualizar a {}", update::text(version))));
                ui.update.setHidden(false);
            }
            _ => ui.update.setHidden(true),
        }
    }

    fn button(&self, title: &str, action: Sel) -> Retained<NSButton> {
        unsafe {
            NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(self), Some(action), self.mtm())
        }
    }

    fn build_ui(&self) -> Ui {
        let mtm = self.mtm();
        let row = |views: &[&NSView]| {
            let row = prefs::stack(mtm, false, views);
            row.setDistribution(NSStackViewDistribution::Fill);
            row
        };
        let equal_row = |views: &[&NSView]| {
            let row = prefs::stack(mtm, false, views);
            row.setDistribution(NSStackViewDistribution::FillEqually);
            row
        };

        let status = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
        status.setSelectable(false);
        let switch = NSSwitch::new(mtm);
        unsafe {
            switch.setTarget(Some(self));
            switch.setAction(Some(sel!(switchChanged:)));
        }
        switch.setAccessibilityLabel(Some(&NSString::from_str("Simular actividad")));

        let chips: Vec<_> = CHIPS
            .iter()
            .flatten()
            .map(|&(title, minutes)| {
                let chip = self.button(title, sel!(chipClicked:));
                chip.setButtonType(NSButtonType::PushOnPushOff);
                chip.setTag(minutes);
                if minutes == 0 {
                    chip.setAccessibilityLabel(Some(&NSString::from_str("Indefinidamente")));
                }
                chip
            })
            .collect();
        let chip_rows: Vec<_> = chips
            .chunks(4)
            .map(|chunk| equal_row(&chunk.iter().map(|chip| &***chip as &NSView).collect::<Vec<_>>()))
            .collect();

        let until = NSDatePicker::new(mtm);
        until.setDatePickerStyle(NSDatePickerStyle::TextFieldAndStepper);
        until.setDatePickerElements(NSDatePickerElementFlags::HourMinute);
        until.setAccessibilityLabel(Some(&NSString::from_str("Hora de término")));

        let permission = self.button("Abrir ajustes de Accesibilidad…", sel!(openAccessibility:));
        let update = self.button("", sel!(updateClicked:));
        let hint = prefs::caption(mtm, "Se pausa si usas la Mac y sigue sola cuando la dejas. Ignora los toques accidentales.");
        let quit = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str("Salir"),
                Some(&NSApplication::sharedApplication(mtm)),
                Some(sel!(terminate:)),
                mtm,
            )
        };

        let rows: [Retained<NSView>; 8] = [
            row(&[&status, &switch]).into_super(),
            permission.clone().into_super().into_super(),
            chip_rows[0].clone().into_super(),
            chip_rows[1].clone().into_super(),
            row(&[&prefs::label(mtm, "Hasta las"), &until, &self.button("Iniciar", sel!(untilClicked:))]).into_super(),
            row(&[&hint]).into_super(),
            update.clone().into_super().into_super(),
            equal_row(&[&self.button("Preferencias…", sel!(openPreferences:)), &quit]).into_super(),
        ];
        let stack = prefs::stack(mtm, true, &rows.iter().map(|row| &**row).collect::<Vec<_>>());
        stack.setEdgeInsets(NSEdgeInsets { top: 16.0, left: 16.0, bottom: 16.0, right: 16.0 });
        stack.widthAnchor().constraintEqualToConstant(320.0).setActive(true);
        for row in &rows {
            row.widthAnchor().constraintEqualToConstant(288.0).setActive(true);
        }

        let controller = NSViewController::new(mtm);
        controller.setView(&stack);
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setDelegate(Some(ProtocolObject::from_ref(self)));
        popover.setContentViewController(Some(&controller));

        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = item.button(mtm) {
            unsafe {
                button.setTarget(Some(self));
                button.setAction(Some(sel!(togglePopover:)));
            }
        }
        Ui { item, popover, status, switch, chips, until, permission, update }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("main corre en el hilo principal");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = App::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    APP.with(|slot| slot.set(delegate).ok());
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn past_hour_means_tomorrow() {
        assert_eq!(secs_until(600.0), 600.0);
        assert_eq!(secs_until(-600.0), 85_800.0);
    }

    #[test]
    fn formats_time_left() {
        assert_eq!(format_left(Duration::from_secs(61)), "2 min");
        assert_eq!(format_left(Duration::from_secs(3600)), "1 h");
        assert_eq!(format_left(Duration::from_secs(5400)), "1 h 30 min");
    }
}
