//! Pictures on the session (P9-S3): insert from a file's bytes, change width,
//! alignment and description. Each is one undo step; the picture file is
//! stored once however often it is used.

use ledger_model::{Block, BlockId, BlockKind, Command, ImageFormat, ImageSpec, Media, media_name};

use super::Session;

/// Larger files are refused: they would make the document slow to save and open.
pub const MAX_PICTURE_BYTES: usize = 25 << 20;

impl Session {
    /// A picture block from `bytes` (PNG, JPEG or SVG) after block `after`
    /// (at the end if `None`). Returns the new block, or why not.
    pub fn insert_image(&mut self, after: Option<BlockId>, bytes: Vec<u8>) -> Result<BlockId, String> {
        if self.is_read_only() {
            return Err("The document is read-only.".into());
        }
        let format = ImageFormat::sniff(&bytes).ok_or("Only PNG, JPEG and SVG pictures can be inserted.")?;
        if bytes.len() > MAX_PICTURE_BYTES {
            return Err("The picture is larger than 25 MB.".into());
        }
        let name = media_name(&bytes, format);
        let index = match after.and_then(|a| self.doc.block_index(a)) {
            Some(i) => i + 1,
            None => self.doc.blocks.len(),
        };
        let mut cmds = vec![];
        if !self.doc.media.contains_key(&name) {
            cmds.push(Command::PutMedia { name: name.clone(), media: Some(Media::new(bytes)) });
        }
        let id = self.doc.ids.block();
        cmds.push(Command::InsertBlock { index, block: Block { id, kind: BlockKind::Image { image: ImageSpec::new(name) } } });
        self.apply(Command::Batch(cmds)).map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// The picture block `id` shows.
    pub fn image_of_block(&self, id: BlockId) -> Option<&ImageSpec> {
        match &self.doc.blocks.get(self.doc.block_index(id)?)?.kind {
            BlockKind::Image { image } => Some(image),
            _ => None,
        }
    }

    /// Replace a picture block's settings (width, alignment, description).
    pub fn set_image(&mut self, id: BlockId, mut spec: ImageSpec) -> bool {
        spec.width_pct = spec.width_pct.clamp(5, 100);
        if self.image_of_block(id) == Some(&spec) || self.image_of_block(id).is_none() {
            return false;
        }
        self.apply(Command::SetBlock { id, kind: BlockKind::Image { image: spec } }).is_ok()
    }
}
