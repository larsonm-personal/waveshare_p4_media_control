//! Borrow SVG nodes for traversal only. A compiled drawing takes
//! ownership of its render list and copies just the visible label bytes.
use crate::lvgl::sdk::{self, svg::*};
use std::{
    ffi::{CStr, CString, c_void},
    ptr::{self, NonNull},
};

pub(super) struct Tree(NonNull<c_void>);

impl Drop for Tree {
    fn drop(&mut self) {
        // SAFETY: this is the unique root returned by lv_svg_load_data.
        unsafe { sdk::lv_svg_node_delete(self.0.as_ptr()) }
    }
}

#[derive(Clone, Copy)]
struct Node<'a> {
    tree: &'a Tree,
    raw: NonNull<c_void>,
}

struct Inspected<'a> {
    node: Node<'a>,
    kind: Kind<'a>,
    count: u32,
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    Root,
    Polygon,
    Text { x: f32, y: f32, size: f32 },
    Content(&'a CStr),
    Other,
}

impl<'a> Node<'a> {
    fn inspect(self) -> Inspected<'a> {
        let mut children = 0;
        let mut attrs = [0., 0., 16.];
        let mut text = ptr::null();
        // SAFETY: the node belongs to the borrowed tree and the adapter
        // writes at most three floats plus the count and content pointer.
        let tag = unsafe {
            sdk::media_lv_svg_info(
                self.raw.as_ptr(),
                &mut children,
                attrs.as_mut_ptr(),
                &mut text,
            )
        };
        let [x, y, size] = attrs;
        let kind = match tag {
            MEDIA_LV_SVG_ROOT => Kind::Root,
            MEDIA_LV_SVG_POLYGON => Kind::Polygon,
            MEDIA_LV_SVG_TEXT => Kind::Text { x, y, size },
            MEDIA_LV_SVG_CONTENT if !text.is_null() => {
                // SAFETY: LVGL owns this terminated string for the tree's lifetime.
                Kind::Content(unsafe { CStr::from_ptr(text) })
            }
            MEDIA_LV_SVG_OTHER | MEDIA_LV_SVG_CONTENT => Kind::Other,
            _ => Kind::Other,
        };
        Inspected {
            node: self,
            kind,
            count: children,
        }
    }
}

impl<'a> Inspected<'a> {
    fn children(&self) -> impl DoubleEndedIterator<Item = Node<'a>> + '_ {
        (0..self.count).filter_map(|i| {
            // SAFETY: inspection tied this count to this exact immutable
            // node. The borrowed tree outlives every returned child.
            let child = unsafe { sdk::media_lv_svg_child(self.node.raw.as_ptr(), i) };
            Some(Node {
                tree: self.node.tree,
                raw: NonNull::new(child)?,
            })
        })
    }
}

pub(super) struct Label {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) size: f32,
    pub(super) text: CString,
}

pub(super) struct Shapes {
    raw: NonNull<c_void>,
    pub(super) labels: Vec<Label>,
}

impl Shapes {
    /// # Safety
    /// The display owner holds the LVGL lock and supplies a live layer.
    pub(super) unsafe fn draw(&self, layer: sdk::Handle, x: i32, y: i32, scale: f32) {
        // SAFETY: this list is owned until drop and the layer is borrowed
        // for one synchronous vector submission.
        unsafe { sdk::media_lv_vector(layer, self.raw.as_ptr(), x, y, scale) }
    }
}

impl Drop for Shapes {
    fn drop(&mut self) {
        // SAFETY: unique owner of a compiled render list.
        unsafe { sdk::lv_svg_render_delete(self.raw.as_ptr()) }
    }
}

impl Tree {
    pub(super) fn parse(bytes: &[u8]) -> Option<Self> {
        let size = u32::try_from(bytes.len()).ok()?;
        if size == 0 {
            return None;
        }
        // SAFETY: LVGL parses this bounded, nonempty slice synchronously.
        let raw = unsafe { sdk::lv_svg_load_data(bytes.as_ptr().cast(), size) };
        let tree = Self(NonNull::new(raw)?);
        if !matches!(tree.root().inspect().kind, Kind::Root) {
            return None;
        }
        Some(tree)
    }

    fn root(&self) -> Node<'_> {
        Node {
            tree: self,
            raw: self.0,
        }
    }

    fn visit(&self, mut visitor: impl FnMut(&Inspected<'_>)) {
        let mut pending = vec![self.root()];
        while let Some(node) = pending.pop() {
            let node = node.inspect();
            visitor(&node);
            pending.extend(node.children().rev());
        }
    }

    pub(super) fn counts(&self) -> (usize, usize) {
        let (mut polygons, mut labels) = (0, 0);
        self.visit(|node| match node.kind {
            Kind::Polygon => polygons += 1,
            Kind::Text { .. } => labels += 1,
            _ => {}
        });
        (polygons, labels)
    }

    pub(super) fn compile(self) -> Option<Shapes> {
        let mut labels = Vec::new();
        self.visit(|node| {
            let Kind::Text { x, y, size } = node.kind else {
                return;
            };
            let mut text = Vec::new();
            for child in node.children() {
                if let Kind::Content(content) = child.inspect().kind {
                    text.extend_from_slice(content.to_bytes());
                }
            }
            if !text.is_empty() {
                labels.push(Label {
                    x,
                    y,
                    size,
                    text: CString::new(text).expect("content without terminators"),
                });
            }
        });
        // The timing trial compares the same canvas with and without
        // glyphs to locate actual label pixels, including antialiasing.
        #[cfg(feature = "timing")]
        if crate::device::timing::art() == crate::device::timing::Art::NoLabels {
            labels.clear();
        }
        // SAFETY: LVGL builds an independent list. Its own SVG decoder
        // releases the tree at this point, before replaying that list.
        let raw = unsafe { sdk::lv_svg_render_create(self.0.as_ptr()) };
        Some(Shapes {
            raw: NonNull::new(raw)?,
            labels,
        })
    }
}
