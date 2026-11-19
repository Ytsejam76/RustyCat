#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenMetrics {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) bytes_per_line: usize,
    pub(crate) words_per_line: usize,
    pub(crate) plane_offset: usize,
    pub(crate) plane_offset_words: usize,
    pub(crate) plane_size: usize,
    pub(crate) framebuffer_size: usize,
    pub(crate) center_x: usize,
    pub(crate) text_width: usize,
    pub(crate) text_height: usize,
    pub(crate) bytes_per_pixel: usize,
    pub(crate) mid_plane_0: usize,
    pub(crate) mid_plane_1: usize,
    pub(crate) visible_plane_bytes: usize,
    pub(crate) visible_plane_words: usize,
}

impl ScreenMetrics {
    pub(crate) const fn new(
        width: usize,
        height: usize,
        plane_offset: usize,
        mid_plane_0: usize,
        mid_plane_1: usize,
        text_width: usize,
        text_height: usize,
        bytes_per_pixel: usize,
    ) -> Self {
        let bytes_per_line = width / 4;
        let words_per_line = bytes_per_line / 2;
        let plane_offset_words = plane_offset / 2;
        let plane_size = plane_offset;
        let framebuffer_size = plane_offset * 2;
        let center_x = width / 2;
        let visible_plane_bytes = bytes_per_line * (height / 2);
        let visible_plane_words = visible_plane_bytes / 2;

        Self {
            width,
            height,
            bytes_per_line,
            words_per_line,
            plane_offset,
            plane_offset_words,
            plane_size,
            framebuffer_size,
            center_x,
            text_width,
            text_height,
            bytes_per_pixel,
            mid_plane_0,
            mid_plane_1,
            visible_plane_bytes,
            visible_plane_words,
        }
    }
}

pub(crate) const SCREEN: ScreenMetrics =
    ScreenMetrics::new(320, 200, 0x2000, 0x1180, 0x3180, 40, 25, 4);
