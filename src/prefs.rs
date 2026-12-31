//! Ventana de preferencias. Los controles se enlazan a NSUserDefaults, así que guardan solos.

use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::*;
use objc2_foundation::*;

use crate::{App, settings, system, update};

const WIDTH: f64 = 440.0;

pub struct Prefs {
    pub window: Retained<NSWindow>,
    permission: Retained<NSTextField>,
    permission_button: Retained<NSButton>,
    login: Retained<NSButton>,
    pub update_status: Retained<NSTextField>,
    pub update_button: Retained<NSButton>,
    apps: Retained<NSStackView>,
}

fn text(value: &str) -> Retained<NSString> {
    NSString::from_str(value)
}

pub fn label(mtm: MainThreadMarker, value: &str) -> Retained<NSTextField> {
    NSTextField::labelWithString(&text(value), mtm)
}

pub fn caption(mtm: MainThreadMarker, value: &str) -> Retained<NSTextField> {
    let caption = NSTextField::wrappingLabelWithString(&text(value), mtm);
    caption.setSelectable(false);
    caption.setTextColor(Some(&NSColor::secondaryLabelColor()));
    caption.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    caption
}

pub fn stack(mtm: MainThreadMarker, vertical: bool, views: &[&NSView]) -> Retained<NSStackView> {
    let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    if vertical {
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(NSLayoutAttribute::Leading);
        stack.setSpacing(10.0);
    }
    stack
}

/// Enlaza una propiedad del control a una preferencia, en ambos sentidos.
fn bind(mtm: MainThreadMarker, control: &NSObject, property: &str, key: &str) {
    let controller = NSUserDefaultsController::sharedUserDefaultsController(mtm);
    unsafe {
        control.bind_toObject_withKeyPath_options(&text(property), &controller, &text(&format!("values.{key}")), None);
    }
}

fn checkbox(mtm: MainThreadMarker, title: &str, key: &str) -> Retained<NSButton> {
    let checkbox = unsafe { NSButton::checkboxWithTitle_target_action(&text(title), None, None, mtm) };
    bind(mtm, &checkbox, "value", key);
    checkbox
}

/// Fila con su etiqueta y un menú de opciones.
fn choice(mtm: MainThreadMarker, title: &str, key: &str, options: &[(&str, isize)]) -> Retained<NSStackView> {
    let popup = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    for (name, value) in options {
        popup.addItemWithTitle(&text(name));
        if let Some(item) = popup.lastItem() {
            item.setTag(*value);
        }
    }
    popup.setAccessibilityLabel(Some(&text(title)));
    bind(mtm, &popup, "selectedTag", key);
    stack(mtm, false, &[&label(mtm, title), &popup])
}

fn time(mtm: MainThreadMarker, title: &str, key: &str) -> Retained<NSDatePicker> {
    let picker = NSDatePicker::new(mtm);
    picker.setDatePickerStyle(NSDatePickerStyle::TextFieldAndStepper);
    picker.setDatePickerElements(NSDatePickerElementFlags::HourMinute);
    picker.setAccessibilityLabel(Some(&text(title)));
    bind(mtm, &picker, "value", key);
    picker
}

fn separator(mtm: MainThreadMarker) -> Retained<NSBox> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Separator);
    line.widthAnchor().constraintEqualToConstant(WIDTH).setActive(true);
    line
}

fn app_name(bundle: &str) -> String {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&text(bundle))
        .and_then(|url| url.path())
        .map(|path| NSFileManager::defaultManager().displayNameAtPath(&path).to_string())
        .unwrap_or_else(|| bundle.to_string())
}

impl Prefs {
    pub fn new(app: &App, mtm: MainThreadMarker) -> Self {
        let button = |title: &str, action| unsafe {
            NSButton::buttonWithTitle_target_action(&text(title), Some(app as &AnyObject), Some(action), mtm)
        };

        let permission = label(mtm, "");
        let permission_button = button("Abrir ajustes de Accesibilidad…", sel!(openAccessibility:));
        let login = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &text("Abrir al iniciar sesión"),
                Some(app as &AnyObject),
                Some(sel!(loginChanged:)),
                mtm,
            )
        };
        let update_status = caption(mtm, &format!("Versión {}", update::text(update::current())));
        let update_button = button("Buscar actualizaciones", sel!(updateClicked:));
        let general = stack(mtm, true, &[
            &permission,
            &permission_button,
            &separator(mtm),
            &login,
            &checkbox(mtm, "Mostrar el tiempo restante junto al icono", settings::SHOW_TIME),
            &checkbox(mtm, "Avisar cuando se apague sola", settings::NOTIFY),
            &checkbox(mtm, "Apagar con batería por debajo de 20 %", settings::STOP_ON_LOW_BATTERY),
            &choice(mtm, "Duración del interruptor principal:", settings::DEFAULT_MINUTES, &[
                ("Sin límite", 0),
                ("15 min", 15),
                ("30 min", 30),
                ("1 h", 60),
                ("2 h", 120),
                ("4 h", 240),
                ("8 h", 480),
                ("12 h", 720),
            ]),
            &separator(mtm),
            &checkbox(mtm, "Buscar actualizaciones automáticamente", settings::AUTO_UPDATE_CHECK),
            &update_button,
            &update_status,
        ]);

        let simulation = stack(mtm, true, &[
            &choice(mtm, "Mover el cursor cada:", settings::NUDGE_EVERY, &[
                ("15 s", 15),
                ("30 s", 30),
                ("1 min", 60),
                ("2 min", 120),
                ("4 min", 240),
            ]),
            &caption(mtm, "Teams marca \"Ausente\" a los 5 minutos sin actividad."),
            &choice(mtm, "Sensibilidad de la pausa:", settings::SENSITIVITY, &[("Baja", 0), ("Media", 1), ("Alta", 2)]),
            &caption(mtm, "Alta: se pausa en cuanto empiezas a usar la Mac. Baja: ignora más toques accidentales."),
            &choice(mtm, "Reanudar después de:", settings::RESUME_AFTER, &[
                ("30 s sin uso", 30),
                ("1 min sin uso", 60),
                ("2 min sin uso", 120),
                ("5 min sin uso", 300),
            ]),
            &separator(mtm),
            &checkbox(mtm, "Mantener la pantalla encendida", settings::KEEP_DISPLAY_ON),
            &caption(
                mtm,
                "Si la pantalla se bloquea, Teams te marca ausente. Es independiente de otras apps como Vorssaint: \
                 no cambia sus ajustes ni los de macOS. Aunque la desactives, el movimiento del cursor suele \
                 mantener la pantalla encendida.",
            ),
        ]);

        let days: Vec<_> = [("Lun", 1), ("Mar", 2), ("Mié", 3), ("Jue", 4), ("Vie", 5), ("Sáb", 6), ("Dom", 0)]
            .into_iter()
            .map(|(name, day)| checkbox(mtm, name, &settings::day_key(day)))
            .collect();
        let days: Vec<&NSView> = days.iter().map(|day| &***day as &NSView).collect();
        let schedule = stack(mtm, true, &[
            &checkbox(mtm, "Encender y apagar con horario", settings::SCHEDULE),
            &stack(mtm, false, &days),
            &stack(mtm, false, &[
                &label(mtm, "De"),
                &time(mtm, "Hora de inicio", settings::SCHEDULE_FROM),
                &label(mtm, "a"),
                &time(mtm, "Hora de fin", settings::SCHEDULE_TO),
            ]),
            &caption(
                mtm,
                "Si la apagas a mano durante el horario, no vuelve a encenderse hasta el siguiente. Si la hora de fin \
                 es anterior a la de inicio, termina al día siguiente.",
            ),
        ]);

        let apps = stack(mtm, true, &[]);
        let apps_tab = stack(mtm, true, &[
            &caption(
                mtm,
                "Simular solo mientras alguna de estas apps esté abierta; si se cierran todas, awakeyboard se apaga. \
                 Con la lista vacía funciona siempre.",
            ),
            &apps,
            &button("Agregar app…", sel!(addApp:)),
        ]);

        let tabs = NSTabView::new(mtm);
        for (title, content) in
            [("General", general), ("Simulación", simulation), ("Horario", schedule), ("Apps", apps_tab)]
        {
            content.setEdgeInsets(NSEdgeInsets { top: 16.0, left: 16.0, bottom: 16.0, right: 16.0 });
            // Las explicaciones largas se ajustan al ancho en vez de ensanchar la ventana.
            for view in content.arrangedSubviews().iter() {
                view.widthAnchor().constraintLessThanOrEqualToConstant(WIDTH).setActive(true);
            }
            let page = NSView::new(mtm);
            content.setTranslatesAutoresizingMaskIntoConstraints(false);
            page.addSubview(&content);
            content.topAnchor().constraintEqualToAnchor(&page.topAnchor()).setActive(true);
            content.leadingAnchor().constraintEqualToAnchor(&page.leadingAnchor()).setActive(true);
            content.widthAnchor().constraintEqualToConstant(WIDTH + 32.0).setActive(true);
            let item = NSTabViewItem::new();
            item.setLabel(&text(title));
            item.setView(Some(&page));
            tabs.addTabViewItem(&item);
        }

        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH + 72.0, 480.0)),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&text("Preferencias de awakeyboard"));
        tabs.setFrame(NSRect::new(NSPoint::new(13.0, 10.0), NSSize::new(WIDTH + 46.0, 460.0)));
        if let Some(content) = window.contentView() {
            content.addSubview(&tabs);
        }
        window.center();

        let prefs =
            Self { window, permission, permission_button, login, update_status, update_button, apps };
        prefs.refresh(app, mtm);
        prefs
    }

    /// Actualiza lo que no vive en NSUserDefaults.
    pub fn refresh(&self, app: &App, mtm: MainThreadMarker) {
        let granted = crate::input::has_access();
        self.permission.setStringValue(&text(if granted {
            "✓ Permiso de Accesibilidad activo"
        } else {
            "⚠️ Falta el permiso de Accesibilidad para mover el cursor"
        }));
        self.permission_button.setHidden(granted);
        self.login.setState(if system::opens_at_login() { NSControlStateValueOn } else { NSControlStateValueOff });

        for row in self.apps.arrangedSubviews().iter() {
            row.removeFromSuperview();
        }
        for (index, bundle) in settings::apps().iter().enumerate() {
            let name = app_name(bundle);
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(&text("Quitar"), Some(app as &AnyObject), Some(sel!(removeApp:)), mtm)
            };
            remove.setTag(index as isize);
            remove.setAccessibilityLabel(Some(&text(&format!("Quitar {name}"))));
            self.apps.addArrangedSubview(&stack(mtm, false, &[&remove, &label(mtm, &name)]));
        }
    }
}

/// Deja elegir apps y devuelve sus identificadores.
pub fn pick_apps(mtm: MainThreadMarker) -> Vec<String> {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setAllowsMultipleSelection(true);
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&text("/Applications"))));
    panel.setPrompt(Some(&text("Agregar")));
    if panel.runModal() != NSModalResponseOK {
        return Vec::new();
    }
    // Lo que no sea una app no tiene identificador y se descarta.
    panel
        .URLs()
        .iter()
        .filter_map(|url| Some(NSBundle::bundleWithURL(&url)?.bundleIdentifier()?.to_string()))
        .collect()
}
