/// Evaluates target PWM percentage (0..=100) for a given temperature and curve preset.
pub fn evaluate_curve(max_temp: f32, preset: &str, custom_points: &[(i32, i32)]) -> u8 {
    match preset {
        "Quiet" => {
            if max_temp < 40.0 {
                20
            } else if max_temp < 60.0 {
                35
            } else if max_temp < 75.0 {
                55
            } else {
                75
            }
        }
        "Balanced" => {
            if max_temp < 40.0 {
                30
            } else if max_temp < 60.0 {
                50
            } else if max_temp < 75.0 {
                75
            } else {
                90
            }
        }
        "Turbo" => {
            if max_temp < 40.0 {
                50
            } else if max_temp < 60.0 {
                80
            } else {
                100
            }
        }
        _ => interpolate_points(max_temp, custom_points),
    }
}

/// Piecewise-linear interpolation across sorted (temperature_c, pwm_pct) points.
fn interpolate_points(temp: f32, points: &[(i32, i32)]) -> u8 {
    if points.is_empty() {
        return ((temp - 30.0) * 2.0).clamp(20.0, 100.0) as u8;
    }

    let mut sorted = points.to_vec();
    sorted.sort_by_key(|(t, _)| *t);

    if temp <= sorted[0].0 as f32 {
        return sorted[0].1.clamp(0, 100) as u8;
    }
    let last = sorted[sorted.len() - 1];
    if temp >= last.0 as f32 {
        return last.1.clamp(0, 100) as u8;
    }

    for pair in sorted.windows(2) {
        let (t0, p0) = (pair[0].0 as f32, pair[0].1 as f32);
        let (t1, p1) = (pair[1].0 as f32, pair[1].1 as f32);
        if temp >= t0 && temp <= t1 {
            if (t1 - t0).abs() < f32::EPSILON {
                return p1.clamp(0.0, 100.0) as u8;
            }
            let ratio = (temp - t0) / (t1 - t0);
            let pwm = p0 + ratio * (p1 - p0);
            return pwm.round().clamp(0.0, 100.0) as u8;
        }
    }

    last.1.clamp(0, 100) as u8
}

/// Stateful auto fan curve controller with downward temperature hysteresis to avoid oscillation.
#[derive(Debug, Default)]
pub struct FanCurveController {
    last_pwm: Option<u8>,
    peak_temp_for_step: f32,
    hysteresis_c: f32,
}

impl FanCurveController {
    /// Creates a new controller with a 2.0°C downward hysteresis deadband.
    pub fn new(hysteresis_c: f32) -> Self {
        Self {
            last_pwm: None,
            peak_temp_for_step: 0.0,
            hysteresis_c: hysteresis_c.max(0.0),
        }
    }

    /// Resets cached state (for example after switching profiles).
    pub fn reset(&mut self) {
        self.last_pwm = None;
        self.peak_temp_for_step = 0.0;
    }

    /// Updates the controller and returns the stabilized PWM percentage.
    pub fn update(&mut self, max_temp: f32, preset: &str, custom_points: &[(i32, i32)]) -> u8 {
        let desired = evaluate_curve(max_temp, preset, custom_points);
        match self.last_pwm {
            None => {
                self.last_pwm = Some(desired);
                self.peak_temp_for_step = max_temp;
                desired
            }
            Some(prev) if desired > prev => {
                // Ramp up immediately when temperature rises
                self.last_pwm = Some(desired);
                self.peak_temp_for_step = max_temp;
                desired
            }
            Some(prev) if desired < prev => {
                // Only step down once temperature drops below hysteresis threshold
                if max_temp <= self.peak_temp_for_step - self.hysteresis_c {
                    self.last_pwm = Some(desired);
                    self.peak_temp_for_step = max_temp;
                    desired
                } else {
                    prev
                }
            }
            Some(prev) => {
                if max_temp > self.peak_temp_for_step {
                    self.peak_temp_for_step = max_temp;
                }
                prev
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_curves_match_thresholds() {
        assert_eq!(evaluate_curve(35.0, "Quiet", &[]), 20);
        assert_eq!(evaluate_curve(55.0, "Quiet", &[]), 35);
        assert_eq!(evaluate_curve(70.0, "Balanced", &[]), 75);
        assert_eq!(evaluate_curve(80.0, "Turbo", &[]), 100);
    }

    #[test]
    fn custom_curve_interpolates_linearly() {
        let pts = vec![(30, 20), (50, 60), (80, 100)];
        assert_eq!(evaluate_curve(25.0, "Custom", &pts), 20);
        assert_eq!(evaluate_curve(40.0, "Custom", &pts), 40);
        assert_eq!(evaluate_curve(90.0, "Custom", &pts), 100);
    }

    #[test]
    fn hysteresis_prevents_immediate_drop() {
        let mut ctrl = FanCurveController::new(2.0);
        assert_eq!(ctrl.update(61.0, "Balanced", &[]), 75);
        // Dropping 1°C should hold 75% instead of bouncing to 50%
        assert_eq!(ctrl.update(59.5, "Balanced", &[]), 75);
        // Dropping past 2°C deadband allows stepping down
        assert_eq!(ctrl.update(58.5, "Balanced", &[]), 50);
    }
}
