use crate::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, PlatformAtlas,
    Instant, Point, Size, TileId,
};
use anyhow::{Result, anyhow};
use collections::HashMap;
use etagere::BucketedAtlasAllocator;
use parking_lot::Mutex;
use std::borrow::Cow;

/// Fixed texture dimensions and the per-kind count past which unused tiles are
/// evicted before another texture is made.
pub(crate) const ATLAS_TEXTURE_SIZE: i32 = 1024;
pub(crate) const MAX_TEXTURES_PER_KIND: usize = 16;

/// Per-kind count no scene may exceed. One picture over a large window alone
/// can need more than [`MAX_TEXTURES_PER_KIND`].
const TEXTURE_LIMIT_PER_KIND: usize = 64;

/// Fraction of evictable tiles released per eviction pass, which amortizes the
/// sort over many allocations.
const EVICTION_FRACTION: usize = 4;
const COLOR_IDLE_SECS: u32 = 60;
const COLOR_SWEEP_SECS: u32 = 5;

/// Pixel upload produced by [`WebAtlas::get_or_insert_with`] and consumed by
/// the renderer before it draws the next frame.
pub(crate) struct PendingUpload {
    pub texture: AtlasTextureId,
    pub bounds: Bounds<DevicePixels>,
    pub bytes: Vec<u8>,
}

/// Texture creation request for the renderer.
#[derive(Clone, Copy)]
pub(crate) struct TextureSpec {
    pub id: AtlasTextureId,
    pub size: Size<DevicePixels>,
    /// Holds a single picture, which is drawn at any size and needs mip levels.
    pub own: bool,
}

enum AtlasTexture {
    Shared { allocator: BucketedAtlasAllocator, tiles: u32 },
    /// One picture too large to share a texture.
    Own,
    /// Unoccupied slot; other texture indices remain stable.
    Vacant,
}

struct TileEntry {
    key: AtlasKey,
    tile: AtlasTile,
    /// `None` for a picture with a texture of its own.
    allocation: Option<etagere::AllocId>,
    last_used_frame: u64,
    last_drawn_second: u32,
}

#[derive(Default)]
struct KindTextures {
    textures: Vec<AtlasTexture>,
}

impl KindTextures {
    fn shared(&self) -> usize {
        self.textures
            .iter()
            .filter(|texture| matches!(texture, AtlasTexture::Shared { .. }))
            .count()
    }

    fn active(&self) -> usize {
        self.textures.iter().filter(|texture| !matches!(texture, AtlasTexture::Vacant)).count()
    }

    fn install(&mut self, texture: AtlasTexture) -> u32 {
        if let Some((index, slot)) = self.textures.iter_mut().enumerate()
            .find(|(_, slot)| matches!(slot, AtlasTexture::Vacant))
        {
            *slot = texture;
            index as u32
        } else {
            let index = self.textures.len() as u32;
            self.textures.push(texture);
            index
        }
    }
}

struct WebAtlasState {
    started_at: Instant,
    last_sweep: u32,
    frame: u64,
    kinds: [KindTextures; 2],
    by_key: HashMap<AtlasKey, u32>,
    /// Tile slab indexed by `TileId`. Freed slots are reused through `free`.
    tiles: Vec<Option<TileEntry>>,
    free: Vec<u32>,
    uploads: Vec<PendingUpload>,
    new_textures: Vec<TextureSpec>,
    dropped_textures: Vec<AtlasTextureId>,
    /// Longest side the device takes; every device takes 2048.
    texture_limit: i32,
    evicted_tiles: u64,
    eviction_scratch: Vec<(u64, u32)>,
}

/// Sprite atlas for the web backend.
///
/// The atlas owns allocation bookkeeping only; pixels live in WebGL textures
/// owned by the renderer, so atlas contents do not occupy wasm linear memory.
/// Each tile records the last frame that referenced it. When allocation fails
/// at [`MAX_TEXTURES_PER_KIND`], tiles unused by the current and previous
/// frame are evicted oldest first, and only a scene that uses them all gets
/// another texture; gpui re-rasterizes evicted keys on demand
/// because the atlas is the only owner of tile bookkeeping. The previous
/// frame is protected because gpui replays cached primitives from it.
/// Color tiles also expire based on time, independently of pressure. Empty
/// color textures are released without renumbering the survivors.
pub(crate) struct WebAtlas(Mutex<WebAtlasState>);

/// Snapshot of atlas occupancy for diagnostics.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AtlasStats {
    pub textures: [usize; 2],
    pub tiles: usize,
    pub evicted_tiles: u64,
}

impl WebAtlas {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(WebAtlasState {
            started_at: Instant::now(),
            last_sweep: 0,
            frame: 2,
            kinds: Default::default(),
            by_key: HashMap::default(),
            tiles: Vec::new(),
            free: Vec::new(),
            uploads: Vec::new(),
            new_textures: Vec::new(),
            dropped_textures: Vec::new(),
            texture_limit: 2048,
            evicted_tiles: 0,
            eviction_scratch: Vec::new(),
        }))
    }

    /// Stamps every tile referenced by the frame about to be drawn, then
    /// advances the frame counter.
    pub(crate) fn finish_frame<'a>(&self, tiles: impl Iterator<Item = &'a AtlasTile>) {
        self.finish_frame_at(tiles, Instant::now());
    }

    pub(super) fn finish_frame_at<'a>(&self, tiles: impl Iterator<Item = &'a AtlasTile>, now: Instant) {
        let mut state = self.0.lock();
        let frame = state.frame;
        let second = state.second_at(now);
        for tile in tiles {
            if let Some(Some(entry)) = state.tiles.get_mut(tile.tile_id.0 as usize) {
                entry.last_used_frame = frame;
                if tile.texture_id.kind == AtlasTextureKind::Polychrome {
                    entry.last_drawn_second = second;
                }
            }
        }
        if second.saturating_sub(state.last_sweep) >= COLOR_SWEEP_SECS {
            state.prune_idle_color(second);
            state.last_sweep = second;
        }
        state.frame += 1;
    }

    /// Tell the atlas how large a texture the device takes.
    pub(crate) fn set_texture_limit(&self, limit: u32) {
        self.0.lock().texture_limit = (limit as i32).max(ATLAS_TEXTURE_SIZE);
    }

    /// Moves dropped textures, pending texture creations and uploads into the
    /// renderer's reusable buffers, which it handles in that order.
    pub(crate) fn take_pending(
        &self,
        dropped: &mut Vec<AtlasTextureId>,
        textures: &mut Vec<TextureSpec>,
        uploads: &mut Vec<PendingUpload>,
    ) {
        let mut state = self.0.lock();
        dropped.append(&mut state.dropped_textures);
        textures.append(&mut state.new_textures);
        uploads.append(&mut state.uploads);
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn stats(&self) -> AtlasStats {
        let state = self.0.lock();
        AtlasStats {
            textures: [
                state.kinds[0].active(),
                state.kinds[1].active(),
            ],
            tiles: state.by_key.len(),
            evicted_tiles: state.evicted_tiles,
        }
    }
}

fn kind_index(kind: AtlasTextureKind) -> usize {
    match kind {
        AtlasTextureKind::Monochrome => 0,
        AtlasTextureKind::Polychrome => 1,
    }
}

impl WebAtlasState {
    fn second_at(&self, now: Instant) -> u32 {
        now.saturating_duration_since(self.started_at).as_secs().min(u64::from(u32::MAX)) as u32
    }

    fn prune_idle_color(&mut self, second: u32) {
        let kind = AtlasTextureKind::Polychrome;
        let protected_since = self.frame.saturating_sub(1);
        if let Some(cut) = second.checked_sub(COLOR_IDLE_SECS) {
            for slot in 0..self.tiles.len() {
                if self.tiles[slot].as_ref().is_some_and(|entry| {
                    entry.tile.texture_id.kind == kind
                        && entry.last_drawn_second <= cut
                        && entry.last_used_frame < protected_since
                }) {
                    self.release(slot as u32);
                    self.evicted_tiles += 1;
                }
            }
        }
        let textures = kind_index(kind);
        for index in 0..self.kinds[textures].textures.len() {
            if matches!(self.kinds[textures].textures[index], AtlasTexture::Shared { tiles: 0, .. }) {
                self.drop_texture(AtlasTextureId { index: index as u32, kind });
            }
        }
    }

    fn try_allocate(
        &mut self,
        kind: AtlasTextureKind,
        size: Size<DevicePixels>,
    ) -> Option<(u32, etagere::Allocation)> {
        let request = etagere::size2(size.width.0, size.height.0);
        self.kinds[kind_index(kind)]
            .textures
            .iter_mut()
            .enumerate()
            .rev()
            .find_map(|(index, texture)| match texture {
                AtlasTexture::Shared { allocator, tiles } => allocator.allocate(request).map(|allocation| {
                    *tiles += 1;
                    (index as u32, allocation)
                }),
                AtlasTexture::Own | AtlasTexture::Vacant => None,
            })
    }

    fn push_texture(&mut self, kind: AtlasTextureKind, requested: Size<DevicePixels>) {
        let edge = match kind {
            AtlasTextureKind::Monochrome => (requested.width.0.max(requested.height.0) as u32)
                .next_power_of_two()
                .clamp(512, ATLAS_TEXTURE_SIZE as u32) as i32,
            AtlasTextureKind::Polychrome => (requested.width.0.max(requested.height.0) as u32)
                .next_power_of_two()
                .clamp(256, ATLAS_TEXTURE_SIZE as u32) as i32,
        };
        let size = Size {
            width: DevicePixels(edge),
            height: DevicePixels(edge),
        };
        let index = self.kinds[kind_index(kind)].install(AtlasTexture::Shared {
            allocator: BucketedAtlasAllocator::new(etagere::size2(size.width.0, size.height.0)),
            tiles: 0,
        });
        let id = AtlasTextureId { index, kind };
        self.new_textures.push(TextureSpec { id, size, own: false });
    }

    /// A texture that holds nothing but a picture of `size`.
    fn own_texture(&mut self, kind: AtlasTextureKind, size: Size<DevicePixels>) -> AtlasTextureId {
        let index = self.kinds[kind_index(kind)].install(AtlasTexture::Own);
        let id = AtlasTextureId { index, kind };
        self.new_textures.push(TextureSpec { id, size, own: true });
        id
    }

    /// Evicts up to a fraction of the tiles of `kind` that neither the current
    /// nor the previous frame references. Returns the number evicted.
    fn evict(&mut self, kind: AtlasTextureKind) -> usize {
        let protected_since = self.frame.saturating_sub(1);
        let mut candidates = std::mem::take(&mut self.eviction_scratch);
        candidates.clear();
        candidates.extend(self.tiles.iter().enumerate().filter_map(|(slot, entry)| {
            let entry = entry.as_ref()?;
            (entry.tile.texture_id.kind == kind && entry.last_used_frame < protected_since)
                .then_some((entry.last_used_frame, slot as u32))
        }));
        candidates.sort_unstable();
        let count = candidates.len().div_ceil(EVICTION_FRACTION);
        for &(_, slot) in &candidates[..count] {
            self.release(slot);
        }
        self.evicted_tiles += count as u64;
        self.eviction_scratch = candidates;
        count
    }

    fn release(&mut self, slot: u32) {
        let Some(entry) = self.tiles[slot as usize].take() else {
            return;
        };
        self.by_key.remove(&entry.key);
        let id = entry.tile.texture_id;
        let texture = &mut self.kinds[kind_index(id.kind)].textures[id.index as usize];
        if let (AtlasTexture::Shared { allocator, tiles }, Some(allocation)) = (texture, entry.allocation) {
            allocator.deallocate(allocation);
            *tiles -= 1;
        } else {
            self.drop_texture(id);
        }
        self.free.push(slot);
    }

    fn drop_texture(&mut self, id: AtlasTextureId) {
        self.kinds[kind_index(id.kind)].textures[id.index as usize] = AtlasTexture::Vacant;
        // Requests that have not reached the renderer belong to the old pixels.
        self.new_textures.retain(|spec| spec.id != id);
        self.uploads.retain(|upload| upload.texture != id);
        self.dropped_textures.push(id);
    }

    fn allocate(
        &mut self,
        kind: AtlasTextureKind,
        size: Size<DevicePixels>,
    ) -> Result<(u32, etagere::Allocation)> {
        if size.width.0 > ATLAS_TEXTURE_SIZE || size.height.0 > ATLAS_TEXTURE_SIZE {
            return Err(anyhow!("web atlas tile exceeds {ATLAS_TEXTURE_SIZE}px: {size:?}"));
        }
        if let Some(found) = self.try_allocate(kind, size) {
            return Ok(found);
        }
        let texture_count = self.kinds[kind_index(kind)].shared();
        if texture_count < MAX_TEXTURES_PER_KIND {
            self.push_texture(kind, size);
            return self
                .try_allocate(kind, size)
                .ok_or_else(|| anyhow!("fresh atlas texture rejected a {size:?} tile"));
        }
        while self.evict(kind) > 0 {
            if let Some(found) = self.try_allocate(kind, size) {
                return Ok(found);
            }
        }
        if texture_count < TEXTURE_LIMIT_PER_KIND {
            let full = Size {
                width: DevicePixels(ATLAS_TEXTURE_SIZE),
                height: DevicePixels(ATLAS_TEXTURE_SIZE),
            };
            self.push_texture(kind, full);
            return self
                .try_allocate(kind, size)
                .ok_or_else(|| anyhow!("fresh atlas texture rejected a {size:?} tile"));
        }
        Err(anyhow!(
            "web atlas exhausted: {texture_count} {kind:?} textures are fully referenced"
        ))
    }
}

impl PlatformAtlas for WebAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: &AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.insert(key, false, build)
    }

    fn get_or_insert_picture<'a>(
        &self,
        key: &AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.insert(key, true, build)
    }

    fn picture_limit(&self) -> i32 {
        self.0.lock().texture_limit
    }

    fn remove(&self, key: &AtlasKey) {
        let mut state = self.0.lock();
        if let Some(slot) = state.by_key.get(key).copied() {
            state.release(slot);
        }
    }
}

impl WebAtlas {
    /// The tile of `key`, built if it has none: in a texture of its own when
    /// `alone` or too large to share one.
    fn insert<'a>(
        &self,
        key: &AtlasKey,
        alone: bool,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        {
            let mut state = self.0.lock();
            if let Some(&slot) = state.by_key.get(key) {
                let frame = state.frame;
                let entry = state.tiles[slot as usize]
                    .as_mut()
                    .expect("atlas key index points at a live tile");
                entry.last_used_frame = frame;
                return Ok(Some(entry.tile.clone()));
            }
        }

        let Some((size, bytes)) = build()? else {
            return Ok(None);
        };
        if size.width.0 <= 0 || size.height.0 <= 0 {
            return Ok(None);
        }

        let mut state = self.0.lock();
        let kind = key.texture_kind();
        let limit = state.texture_limit;
        let alone = alone || size.width.0.max(size.height.0) > ATLAS_TEXTURE_SIZE;
        if alone && size.width.0.max(size.height.0) > limit {
            return Err(anyhow!("a picture of {size:?} exceeds the device's {limit}px"));
        }
        let (texture_id, origin, allocation) = if alone {
            (state.own_texture(kind, size), Point::default(), None)
        } else {
            let (index, allocation) = state.allocate(kind, size)?;
            let origin = Point {
                x: DevicePixels(allocation.rectangle.min.x),
                y: DevicePixels(allocation.rectangle.min.y),
            };
            (AtlasTextureId { index, kind }, origin, Some(allocation.id))
        };
        let slot = state.free.pop().unwrap_or_else(|| {
            state.tiles.push(None);
            (state.tiles.len() - 1) as u32
        });
        let bounds = Bounds { origin, size };
        let tile = AtlasTile {
            texture_id,
            tile_id: TileId(slot),
            padding: 0,
            bounds,
        };
        let frame = state.frame;
        let last_drawn_second = if kind == AtlasTextureKind::Polychrome { state.second_at(Instant::now()) } else { 0 };
        state.tiles[slot as usize] = Some(TileEntry {
            key: key.clone(),
            tile: tile.clone(),
            allocation,
            last_used_frame: frame,
            last_drawn_second,
        });
        state.by_key.insert(key.clone(), slot);
        state.uploads.push(PendingUpload {
            texture: texture_id,
            bounds,
            bytes: bytes.into_owned(),
        });
        Ok(Some(tile))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Size<DevicePixels> {
        Size {
            width: DevicePixels(ATLAS_TEXTURE_SIZE),
            height: DevicePixels(ATLAS_TEXTURE_SIZE),
        }
    }

    fn draw(atlas: &WebAtlas, id: usize) -> Result<Option<AtlasTile>> {
        let key = AtlasKey::Image(crate::RenderImageParams {
            image_id: crate::ImageId(id),
            frame_index: 0,
        });
        atlas.get_or_insert_with(&key, &mut || Ok(Some((full(), Cow::Owned(Vec::new())))))
    }

    #[test]
    fn idle_color_textures_are_dropped_and_the_slot_is_reused() {
        use std::time::Duration;

        let atlas = WebAtlas::new();
        let start = Instant::now();
        let old = draw(&atlas, 1).unwrap().unwrap();
        let previous = draw(&atlas, 2).unwrap().unwrap();
        let current = draw(&atlas, 3).unwrap().unwrap();
        let glyph_key = AtlasKey::Glyph(crate::RenderGlyphParams {
            font_id: crate::FontId(0), glyph_id: crate::GlyphId(1), font_size: crate::px(14.0),
            subpixel_variant: Point::default(), scale_factor: 1.0, is_emoji: false,
        });
        let glyph = atlas.get_or_insert_with(&glyph_key, &mut || Ok(Some((full(), Cow::Borrowed(&[]))))).unwrap().unwrap();
        let (mut dropped, mut textures, mut uploads) = (Vec::new(), Vec::new(), Vec::new());
        atlas.finish_frame_at([&old, &previous, &current, &glyph].into_iter(), start);
        atlas.take_pending(&mut dropped, &mut textures, &mut uploads);
        assert_eq!(atlas.stats().textures, [1, 3]);
        assert_eq!(textures.len(), 4);
        textures.clear();
        uploads.clear();
        atlas.finish_frame_at(std::iter::once(&previous), start + Duration::from_secs(1));
        atlas.finish_frame_at(std::iter::once(&current), start + Duration::from_secs(65));
        let stats = atlas.stats();
        assert_eq!(stats.textures, [1, 2]);
        assert_eq!(stats.tiles, 3);
        assert_eq!(stats.evicted_tiles, 1);
        assert_eq!(atlas.get_or_insert_with(&glyph_key, &mut || panic!("glyph was evicted")).unwrap(), Some(glyph));
        assert_eq!(atlas.get_or_insert_with(&AtlasKey::Image(crate::RenderImageParams {
            image_id: crate::ImageId(2), frame_index: 0,
        }), &mut || panic!("previous frame was evicted")).unwrap(), Some(previous));
        assert_eq!(draw(&atlas, 3).unwrap(), Some(current));

        let fresh = draw(&atlas, 4).unwrap().unwrap();
        assert_eq!(fresh.texture_id, old.texture_id);
        atlas.take_pending(&mut dropped, &mut textures, &mut uploads);
        assert_eq!(dropped, [old.texture_id]);
        assert_eq!(textures.len(), 1);
        assert_eq!((textures[0].id, textures[0].size, textures[0].own), (fresh.texture_id, full(), false));
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads[0].texture, fresh.texture_id);
        assert_eq!(uploads[0].bounds, fresh.bounds);
    }

    #[test]
    fn an_idle_tile_leaves_its_live_sheet_and_the_final_release_clears_pending_pixels() {
        use std::time::Duration;

        let atlas = WebAtlas::new();
        let start = Instant::now();
        let key = |id| AtlasKey::Image(crate::RenderImageParams { image_id: crate::ImageId(id), frame_index: 0 });
        let small = Size { width: DevicePixels(64), height: DevicePixels(64) };
        let insert = |id| atlas.get_or_insert_with(&key(id), &mut || Ok(Some((small, Cow::Borrowed(&[]))))).unwrap().unwrap();
        let old = insert(1);
        let live = insert(2);
        assert_eq!(old.texture_id, live.texture_id);
        atlas.finish_frame_at([&old, &live].into_iter(), start);
        for _ in 0..300 {
            atlas.finish_frame_at(std::iter::once(&live), start + Duration::from_secs(40));
        }
        assert_eq!(atlas.stats().tiles, 2);
        atlas.finish_frame_at(std::iter::once(&live), start + Duration::from_secs(65));
        assert_eq!((atlas.stats().tiles, atlas.stats().textures[1]), (1, 1));
        assert_eq!(insert(2), live);
        atlas.remove(&key(2));
        atlas.finish_frame_at(std::iter::empty(), start + Duration::from_secs(70));
        let (mut dropped, mut textures, mut uploads) = (Vec::new(), Vec::new(), Vec::new());
        atlas.take_pending(&mut dropped, &mut textures, &mut uploads);
        assert_eq!(dropped, [old.texture_id]);
        assert!(textures.is_empty() && uploads.is_empty());
        assert_eq!(atlas.stats().textures[1], 0);
    }

    #[test]
    fn a_large_picture_has_a_texture_of_its_own_until_it_goes() {
        let atlas = WebAtlas::new();
        let key = |id| {
            AtlasKey::Image(crate::RenderImageParams { image_id: crate::ImageId(id), frame_index: 0 })
        };
        let size = Size { width: DevicePixels(1500), height: DevicePixels(900) };
        let add = |id| {
            atlas.get_or_insert_with(&key(id), &mut || Ok(Some((size, Cow::Owned(Vec::new())))))
        };
        let (mut dropped, mut textures, mut uploads) = (Vec::new(), Vec::new(), Vec::new());
        let first = add(1).unwrap().unwrap();
        assert_eq!(first.bounds, Bounds { origin: Point::default(), size });
        atlas.take_pending(&mut dropped, &mut textures, &mut uploads);
        assert_eq!((dropped.len(), textures.len(), uploads.len()), (0, 1, 1));
        assert!(textures[0].own && textures[0].size == size);
        // The next one takes the place of the one that went.
        atlas.remove(&key(1));
        assert_eq!(add(2).unwrap().unwrap().texture_id, first.texture_id);
        // One that goes before it was ever drawn leaves nothing to upload.
        atlas.remove(&key(2));
        textures.clear();
        uploads.clear();
        atlas.take_pending(&mut dropped, &mut textures, &mut uploads);
        assert_eq!((dropped.len(), textures.len(), uploads.len()), (2, 0, 0));
        let huge = Size { width: DevicePixels(5000), height: DevicePixels(10) };
        let refused = atlas.get_or_insert_with(&key(3), &mut || Ok(Some((huge, Cow::Owned(Vec::new())))));
        assert!(refused.is_err());
    }

    #[test]
    fn a_scene_larger_than_the_usual_textures_is_drawn_whole() {
        let atlas = WebAtlas::new();
        for id in 0..TEXTURE_LIMIT_PER_KIND {
            draw(&atlas, id).unwrap();
        }
        assert!(draw(&atlas, TEXTURE_LIMIT_PER_KIND).is_err());
    }

    #[test]
    fn unused_pictures_give_up_their_place_before_textures_are_added() {
        let atlas = WebAtlas::new();
        for id in 0..MAX_TEXTURES_PER_KIND * 4 {
            draw(&atlas, id).unwrap();
            atlas.finish_frame(std::iter::empty());
        }
        assert_eq!(atlas.stats().textures[1], MAX_TEXTURES_PER_KIND);
    }
}
