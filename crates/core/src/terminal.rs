const MIN_COLS: u16 = 1;
const MAX_COLS: u16 = 500;
const MIN_ROWS: u16 = 1;
const MAX_ROWS: u16 = 300;

fn clamp(value: f64, min: u16, max: u16) -> u16 {
    let whole = value.trunc();

    if whole.is_nan() {
        min
    } else {
        whole.clamp(f64::from(min), f64::from(max)) as u16
    }
}

/// The size of a terminal fit to a window as `(cols, rows)`, kept whole and
/// within bounds a pty accepts. Whatever a layout measures, even NaN or
/// infinity, comes back usable.
pub fn clamp_terminal_size(cols: f64, rows: f64) -> (u16, u16) {
    (
        clamp(cols, MIN_COLS, MAX_COLS),
        clamp(rows, MIN_ROWS, MAX_ROWS),
    )
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn keeps_a_size_already_in_range() {
        assert_eq!(clamp_terminal_size(80.0, 24.0), (80, 24));
    }

    #[test]
    fn keeps_every_dimension_at_least_one_cell() {
        assert_eq!(clamp_terminal_size(0.0, -5.0), (1, 1));
    }

    #[test]
    fn caps_a_size_a_window_cannot_show() {
        assert_eq!(clamp_terminal_size(9999.0, 9999.0), (500, 300));
    }

    #[test]
    fn rounds_fractions_down() {
        assert_eq!(clamp_terminal_size(80.9, 24.4), (80, 24));
    }

    #[test]
    fn falls_back_to_one_cell_for_nan() {
        assert_eq!(clamp_terminal_size(f64::NAN, f64::NAN), (1, 1));
    }

    #[test]
    fn caps_infinity() {
        assert_eq!(
            clamp_terminal_size(f64::INFINITY, f64::INFINITY),
            (500, 300)
        );
        assert_eq!(clamp_terminal_size(f64::NEG_INFINITY, -0.0), (1, 1));
    }

    fn measured() -> impl Strategy<Value = f64> {
        prop_oneof![
            any::<f64>(),
            any::<i32>().prop_map(f64::from),
            prop::sample::select(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0]),
        ]
    }

    proptest! {
        #[test]
        fn any_measurement_becomes_a_whole_size_in_bounds(cols in measured(), rows in measured()) {
            let (c, r) = clamp_terminal_size(cols, rows);

            prop_assert!((1..=500).contains(&c));
            prop_assert!((1..=300).contains(&r));
            prop_assert_eq!(clamp_terminal_size(f64::from(c), f64::from(r)), (c, r));
        }
    }
}
