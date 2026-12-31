//! Horario semanal, en minutos desde la medianoche.

const DAY: u32 = 24 * 60;

#[derive(Debug, PartialEq)]
pub struct Active {
    /// Minutos desde que empezó el tramo actual.
    pub elapsed: u32,
    /// Minutos que le quedan.
    pub left: u32,
}

/// Tramo activo en este momento. `weekday` empieza en domingo = 0. Si `to` no es posterior
/// a `from`, el tramo termina al día siguiente y pertenece al día en que empezó.
pub fn active(days: [bool; 7], from: u32, to: u32, weekday: usize, now: u32) -> Option<Active> {
    let length = if to > from { to - from } else { to + DAY - from };
    (0..=1u32).find_map(|days_ago| {
        let started_on = (weekday + 7 - days_ago as usize) % 7;
        let elapsed = (now + days_ago * DAY).checked_sub(from)?;
        (days[started_on] && elapsed < length).then(|| Active { elapsed, left: length - elapsed })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEKDAYS: [bool; 7] = [false, true, true, true, true, true, false];

    #[test]
    fn office_hours() {
        let at = |weekday, hour: u32| active(WEEKDAYS, 9 * 60, 18 * 60, weekday, hour * 60);
        assert_eq!(at(1, 8), None);
        assert_eq!(at(1, 9), Some(Active { elapsed: 0, left: 540 }));
        assert_eq!(at(1, 17), Some(Active { elapsed: 480, left: 60 }));
        assert_eq!(at(1, 18), None);
        assert_eq!(at(0, 10), None);
    }

    #[test]
    fn overnight_belongs_to_the_day_it_started() {
        let at = |weekday, hour: u32| active(WEEKDAYS, 22 * 60, 6 * 60, weekday, hour * 60);
        assert_eq!(at(5, 23), Some(Active { elapsed: 60, left: 420 }));
        assert_eq!(at(6, 5), Some(Active { elapsed: 420, left: 60 }));
        assert_eq!(at(6, 23), None);
        assert_eq!(at(1, 5), None);
    }
}
