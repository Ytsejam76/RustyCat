#[derive(Clone, Copy, Debug, Default)]
pub struct Bounds {
    pub left: u32,  // extent to the left from x
    pub right: u32, // extent to the right from x
    pub up: u32,    // extent upward from y
    pub down: u32,  // extent downward from y
}

/// Trait for items that can collide; exposes position/bounds and a default
/// collision probe matching the original throw logic.
pub(crate) trait Collidable {
    fn x(&self) -> u32;
    fn y(&self) -> u32;
    fn bounds(&self) -> Bounds;

    #[inline]
    fn collision<T>(&self, object: &T) -> bool
    where
        T: Collidable,
        Self: Sized,
    {
        self.collision_with_bounds(object, self.bounds())
    }

    #[inline]
    fn collision_with_bounds<T>(&self, object: &T, bounds: Bounds) -> bool
    where
        T: Collidable,
        Self: Sized,
    {
        let Bounds {
            left,
            right,
            up,
            down,
        } = bounds;

        let max_x = self.x().saturating_add(right);
        let min_x = self.x().saturating_sub(left);
        let max_y = self.y().saturating_add(up);
        let min_y = self.y().saturating_sub(down);

        if object.x() > max_x || object.x() < min_x || object.y() > max_y || object.y() < min_y {
            return false;
        }
        true
    }
}

/// A bare position, for collision checks against a point (e.g. the dog anchor).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    pub x: u32,
    pub y: u32,
}

impl Collidable for Point {
    fn x(&self) -> u32 {
        self.x
    }

    fn y(&self) -> u32 {
        self.y
    }

    fn bounds(&self) -> Bounds {
        Bounds::default()
    }
}

// ex:set ts=4 sw=4 et:
