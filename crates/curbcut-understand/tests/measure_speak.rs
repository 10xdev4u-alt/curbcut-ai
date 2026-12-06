//! `Measurement::speak` must say the number it prints, with the right unit.
//!
//! The unit name used to be chosen from the raw converted value while the
//! number was printed from a value rounded to two decimals, so `1.005 m` spoke
//! as "one metres" and `-1 m` as "minus one metres". The precision was also
//! fixed at two decimals, so `0.004 m` spoke as "zero metres".

use curbcut_understand::normalize::{Measurement, MeasurementSystem, Unit};

fn metric(value: f64, unit: Unit) -> String {
    Measurement::new(value, unit).speak(MeasurementSystem::Metric)
}

#[test]
fn the_unit_name_agrees_with_the_spoken_number() {
    // 1.005 as an f64 is just below the half-way point, so two decimals round
    // to 1.00. The defect was the disagreement between the name and the
    // number, not which side of the half-way point it fell on.
    let cases = [
        (1.0, "one metre"),
        (1.005, "one metre"),
        (1.004, "one metre"),
        (0.999, "one metre"),
        (-1.0, "minus one metre"),
        (-0.999, "minus one metre"),
        (1.006, "one point zero one metres"),
        (-1.006, "minus one point zero one metres"),
        (2.5, "two point five metres"),
        (0.0, "zero metres"),
    ];
    for (value, expected) in cases {
        assert_eq!(metric(value, Unit::Metre), expected, "{value} metres");
    }
}

#[test]
fn a_small_measurement_keeps_its_digits_within_the_cap() {
    assert_eq!(
        metric(0.004, Unit::Metre),
        "zero point zero zero four metres"
    );
    assert_eq!(
        metric(-0.004, Unit::Metre),
        "minus zero point zero zero four metres"
    );
    // Two decimals already show 0.006, so the precision stays at two.
    assert_eq!(metric(0.006, Unit::Metre), "zero point zero one metres");
    // The precision stops at MAX_DECIMALS (12), so a value below 1e-12 still
    // rounds to zero. That cap is the honest limit; the guard raises the
    // precision, it does not promise infinite digits.
    assert_eq!(
        metric(1e-12, Unit::Metre),
        "zero point zero zero zero zero zero zero zero zero zero zero zero one metres"
    );
    assert_eq!(metric(1e-13, Unit::Metre), "zero metres");
}

#[test]
fn a_large_magnitude_keeps_the_integer_the_f64_holds() {
    // Above about 1.8e17, two decimals cannot be scaled inside u64, so
    // `spell_number` drops them and speaks the integer the f64 holds. Rounding
    // to two decimals first moves the value one f64 step and changes the
    // leading scale word, so the digits must be spoken from the value itself.
    assert_eq!(metric(1e21, Unit::Metre), "one sextillion metres");
    assert_eq!(
        Measurement::new(1e20, Unit::Gram).speak(MeasurementSystem::Imperial),
        "two hundred twenty quadrillion four hundred sixty-two trillion two hundred sixty-two billion one hundred eighty-four million eight hundred seventy-seven thousand five hundred sixty-eight pounds"
    );
}

#[test]
fn the_existing_speech_is_unchanged() {
    assert_eq!(metric(1.9, Unit::Kilogram), "one point nine kilograms");
    assert_eq!(metric(2.0, Unit::Kilogram), "two kilograms");
    assert_eq!(metric(1.0, Unit::Foot), "zero point three metres");
    assert_eq!(
        Measurement::new(1.0, Unit::Foot).speak(MeasurementSystem::Imperial),
        "one foot"
    );
    assert_eq!(
        Measurement::new(10.0, Unit::Celsius).speak(MeasurementSystem::Imperial),
        "fifty degrees Fahrenheit"
    );
    assert_eq!(
        Measurement::new(1.0, Unit::Celsius).speak(MeasurementSystem::Metric),
        "one degree Celsius"
    );
}
