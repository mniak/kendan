use crate::geometry::{Point, Rect, Size};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidScale,
    InvalidSize,
    OutOfRange,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidScale => "DPR must be finite and positive",
            Self::InvalidSize => "crop dimensions must be nonnegative",
            Self::OutOfRange => "scaled geometry is not representable",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub size: Size,
    pub dpr: f64,
}

fn validate_scale(dpr: f64) -> Result<(), Error> {
    if dpr.is_finite() && dpr > 0.0 {
        Ok(())
    } else {
        Err(Error::InvalidScale)
    }
}

fn round(value: f64) -> Result<i32, Error> {
    let rounded = value.round();
    if !rounded.is_finite() || rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return Err(Error::OutOfRange);
    }
    Ok(rounded as i32)
}

/// Clamps each crop dimension independently without enlarging either one.
/// DPR is width-derived, including zero for a zero-width result. Nonpositive
/// logical dimensions preserve the crop and reported DPR without scaling.
pub fn fit_crop(cropped: Size, logical: Size, reported_dpr: f64) -> Result<Fit, Error> {
    validate_scale(reported_dpr)?;
    if cropped.width < 0 || cropped.height < 0 {
        return Err(Error::InvalidSize);
    }
    if logical.is_empty() {
        return Ok(Fit {
            size: cropped,
            dpr: reported_dpr,
        });
    }
    let budget = Size::new(
        round(f64::from(logical.width) * reported_dpr)?,
        round(f64::from(logical.height) * reported_dpr)?,
    );
    let size = Size::new(
        cropped.width.min(budget.width),
        cropped.height.min(budget.height),
    );
    Ok(Fit {
        size,
        dpr: f64::from(size.width) / f64::from(logical.width),
    })
}

pub fn to_device_pixels(logical: Rect, dpr: f64) -> Result<Rect, Error> {
    validate_scale(dpr)?;
    let left = round(f64::from(logical.left()) * dpr)?;
    let top = round(f64::from(logical.top()) * dpr)?;
    let right = round(f64::from(logical.right_exclusive()) * dpr)?;
    let bottom = round(f64::from(logical.bottom_exclusive()) * dpr)?;
    Rect::checked_new(
        left,
        top,
        right.checked_sub(left).ok_or(Error::OutOfRange)?,
        bottom.checked_sub(top).ok_or(Error::OutOfRange)?,
    )
    .ok_or(Error::OutOfRange)
}

pub fn to_device_length(logical: f64, dpr: f64) -> Result<i32, Error> {
    validate_scale(dpr)?;
    round(logical * dpr)
}

pub fn to_pixmap_point(global: Point, origin: Point, dpr: f64) -> Result<Point, Error> {
    validate_scale(dpr)?;
    Ok(Point::new(
        round((i64::from(global.x) - i64::from(origin.x)) as f64 * dpr)?,
        round((i64::from(global.y) - i64::from(origin.y)) as f64 * dpr)?,
    ))
}
