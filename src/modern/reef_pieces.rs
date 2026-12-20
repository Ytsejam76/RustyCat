// The pool's reef, in the order it is drawn, back to front: one drawing for each painted layer and each sprite.
// Written by scratch/pool2/split_reef.py from the scene.

pub(super) const PIECES: &[&str] = &[
    include_str!("../../assets/modern/pool/reef/01_water-gradient.svg"),
    include_str!("../../assets/modern/pool/reef/02_water-surface.svg"),
    include_str!("../../assets/modern/pool/reef/03_pirate-ship.svg"),
    include_str!("../../assets/modern/pool/reef/04_back-sea-tree-left.svg"),
    include_str!("../../assets/modern/pool/reef/05_distant-coral-bush.svg"),
    include_str!("../../assets/modern/pool/reef/06_back-kelp-cluster.svg"),
    include_str!("../../assets/modern/pool/reef/07_back-dense-reef-bush.svg"),
    include_str!("../../assets/modern/pool/reef/08_kelp-cluster-right.svg"),
    include_str!("../../assets/modern/pool/reef/09_kelp-cluster-left.svg"),
    include_str!("../../assets/modern/pool/reef/10_back-slender-sea-tree.svg"),
    include_str!("../../assets/modern/pool/reef/11_back-sponge-coral-cluster.svg"),
    include_str!("../../assets/modern/pool/reef/12_far-blue-staghorn-coral.svg"),
    include_str!("../../assets/modern/pool/reef/13_far-coral-mound-left.svg"),
    include_str!("../../assets/modern/pool/reef/14_far-coral-ridge-right.svg"),
    include_str!("../../assets/modern/pool/reef/15_far-blue-bush-right.svg"),
    include_str!("../../assets/modern/pool/reef/16_far-staghorn-left.svg"),
    include_str!("../../assets/modern/pool/reef/17_far-coral-tree-right.svg"),
    include_str!("../../assets/modern/pool/reef/18_far-coral-tree-centre.svg"),
    include_str!("../../assets/modern/pool/reef/19_reef-trees-and-ledges.svg"),
    include_str!("../../assets/modern/pool/reef/20_right-shelf-tip.svg"),
    include_str!("../../assets/modern/pool/reef/21_shelf-coral-pink-tip.svg"),
    include_str!("../../assets/modern/pool/reef/22_shelf-coral-gold.svg"),
    include_str!("../../assets/modern/pool/reef/23_shelf-sponge-lilac.svg"),
    include_str!("../../assets/modern/pool/reef/24_dark-coral.svg"),
    include_str!("../../assets/modern/pool/reef/25_sand-floor.svg"),
    include_str!("../../assets/modern/pool/reef/26_floor-rocks-left.svg"),
    include_str!("../../assets/modern/pool/reef/27_floor-rocks-right.svg"),
    include_str!("../../assets/modern/pool/reef/28_pebbles-and-sand-details.svg"),
    include_str!("../../assets/modern/pool/reef/29_foreground-right.svg"),
    include_str!("../../assets/modern/pool/reef/30_castle-and-details.svg"),
    include_str!("../../assets/modern/pool/reef/31_foreground-left.svg"),
    include_str!("../../assets/modern/pool/reef/32_feather-fan-coral.svg"),
    include_str!("../../assets/modern/pool/reef/33_blue-branch-coral.svg"),
    include_str!("../../assets/modern/pool/reef/34_pink-branch-coral.svg"),
    include_str!("../../assets/modern/pool/reef/35_gold-branch-coral.svg"),
    include_str!("../../assets/modern/pool/reef/36_fan-coral-with-kelp.svg"),
    include_str!("../../assets/modern/pool/reef/37_lilac-tube-sponge.svg"),
    include_str!("../../assets/modern/pool/reef/38_small-blue-staghorn-coral.svg"),
    include_str!("../../assets/modern/pool/reef/39_small-brain-coral.svg"),
];

/// Drawings that several pieces use: what each is called in the pieces, and its drawing.
pub(super) const GEOMETRY: &[(&str, &str)] = &[
    (
        "geometry-back-kelp-cluster",
        include_str!("../../assets/modern/pool/reef/geometry/back-kelp-cluster.svgfrag"),
    ),
    (
        "geometry-blue-staghorn-coral",
        include_str!("../../assets/modern/pool/reef/geometry/blue-staghorn-coral.svgfrag"),
    ),
    (
        "geometry-distant-coral-tree",
        include_str!("../../assets/modern/pool/reef/geometry/distant-coral-tree.svgfrag"),
    ),
    (
        "geometry-gold-branch-coral",
        include_str!("../../assets/modern/pool/reef/geometry/gold-branch-coral.svgfrag"),
    ),
    (
        "geometry-lilac-tube-sponge",
        include_str!("../../assets/modern/pool/reef/geometry/lilac-tube-sponge.svgfrag"),
    ),
    (
        "geometry-pink-branch-coral",
        include_str!("../../assets/modern/pool/reef/geometry/pink-branch-coral.svgfrag"),
    ),
];
