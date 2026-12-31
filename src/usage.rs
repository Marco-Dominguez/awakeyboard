//! Decide si hay alguien usando la Mac o si solo fue un toque accidental.

/// Segundos que se observan a la vez (una muestra por segundo).
const WINDOW: usize = 5;

#[derive(Clone, Copy)]
pub struct Limits {
    /// Teclas o clics dentro de la ventana para considerarlo uso real.
    pub presses: u32,
    /// Segundos con movimiento o scroll dentro de la ventana para considerarlo uso real.
    /// Nuestro propio movimiento ocupa como mucho 2 muestras: nunca debe bajar de 3.
    pub moving: usize,
    /// Segundos sin tocar nada para reanudar.
    pub resume_after: u32,
}

#[derive(Default)]
pub struct Usage {
    window: [(u32, bool); WINDOW],
    next: usize,
    quiet_secs: u32,
    paused: bool,
}

impl Usage {
    /// Registra lo ocurrido en el último segundo y devuelve si hay que estar en pausa.
    pub fn sample(&mut self, presses: u32, moved: bool, limits: Limits) -> bool {
        self.window[self.next] = (presses, moved);
        self.next = (self.next + 1) % WINDOW;
        self.quiet_secs = if presses > 0 || moved { 0 } else { self.quiet_secs + 1 };

        let total: u32 = self.window.iter().map(|s| s.0).sum();
        let moving = self.window.iter().filter(|s| s.1).count();
        if total >= limits.presses || moving >= limits.moving {
            self.paused = true;
        } else if self.quiet_secs >= limits.resume_after {
            self.paused = false;
        }
        self.paused
    }

    /// Nadie ha tocado nada en toda la ventana: mover el cursor no interrumpe a nadie.
    pub fn is_quiet(&self) -> bool {
        self.quiet_secs >= WINDOW as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits { presses: 5, moving: 3, resume_after: 60 };

    #[test]
    fn accidental_touches_do_not_pause() {
        let mut usage = Usage::default();
        for second in 0..120 {
            // Un golpe a la mesa (2 s de movimiento) y un par de teclas cada 10 s.
            let bump = second % 10 < 2;
            assert!(!usage.sample(if bump { 2 } else { 0 }, bump, LIMITS));
        }
    }

    #[test]
    fn typing_or_moving_pauses() {
        let mut typing = Usage::default();
        assert!(!typing.sample(3, false, LIMITS));
        assert!(typing.sample(3, false, LIMITS));

        let mut moving = Usage::default();
        assert!(!moving.sample(0, true, LIMITS));
        assert!(!moving.sample(0, true, LIMITS));
        assert!(moving.sample(0, true, LIMITS));
    }

    #[test]
    fn is_quiet_only_after_a_full_window() {
        let mut usage = Usage::default();
        usage.sample(1, false, LIMITS);
        for _ in 0..WINDOW {
            assert!(!usage.is_quiet());
            usage.sample(0, false, LIMITS);
        }
        assert!(usage.is_quiet());
    }

    #[test]
    fn resumes_only_after_quiet_time() {
        let mut usage = Usage::default();
        assert!(usage.sample(10, true, LIMITS));
        for _ in 1..LIMITS.resume_after {
            assert!(usage.sample(0, false, LIMITS));
        }
        assert!(!usage.sample(0, false, LIMITS));
    }
}
