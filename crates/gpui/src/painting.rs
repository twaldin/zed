use crate::{
    AtlasKey, Bounds, ContentMask, MonochromeSprite, PaintedPath, Point, PolychromeSprite, Quad,
    ScaledPixels, Scene, Shadow, SubpixelSprite, TransformationMatrix, Underline, point, size,
};
use std::{
    ops::{Deref, Range},
    rc::Rc,
};

/// What elements painted in one frame, to be painted again in later frames without them, at another
/// place and at another size. It is made by [`Window::record`](crate::Window::record) and painted by
/// [`Window::paint_again`](crate::Window::paint_again).
#[derive(Clone)]
pub struct Painting(pub(crate) Rc<Painted>);

/// A primitive that is drawn by its order, with those that share its texture together.
pub(crate) trait Ordered: Copy {
    /// Its order, and then its texture.
    fn key(&self) -> u64;

    /// This in a painting that goes to `placement`, above the order `below`, or nothing if none of it is
    /// `within`.
    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self>;
}

impl Ordered for Shadow {
    fn key(&self) -> u64 {
        (self.order as u64) << 32
    }

    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self> {
        let content_mask = placement.mask(self.content_mask, within);
        if content_mask.bounds.is_empty() {
            return None;
        }
        Some(Self {
            order: below + self.order,
            content_mask,
            blur_radius: placement.length(self.blur_radius),
            bounds: placement.bounds(self.bounds),
            corner_radii: self.corner_radii.map(|radius| placement.length(*radius)),
            shape_bounds: placement.bounds(self.shape_bounds),
            shape_corner_radii: self
                .shape_corner_radii
                .map(|radius| placement.length(*radius)),
            ..*self
        })
    }
}

impl Ordered for Quad {
    fn key(&self) -> u64 {
        (self.order as u64) << 32
    }

    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self> {
        let content_mask = placement.mask(self.content_mask, within);
        let bounds = placement.whole_bounds(self.bounds);
        if bounds.intersect(&content_mask.bounds).is_empty() {
            return None;
        }
        Some(Self {
            order: below + self.order,
            content_mask,
            bounds,
            corner_radii: self.corner_radii.map(|radius| placement.length(*radius)),
            border_widths: self.border_widths.map(|width| placement.line(*width)),
            ..*self
        })
    }
}

impl Ordered for Underline {
    fn key(&self) -> u64 {
        (self.order as u64) << 32
    }

    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self> {
        let content_mask = placement.mask(self.content_mask, within);
        let bounds = placement.whole_bounds(self.bounds);
        if bounds.intersect(&content_mask.bounds).is_empty() {
            return None;
        }
        Some(Self {
            order: below + self.order,
            content_mask,
            bounds,
            thickness: placement.line(self.thickness),
            ..*self
        })
    }
}

impl Ordered for MonochromeSprite {
    fn key(&self) -> u64 {
        (self.order as u64) << 32 | self.tile.texture_id.index as u64
    }

    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self> {
        let content_mask = placement.mask(self.content_mask, within);
        let bounds = placement.bounds(self.bounds);
        let transformation = placement.transformation(self.transformation);
        let drawn = transformation.transform_bounds(bounds);
        if drawn.intersect(&content_mask.bounds).is_empty() {
            return None;
        }
        Some(Self {
            order: below + self.order,
            content_mask,
            bounds,
            transformation,
            ..*self
        })
    }
}

impl Ordered for SubpixelSprite {
    fn key(&self) -> u64 {
        (self.order as u64) << 32 | self.tile.texture_id.index as u64
    }

    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self> {
        let content_mask = placement.mask(self.content_mask, within);
        let bounds = placement.bounds(self.bounds);
        let transformation = placement.transformation(self.transformation);
        let drawn = transformation.transform_bounds(bounds);
        if drawn.intersect(&content_mask.bounds).is_empty() {
            return None;
        }
        Some(Self {
            order: below + self.order,
            content_mask,
            bounds,
            transformation,
            ..*self
        })
    }
}

impl Ordered for PolychromeSprite {
    fn key(&self) -> u64 {
        (self.order as u64) << 32 | self.tile.texture_id.index as u64
    }

    fn placed(
        &self,
        placement: &Placement,
        within: Bounds<ScaledPixels>,
        below: u32,
    ) -> Option<Self> {
        let content_mask = placement.mask(self.content_mask, within);
        let bounds = placement.bounds(self.bounds);
        if bounds.intersect(&content_mask.bounds).is_empty() {
            return None;
        }
        Some(Self {
            order: below + self.order,
            content_mask,
            bounds,
            corner_radii: self.corner_radii.map(|radius| placement.length(*radius)),
            ..*self
        })
    }
}

/// Primitives in the order that they are drawn in, and which of them share a place in it.
pub(crate) struct Sorted<T> {
    primitives: Vec<T>,
    pub(crate) runs: Vec<(u64, Range<u32>)>,
}

impl<T: Ordered> Sorted<T> {
    fn new(primitives: Vec<T>) -> Self {
        let runs = runs_of(&primitives).collect();
        Self { primitives, runs }
    }
}

impl<T> Deref for Sorted<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.primitives
    }
}

/// The primitives of each place in the order of `sorted`.
pub(crate) fn runs_of<T: Ordered>(sorted: &[T]) -> impl Iterator<Item = (u64, Range<u32>)> + '_ {
    let mut end = 0;
    sorted
        .chunk_by(|one, next| one.key() == next.key())
        .map(move |run| {
            let start = end;
            end += run.len() as u32;
            (run[0].key(), start..end)
        })
}

/// The primitives of a finished scene, sorted by their order.
pub(crate) struct Painted {
    /// Where they were painted.
    pub(crate) bounds: Bounds<ScaledPixels>,
    /// The highest order that a primitive has.
    pub(crate) orders: u32,
    pub(crate) shadows: Sorted<Shadow>,
    pub(crate) quads: Sorted<Quad>,
    pub(crate) paths: Vec<PaintedPath>,
    pub(crate) underlines: Sorted<Underline>,
    pub(crate) monochrome_sprites: Sorted<MonochromeSprite>,
    pub(crate) subpixel_sprites: Sorted<SubpixelSprite>,
    pub(crate) polychrome_sprites: Sorted<PolychromeSprite>,
    /// The images among the sprites, which can leave the atlas.
    pub(crate) images: Vec<AtlasKey>,
    /// How often the atlas had been cleared.
    pub(crate) clears: usize,
}

impl Painting {
    /// How many bytes the primitives take.
    pub fn bytes(&self) -> usize {
        let Painted {
            shadows,
            quads,
            paths,
            underlines,
            monochrome_sprites,
            subpixel_sprites,
            polychrome_sprites,
            ..
        } = &*self.0;
        size_of_val(&shadows[..])
            + size_of_val(&quads[..])
            + size_of_val(&paths[..])
            + size_of_val(&underlines[..])
            + size_of_val(&monochrome_sprites[..])
            + size_of_val(&subpixel_sprites[..])
            + size_of_val(&polychrome_sprites[..])
    }
}

impl Painted {
    /// Takes the primitives of a finished `scene`, which keeps the rest for another one.
    pub(crate) fn take(
        scene: &mut Scene,
        bounds: Bounds<ScaledPixels>,
        images: Vec<AtlasKey>,
        clears: usize,
    ) -> Self {
        let mut orders = 0;
        // They stay for many frames, so without room for more.
        macro_rules! take {
            ($list:ident) => {{
                let mut list = std::mem::take(&mut scene.$list);
                list.shrink_to_fit();
                orders = orders.max(list.last().map_or(0, |primitive| primitive.order));
                list
            }};
        }
        let mut painted = Self {
            bounds,
            orders: 0,
            shadows: Sorted::new(take!(shadows)),
            quads: Sorted::new(take!(quads)),
            paths: take!(paths),
            underlines: Sorted::new(take!(underlines)),
            monochrome_sprites: Sorted::new(take!(monochrome_sprites)),
            subpixel_sprites: Sorted::new(take!(subpixel_sprites)),
            polychrome_sprites: Sorted::new(take!(polychrome_sprites)),
            images,
            clears,
        };
        painted.orders = orders;
        painted
    }
}

/// Where a [`Painting`] goes: each point of it is multiplied by `scale`, and then moved by `offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) offset: Point<f32>,
    pub(crate) scale: f32,
}

impl Placement {
    pub(crate) const IN_PLACE: Self = Self {
        offset: Point { x: 0., y: 0. },
        scale: 1.,
    };

    /// Takes what is in `from` to `to`, as wide as that.
    pub(crate) fn between(from: Bounds<ScaledPixels>, to: Bounds<ScaledPixels>) -> Self {
        let scale = if from.size == to.size {
            1.
        } else {
            to.size.width / from.size.width
        };
        Self {
            offset: point(
                to.origin.x.0 - from.origin.x.0 * scale,
                to.origin.y.0 - from.origin.y.0 * scale,
            ),
            scale,
        }
    }

    /// Where what `first` places goes with this.
    pub(crate) fn after(&self, first: Self) -> Self {
        Self {
            offset: self.point(first.offset),
            scale: self.scale * first.scale,
        }
    }

    pub(crate) fn point(&self, at: Point<f32>) -> Point<f32> {
        point(
            at.x * self.scale + self.offset.x,
            at.y * self.scale + self.offset.y,
        )
    }

    pub(crate) fn vector(&self, by: Point<f32>) -> Point<f32> {
        point(by.x * self.scale, by.y * self.scale)
    }

    pub(crate) fn length(&self, length: ScaledPixels) -> ScaledPixels {
        length * self.scale
    }

    pub(crate) fn bounds(&self, bounds: Bounds<ScaledPixels>) -> Bounds<ScaledPixels> {
        Bounds {
            origin: self.point(bounds.origin.map(|at| at.0)).map(ScaledPixels),
            size: bounds.size.map(|side| side * self.scale),
        }
    }

    /// Whole pixels, and at least one, so that no line is lost.
    pub(crate) fn whole_bounds(&self, bounds: Bounds<ScaledPixels>) -> Bounds<ScaledPixels> {
        let placed = self.bounds(bounds);
        if self.scale == 1. {
            return placed;
        }
        let side = |start: ScaledPixels, length: ScaledPixels| {
            let from = start.0.round();
            let to = (start + length).0.round();
            let least = if length.0 > 0. { 1. } else { 0. };
            (ScaledPixels(from), ScaledPixels((to - from).max(least)))
        };
        let (x, width) = side(placed.origin.x, placed.size.width);
        let (y, height) = side(placed.origin.y, placed.size.height);
        Bounds {
            origin: point(x, y),
            size: size(width, height),
        }
    }

    pub(crate) fn line(&self, width: ScaledPixels) -> ScaledPixels {
        if self.scale == 1. || width.0 == 0. {
            width
        } else {
            ScaledPixels((width.0 * self.scale).round().max(1.))
        }
    }

    pub(crate) fn mask(
        &self,
        mask: ContentMask<ScaledPixels>,
        within: Bounds<ScaledPixels>,
    ) -> ContentMask<ScaledPixels> {
        ContentMask {
            bounds: self.whole_bounds(mask.bounds).intersect(&within),
        }
    }

    pub(crate) fn transformation(&self, matrix: TransformationMatrix) -> TransformationMatrix {
        let [[a, b], [c, d]] = matrix.rotation_scale;
        if matrix == TransformationMatrix::unit() {
            return matrix;
        }
        let [x, y] = matrix.translation;
        let offset = self.offset;
        TransformationMatrix {
            rotation_scale: matrix.rotation_scale,
            translation: [
                x * self.scale + offset.x - (a * offset.x + b * offset.y),
                y * self.scale + offset.y - (c * offset.x + d * offset.y),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<ScaledPixels> {
        Bounds {
            origin: point(ScaledPixels(x), ScaledPixels(y)),
            size: size(ScaledPixels(width), ScaledPixels(height)),
        }
    }

    fn quad(bounds: Bounds<ScaledPixels>, width: f32) -> Quad {
        Quad {
            bounds,
            content_mask: ContentMask { bounds },
            // Marks the quad.
            corner_radii: crate::Corners::all(ScaledPixels(width)),
            ..Default::default()
        }
    }

    /// A card of 40 by 20 with a box in it, painted at `[100, 50]`.
    fn card() -> Rc<Painted> {
        let mut scene = Scene::default();
        scene.insert_primitive(quad(area(100., 50., 40., 20.), 1.));
        scene.insert_primitive(quad(area(110., 55., 10., 1.), 2.));
        scene.finish();
        let bounds = area(100., 50., 40., 20.);
        Rc::new(Painted::take(&mut scene, bounds, Vec::new(), 0))
    }

    fn marks(scene: &mut Scene) -> Vec<(f32, Bounds<ScaledPixels>)> {
        scene.finish();
        let quads = scene.quads.iter();
        quads
            .map(|quad| (quad.corner_radii.top_left.0, quad.bounds))
            .collect()
    }

    #[test]
    fn a_painting_is_over_what_was_there_and_under_what_comes_after() {
        let card = card();
        let all = ContentMask {
            bounds: area(0., 0., 500., 500.),
        };
        let mut scene = Scene::default();
        scene.insert_primitive(quad(area(0., 0., 300., 300.), 7.));
        for x in [200., 10.] {
            let placement = Placement::between(card.bounds, area(x, 5., 40., 20.));
            scene.insert_painting(card.clone(), placement, all);
        }
        scene.insert_primitive(quad(area(5., 5., 20., 20.), 9.));

        let mut again = Scene::default();
        again.replay(0..scene.len(), &scene);
        for scene in [&mut scene, &mut again] {
            assert_eq!(
                marks(scene),
                [
                    (7., area(0., 0., 300., 300.)),
                    (1., area(200., 5., 40., 20.)),
                    (2., area(210., 10., 10., 1.)),
                    (1., area(10., 5., 40., 20.)),
                    (2., area(20., 10., 10., 1.)),
                    (9., area(5., 5., 20., 20.)),
                ]
            );
        }
    }

    #[test]
    fn a_painting_shrinks_without_losing_a_line_and_leaves_out_what_is_cut_off() {
        let card = card();
        let mut scene = Scene::default();
        let placement = Placement::between(card.bounds, area(30., 10., 10., 5.));
        let left = ContentMask {
            bounds: area(0., 0., 32., 500.),
        };
        scene.insert_painting(card.clone(), placement, left);
        assert_eq!(marks(&mut scene), [(0.25, area(30., 10., 10., 5.))]);

        let all = ContentMask {
            bounds: area(0., 0., 500., 500.),
        };
        let mut scene = Scene::default();
        scene.insert_painting(card, placement, all);
        // From 32.5 to 35, and a quarter of a pixel high.
        assert_eq!(marks(&mut scene)[1], (0.5, area(33., 11., 2., 1.)));
    }
}
