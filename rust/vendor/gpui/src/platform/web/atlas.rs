use crate::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, PlatformAtlas,
    Point, Size, TileId,
};
use anyhow::{Result, anyhow};
use collections::HashMap;
use etagere::BucketedAtlasAllocator;
use parking_lot::Mutex;
use std::borrow::Cow;

/// Edge length of one atlas texture. Larger tiles get a texture of their own.
pub(crate) const ATLAS_TEXTURE_SIZE: i32 = 1024;

/// Soft ceiling on textures per kind. Allocation at the ceiling evicts
/// least-recently-used tiles instead of creating textures.
pub(crate) const MAX_TEXTURES_PER_KIND: usize = 4;

/// Hard ceiling: textures beyond the soft ceiling are only created when every
/// resident tile is in use by the two most recent frames.
const HARD_MAX_TEXTURES_PER_KIND: usize = MAX_TEXTURES_PER_KIND + 2;

/// Fraction of evictable tiles released per eviction pass, which amortizes the
/// sort over many allocations.
const EVICTION_FRACTION: usize = 4;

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
}

struct AtlasTexture {
    allocator: BucketedAtlasAllocator,
}

struct TileEntry {
    key: AtlasKey,
    tile: AtlasTile,
    allocation: etagere::AllocId,
    last_used_frame: u64,
}

#[derive(Default)]
struct KindTextures {
    textures: Vec<AtlasTexture>,
}

struct WebAtlasState {
    frame: u64,
    kinds: [KindTextures; 2],
    by_key: HashMap<AtlasKey, u32>,
    /// Tile slab indexed by `TileId`. Freed slots are reused through `free`.
    tiles: Vec<Option<TileEntry>>,
    free: Vec<u32>,
    uploads: Vec<PendingUpload>,
    new_textures: Vec<TextureSpec>,
    evicted_tiles: u64,
    eviction_scratch: Vec<(u64, u32)>,
}

/// Sprite atlas for the web backend.
///
/// The atlas owns allocation bookkeeping only; pixels live in WebGL textures
/// owned by the renderer, so atlas contents do not occupy wasm linear memory.
/// Each tile records the last frame that referenced it. When allocation fails
/// at [`MAX_TEXTURES_PER_KIND`], tiles unused by the current and previous
/// frame are evicted oldest first; gpui re-rasterizes evicted keys on demand
/// because the atlas is the only owner of tile bookkeeping. The previous
/// frame is protected because gpui replays cached primitives from it.
pub(crate) struct WebAtlas(Mutex<WebAtlasState>);

/// Snapshot of atlas occupancy for diagnostics.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AtlasStats {
    pub textures: [usize; 2],
    pub tiles: usize,
    pub evicted_tiles: u64,
}

impl WebAtlas {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(WebAtlasState {
            frame: 2,
            kinds: Default::default(),
            by_key: HashMap::default(),
            tiles: Vec::new(),
            free: Vec::new(),
            uploads: Vec::new(),
            new_textures: Vec::new(),
            evicted_tiles: 0,
            eviction_scratch: Vec::new(),
        }))
    }

    /// Stamps every tile referenced by the frame about to be drawn, then
    /// advances the frame counter.
    pub(crate) fn finish_frame<'a>(&self, tiles: impl Iterator<Item = &'a AtlasTile>) {
        let mut state = self.0.lock();
        let frame = state.frame;
        for tile in tiles {
            if let Some(Some(entry)) = state.tiles.get_mut(tile.tile_id.0 as usize) {
                entry.last_used_frame = frame;
            }
        }
        state.frame += 1;
    }

    /// Moves pending texture creations and uploads into the renderer's
    /// reusable buffers.
    pub(crate) fn take_pending(
        &self,
        textures: &mut Vec<TextureSpec>,
        uploads: &mut Vec<PendingUpload>,
    ) {
        let mut state = self.0.lock();
        textures.append(&mut state.new_textures);
        uploads.append(&mut state.uploads);
    }

    pub(crate) fn stats(&self) -> AtlasStats {
        let state = self.0.lock();
        AtlasStats {
            textures: [
                state.kinds[0].textures.len(),
                state.kinds[1].textures.len(),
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
            .find_map(|(index, texture)| {
                texture
                    .allocator
                    .allocate(request)
                    .map(|allocation| (index as u32, allocation))
            })
    }

    fn push_texture(&mut self, kind: AtlasTextureKind, min_size: Size<DevicePixels>) {
        let size = Size {
            width: DevicePixels(min_size.width.0.max(ATLAS_TEXTURE_SIZE)),
            height: DevicePixels(min_size.height.0.max(ATLAS_TEXTURE_SIZE)),
        };
        let textures = &mut self.kinds[kind_index(kind)].textures;
        let id = AtlasTextureId {
            index: textures.len() as u32,
            kind,
        };
        textures.push(AtlasTexture {
            allocator: BucketedAtlasAllocator::new(etagere::size2(size.width.0, size.height.0)),
        });
        self.new_textures.push(TextureSpec { id, size });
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
        let kind = entry.tile.texture_id.kind;
        let texture = &mut self.kinds[kind_index(kind)].textures
            [entry.tile.texture_id.index as usize];
        texture.allocator.deallocate(entry.allocation);
        self.free.push(slot);
    }

    fn allocate(
        &mut self,
        kind: AtlasTextureKind,
        size: Size<DevicePixels>,
    ) -> Result<(u32, etagere::Allocation)> {
        if let Some(found) = self.try_allocate(kind, size) {
            return Ok(found);
        }
        let texture_count = self.kinds[kind_index(kind)].textures.len();
        let oversized = size.width.0 > ATLAS_TEXTURE_SIZE || size.height.0 > ATLAS_TEXTURE_SIZE;
        if texture_count < MAX_TEXTURES_PER_KIND && !oversized {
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
        if texture_count < HARD_MAX_TEXTURES_PER_KIND {
            log::warn!("web atlas: every {kind:?} tile is in use; growing past the soft ceiling");
            self.push_texture(kind, size);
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
        let (texture_index, allocation) = state.allocate(kind, size)?;
        let slot = state.free.pop().unwrap_or_else(|| {
            state.tiles.push(None);
            (state.tiles.len() - 1) as u32
        });
        let texture_id = AtlasTextureId {
            index: texture_index,
            kind,
        };
        let bounds = Bounds {
            origin: Point {
                x: DevicePixels(allocation.rectangle.min.x),
                y: DevicePixels(allocation.rectangle.min.y),
            },
            size,
        };
        let tile = AtlasTile {
            texture_id,
            tile_id: TileId(slot),
            padding: 0,
            bounds,
        };
        let frame = state.frame;
        state.tiles[slot as usize] = Some(TileEntry {
            key: key.clone(),
            tile: tile.clone(),
            allocation: allocation.id,
            last_used_frame: frame,
        });
        state.by_key.insert(key.clone(), slot);
        state.uploads.push(PendingUpload {
            texture: texture_id,
            bounds,
            bytes: bytes.into_owned(),
        });
        Ok(Some(tile))
    }

    fn remove(&self, key: &AtlasKey) {
        let mut state = self.0.lock();
        if let Some(slot) = state.by_key.get(key).copied() {
            state.release(slot);
        }
    }
}
