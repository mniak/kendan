#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn squared_distance(self, other: Self) -> u128 {
        let dx = i128::from(self.x) - i128::from(other.x);
        let dy = i128::from(self.y) - i128::from(other.y);
        (dx * dx + dy * dy) as u128
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Size {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }

    pub const fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}

/// A half-open rectangle. Extents are nonnegative and exclusive edges fit i32.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Rect {
    origin: Point,
    size: Size,
}

impl Rect {
    /// Panics for negative extents or unrepresentable exclusive edges.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        match Self::checked_new(x, y, width, height) {
            Some(rect) => rect,
            None => panic!("invalid or unrepresentable rectangle"),
        }
    }

    pub const fn checked_new(x: i32, y: i32, width: i32, height: i32) -> Option<Self> {
        if width < 0
            || height < 0
            || x.checked_add(width).is_none()
            || y.checked_add(height).is_none()
        {
            return None;
        }
        Some(Self {
            origin: Point::new(x, y),
            size: Size::new(width, height),
        })
    }

    /// Includes both points, normalizing their order. Returns None on overflow.
    pub fn from_inclusive_corners(first: Point, second: Point) -> Option<Self> {
        let left = first.x.min(second.x);
        let top = first.y.min(second.y);
        let width = i64::from(first.x.max(second.x)) - i64::from(left) + 1;
        let height = i64::from(first.y.max(second.y)) - i64::from(top) + 1;
        Self::checked_new(left, top, width.try_into().ok()?, height.try_into().ok()?)
    }

    pub const fn origin(self) -> Point {
        self.origin
    }
    pub const fn size(self) -> Size {
        self.size
    }
    pub const fn left(self) -> i32 {
        self.origin.x
    }
    pub const fn top(self) -> i32 {
        self.origin.y
    }
    pub const fn width(self) -> i32 {
        self.size.width
    }
    pub const fn height(self) -> i32 {
        self.size.height
    }
    pub const fn right_exclusive(self) -> i32 {
        self.origin.x + self.size.width
    }
    pub const fn bottom_exclusive(self) -> i32 {
        self.origin.y + self.size.height
    }
    pub const fn is_empty(self) -> bool {
        self.size.is_empty()
    }

    pub const fn right_inclusive(self) -> Option<i32> {
        if self.is_empty() {
            None
        } else {
            Some(self.right_exclusive() - 1)
        }
    }

    pub const fn bottom_inclusive(self) -> Option<i32> {
        if self.is_empty() {
            None
        } else {
            Some(self.bottom_exclusive() - 1)
        }
    }

    /// Midpoint of inclusive pixel edges, rounded toward zero as in QRect.
    pub fn pixel_center(self) -> Option<Point> {
        Some(Point::new(
            ((i64::from(self.left()) + i64::from(self.right_inclusive()?)) / 2) as i32,
            ((i64::from(self.top()) + i64::from(self.bottom_inclusive()?)) / 2) as i32,
        ))
    }

    pub const fn contains(self, point: Point) -> bool {
        point.x >= self.left()
            && point.x < self.right_exclusive()
            && point.y >= self.top()
            && point.y < self.bottom_exclusive()
    }

    pub fn intersection(self, other: Self) -> Option<Self> {
        let left = self.left().max(other.left());
        let top = self.top().max(other.top());
        let right = self.right_exclusive().min(other.right_exclusive());
        let bottom = self.bottom_exclusive().min(other.bottom_exclusive());
        if right <= left || bottom <= top {
            return None;
        }
        Some(Self::new(left, top, right - left, bottom - top))
    }

    pub fn translated(self, offset: Point) -> Option<Self> {
        Self::checked_new(
            self.left().checked_add(offset.x)?,
            self.top().checked_add(offset.y)?,
            self.width(),
            self.height(),
        )
    }
}
