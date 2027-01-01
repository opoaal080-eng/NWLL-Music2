use music::personal::Parameter;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Axis {
    Pending,
    Adjust,
    Scroll,
}

// Keep the original slider even after scrolling moves another row under the finger.
pub struct ParameterDrag {
    pub key: Parameter,
    pub left: f64,
    pub width: f64,
    axis: Axis,
}

impl ParameterDrag {
    pub fn new(key: Parameter, left: f64, width: f64) -> Self {
        Self { key, left, width, axis: Axis::Pending }
    }

    pub fn resolve(&mut self, dx: f64, dy: f64, released: bool) -> Axis {
        if self.axis == Axis::Pending {
            if dy.abs() >= 8. && dy.abs() >= dx.abs() {
                self.axis = Axis::Scroll;
            } else if dx.abs() >= 8. || released {
                self.axis = Axis::Adjust;
            }
        }
        self.axis
    }
}

#[test]
fn slider_distinguishes_tap_and_drag_from_vertical_scroll() {
    use Axis::*;
    let start = || ParameterDrag::new(Parameter::Volume, 22., 276.);
    let mut drag = start();
    assert_eq!(drag.resolve(1., -4., false), Pending);
    assert_eq!(drag.resolve(3., -15., false), Scroll);
    assert_eq!(drag.resolve(40., -20., false), Scroll);
    assert_eq!(drag.resolve(0., 0., true), Scroll);
    let mut drag = start();
    assert_eq!(drag.resolve(12., -3., false), Adjust);
    assert_eq!(drag.resolve(5., 35., true), Adjust);
    assert_eq!(start().resolve(0., 1., true), Adjust);
}
