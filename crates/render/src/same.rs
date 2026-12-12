//! Whether a frame draws the same in two versions of a document, so a picture of it made from
//! one stands for the other (the presenter's textures, the HTML export's screen images).

use figcraft_doc::{Document, Node, NodeId};

/// The most containers above a frame [`same_picture`] looks through.
const MAX_DEPTH: usize = 1024;

/// Frame `id` draws the same in `a` and `b`: its layers, the containers it sits in (each one as it
/// is: a turn, a fade, a clip or a variable mode there changes its pixels), and the file's variables,
/// styles, colour profile and images (compared by their size and bytes) are the same. A change to a
/// node it doesn't contain, or to another frame, leaves it the same, except a pattern fill's source:
/// a pattern draws the layer it names wherever that is, so a frame with a pattern is never the same.
pub fn same_picture(a: &Document, b: &Document, id: NodeId) -> bool {
    // Images compare by key, size and bytes (`ImageData`'s equality): a key that isn't a content hash
    // doesn't promise its bytes, and a collaborator can give an image new bytes or a new size under it.
    if a.variables != b.variables || a.styles != b.styles || a.color_profile != b.color_profile || a.images != b.images {
        return false;
    }
    let (mut pa, mut pb) = (a.node(id).and_then(|n| n.parent), b.node(id).and_then(|n| n.parent));
    for _ in 0..MAX_DEPTH {
        match (pa.and_then(|p| a.node(p)), pb.and_then(|p| b.node(p))) {
            (None, None) => break,
            (Some(x), Some(y)) if pa == pb && x == y => (pa, pb) = (x.parent, y.parent),
            _ => return false,
        }
    }
    // A chain longer than the walk has ancestors nobody compared.
    if pa.is_some() || pb.is_some() {
        return false;
    }
    // A layer an edit didn't touch is the same shared node in both: no need to compare it.
    let same = |x: Option<&Node>, y: Option<&Node>| match (x, y) {
        (Some(x), Some(y)) => std::ptr::eq(x, y) || x == y,
        (x, y) => x == y,
    };
    let (sa, sb) = (a.subtree(id), b.subtree(id));
    let patterned =
        |d: &Document, ids: &[NodeId]| ids.iter().any(|x| d.node(*x).is_some_and(|n| crate::retained::pattern_sources_of(n).next().is_some()));
    if patterned(a, &sa) || patterned(b, &sb) {
        return false;
    }
    // A frame's edges snap to the sibling boxes that meet them (see `snapped_box`): such a sibling
    // that moves, resizes or changes its fill or opacity changes the frame's pixels, though the frame
    // didn't change. Only siblings within a unit of the frame can meet its edges (the snap tolerance
    // is far smaller), so the others are left out.
    if let Some((frame, _)) = a.node(id).and_then(crate::retained::snap_edge_of) {
        let near = |e: Option<(figcraft_geom::Rect, bool)>| {
            e.is_some_and(|(r, _)| r.x0 <= frame.x1 + 1.0 && r.x1 >= frame.x0 - 1.0 && r.y0 <= frame.y1 + 1.0 && r.y1 >= frame.y0 - 1.0)
        };
        let siblings = a.node(id).and_then(|n| n.parent).and_then(|p| a.node(p)).map_or(&[][..], |p| p.children.as_slice());
        let others = || siblings.iter().filter(|c| **c != id);
        let edge = |d: &Document, c: &NodeId| d.node(*c).and_then(crate::retained::snap_edge_of);
        // A neighbour that meets the frame's edges can share one merged edge with others on its
        // line, and the merged edge's opacity is all of theirs. So once one meets it, every
        // sibling counts, not only the ones that meet it.
        let meets = others().any(|c| near(edge(a, c)) || near(edge(b, c)));
        if meets && others().any(|c| edge(a, c) != edge(b, c)) {
            return false;
        }
    }
    sa.len() == sb.len() && sa.iter().zip(&sb).all(|(x, y)| x == y && same(a.node(*x), b.node(*y)))
}
