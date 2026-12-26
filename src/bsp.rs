//! Árbol de partición binaria (BSP): la lógica de mosaico de bspwm, sin GTK.

pub type TileId = u64;

const MIN_RATIO: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Los hijos quedan uno al lado del otro.
    Horizontal,
    /// Los hijos quedan uno encima del otro.
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Up | Self::Down => Axis::Vertical,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// El mismo rectángulo, reducido alrededor de su centro.
    pub fn shrunk(&self, by: f64) -> Rect {
        let (w, h) = (self.w * by, self.h * by);
        let (cx, cy) = self.center();
        Rect::new(cx - w / 2.0, cy - h / 2.0, w, h)
    }

    /// Punto intermedio en el camino hacia `to`; `t` va de 0 a 1.
    pub fn towards(&self, to: &Rect, t: f64) -> Rect {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        Rect::new(
            mix(self.x, to.x),
            mix(self.y, to.y),
            mix(self.w, to.w),
            mix(self.h, to.h),
        )
    }

    fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    fn split(&self, axis: Axis, ratio: f64, gap: f64) -> (Rect, Rect) {
        match axis {
            Axis::Horizontal => {
                let usable = (self.w - gap).max(0.0);
                let a = usable * ratio;
                (
                    Rect::new(self.x, self.y, a, self.h),
                    Rect::new(self.x + a + gap, self.y, usable - a, self.h),
                )
            }
            Axis::Vertical => {
                let usable = (self.h - gap).max(0.0);
                let a = usable * ratio;
                (
                    Rect::new(self.x, self.y, self.w, a),
                    Rect::new(self.x, self.y + a + gap, self.w, usable - a),
                )
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Node {
    Leaf(TileId),
    Split {
        axis: Axis,
        ratio: f64,
        a: Box<Node>,
        b: Box<Node>,
    },
}

/// Camino desde la raíz hasta un nodo: `false` = primer hijo, `true` = segundo.
pub type Path = Vec<bool>;

/// Separación arrastrable entre los dos hijos de una división.
#[derive(Clone, Debug)]
pub struct Handle {
    pub path: Path,
    pub axis: Axis,
    /// Área completa de la división a la que pertenece.
    pub area: Rect,
    /// Posición del centro de la separación a lo largo del eje.
    pub pos: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    root: Option<Node>,
}

impl Tree {
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    pub fn ids(&self) -> Vec<TileId> {
        fn walk(node: &Node, out: &mut Vec<TileId>) {
            match node {
                Node::Leaf(id) => out.push(*id),
                Node::Split { a, b, .. } => {
                    walk(a, out);
                    walk(b, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            walk(root, &mut out);
        }
        out
    }

    pub fn layout(&self, area: Rect, gap: f64) -> Vec<(TileId, Rect)> {
        fn walk(node: &Node, area: Rect, gap: f64, out: &mut Vec<(TileId, Rect)>) {
            match node {
                Node::Leaf(id) => out.push((*id, area)),
                Node::Split { axis, ratio, a, b } => {
                    let (ra, rb) = area.split(*axis, *ratio, gap);
                    walk(a, ra, gap, out);
                    walk(b, rb, gap, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            walk(root, area, gap, &mut out);
        }
        out
    }

    pub fn handles(&self, area: Rect, gap: f64) -> Vec<Handle> {
        fn walk(node: &Node, area: Rect, gap: f64, path: &mut Path, out: &mut Vec<Handle>) {
            if let Node::Split { axis, ratio, a, b } = node {
                let (ra, rb) = area.split(*axis, *ratio, gap);
                let pos = match axis {
                    Axis::Horizontal => ra.x + ra.w + gap / 2.0,
                    Axis::Vertical => ra.y + ra.h + gap / 2.0,
                };
                out.push(Handle {
                    path: path.clone(),
                    axis: *axis,
                    area,
                    pos,
                });
                path.push(false);
                walk(a, ra, gap, path, out);
                *path.last_mut().unwrap() = true;
                walk(b, rb, gap, path, out);
                path.pop();
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            walk(root, area, gap, &mut Vec::new(), &mut out);
        }
        out
    }

    /// Divide `target` por su lado más largo y coloca `id` en la segunda mitad.
    pub fn insert(&mut self, id: TileId, target: Option<TileId>, area: Rect, gap: f64) {
        let rects = self.layout(area, gap);
        let Some((target, rect)) = target
            .and_then(|t| rects.iter().find(|(i, _)| *i == t).copied())
            .or_else(|| rects.last().copied())
        else {
            self.root = Some(Node::Leaf(id));
            return;
        };
        let axis = if rect.w >= rect.h {
            Axis::Horizontal
        } else {
            Axis::Vertical
        };
        if let Some(leaf) = self.root.as_mut().and_then(|r| find_leaf(r, target)) {
            *leaf = Node::Split {
                axis,
                ratio: 0.5,
                a: Box::new(Node::Leaf(target)),
                b: Box::new(Node::Leaf(id)),
            };
        }
    }

    /// La celda de mayor superficie (`bspc node biggest`); a igualdad, la primera.
    pub fn biggest(&self, area: Rect, gap: f64) -> Option<TileId> {
        let mut best: Option<(TileId, f64)> = None;
        for (id, r) in self.layout(area, gap) {
            let size = r.w * r.h;
            if best.is_none_or(|(_, b)| size > b + 1.0) {
                best = Some((id, size));
            }
        }
        best.map(|(id, _)| id)
    }

    /// Quita `id`; su hermano ocupa el hueco. Devuelve la celda que hereda el foco.
    pub fn remove(&mut self, id: TileId) -> Option<TileId> {
        fn first(node: &Node) -> TileId {
            match node {
                Node::Leaf(id) => *id,
                Node::Split { a, .. } => first(a),
            }
        }
        fn walk(node: Node, id: TileId, heir: &mut Option<TileId>) -> Option<Node> {
            match node {
                Node::Leaf(l) if l == id => None,
                Node::Leaf(_) => Some(node),
                Node::Split { axis, ratio, a, b } => match (walk(*a, id, heir), walk(*b, id, heir))
                {
                    (Some(a), Some(b)) => Some(Node::Split {
                        axis,
                        ratio,
                        a: Box::new(a),
                        b: Box::new(b),
                    }),
                    (Some(rest), None) | (None, Some(rest)) => {
                        *heir = Some(first(&rest));
                        Some(rest)
                    }
                    (None, None) => None,
                },
            }
        }
        let mut heir = None;
        self.root = self.root.take().and_then(|r| walk(r, id, &mut heir));
        heir
    }

    pub fn swap(&mut self, x: TileId, y: TileId) {
        fn walk(node: &mut Node, x: TileId, y: TileId) {
            match node {
                Node::Leaf(id) if *id == x => *id = y,
                Node::Leaf(id) if *id == y => *id = x,
                Node::Leaf(_) => {}
                Node::Split { a, b, .. } => {
                    walk(a, x, y);
                    walk(b, x, y);
                }
            }
        }
        if let Some(root) = &mut self.root {
            walk(root, x, y);
        }
    }

    /// Vecino más cercano en una dirección, según la geometría en pantalla.
    pub fn neighbor(&self, id: TileId, dir: Direction, area: Rect) -> Option<TileId> {
        const EPS: f64 = 0.5;
        let rects = self.layout(area, 0.0);
        let from = rects.iter().find(|(i, _)| *i == id)?.1;
        let (cx, cy) = from.center();
        rects
            .iter()
            .filter(|(i, r)| {
                *i != id
                    && match dir {
                        Direction::Left => r.x + r.w <= from.x + EPS,
                        Direction::Right => r.x >= from.x + from.w - EPS,
                        Direction::Up => r.y + r.h <= from.y + EPS,
                        Direction::Down => r.y >= from.y + from.h - EPS,
                    }
            })
            .map(|(i, r)| {
                let (rx, ry) = r.center();
                let (dist, start, len, at, off) = match dir.axis() {
                    Axis::Horizontal => {
                        let d = (r.x - from.x - from.w).max(from.x - r.x - r.w);
                        (d, r.y, r.h, cy, (ry - cy).abs())
                    }
                    Axis::Vertical => {
                        let d = (r.y - from.y - from.h).max(from.y - r.y - r.h);
                        (d, r.x, r.w, cx, (rx - cx).abs())
                    }
                };
                // Primero lo que está enfrente, luego lo más próximo, luego lo más centrado.
                let facing = at >= start - EPS && at <= start + len + EPS;
                (*i, (!facing, dist.max(0.0).round() as i64, off))
            })
            .min_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
    }

    /// Mueve en `dir` la división más cercana a `id` que corre por ese eje.
    pub fn resize(&mut self, id: TileId, dir: Direction, step: f64) {
        /// `Some(true)` = la hoja está debajo y el ajuste ya se aplicó.
        fn walk(node: &mut Node, id: TileId, axis: Axis, delta: f64) -> Option<bool> {
            match node {
                Node::Leaf(l) => (*l == id).then_some(false),
                Node::Split {
                    axis: own,
                    ratio,
                    a,
                    b,
                } => {
                    let done = walk(a, id, axis, delta).or_else(|| walk(b, id, axis, delta))?;
                    if !done && *own == axis {
                        *ratio = (*ratio + delta).clamp(MIN_RATIO, 1.0 - MIN_RATIO);
                        return Some(true);
                    }
                    Some(done)
                }
            }
        }
        let delta = match dir {
            Direction::Right | Direction::Down => step,
            Direction::Left | Direction::Up => -step,
        };
        if let Some(root) = &mut self.root {
            walk(root, id, dir.axis(), delta);
        }
    }

    pub fn set_ratio(&mut self, path: &[bool], value: f64) {
        let mut node = self.root.as_mut();
        for second in path {
            node = match node {
                Some(Node::Split { a, b, .. }) => Some(if *second { b } else { a }),
                _ => return,
            };
        }
        if let Some(Node::Split { ratio, .. }) = node {
            *ratio = value.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
        }
    }

    /// Cambia la orientación de la división que contiene directamente a `id`.
    pub fn toggle_axis(&mut self, id: TileId) {
        fn walk(node: &mut Node, id: TileId) {
            if let Node::Split { axis, a, b, .. } = node {
                let is = |n: &Node| matches!(n, Node::Leaf(l) if *l == id);
                if is(a) || is(b) {
                    *axis = match axis {
                        Axis::Horizontal => Axis::Vertical,
                        Axis::Vertical => Axis::Horizontal,
                    };
                } else {
                    walk(a, id);
                    walk(b, id);
                }
            }
        }
        if let Some(root) = &mut self.root {
            walk(root, id);
        }
    }

    /// Saca `id` de su sitio y lo coloca junto al lado `side` de `target`, abarcando
    /// hasta `span` celdas alineadas con ella (`None` = todas las posibles).
    pub fn place(
        &self,
        id: TileId,
        target: TileId,
        side: Direction,
        span: Option<usize>,
        area: Rect,
    ) -> Option<Placement> {
        let mut rest = self.clone();
        rest.remove(id);
        let rects = rest.layout(area, 0.0);
        let row = aligned(&rects, target, side);
        let wanted = span.unwrap_or(row.len()).clamp(1, row.len().max(1));
        // Un reparto en molinillo no cabe en un árbol binario: se prueba con menos.
        (1..=wanted).rev().find_map(|n| {
            let root = carve(&rects, row.get(..n)?, id, side)?;
            Some(Placement {
                tree: Tree { root: Some(root) },
                span: n,
                available: row.len(),
            })
        })
    }

    /// Como `place`, pero a lo largo de todo un borde del área.
    pub fn place_at_border(&self, id: TileId, side: Direction, area: Rect) -> Option<Tree> {
        let mut rest = self.clone();
        rest.remove(id);
        let rects = rest.layout(area, 0.0);
        let border = edge(&area, side);
        let row: Vec<TileId> = rects
            .iter()
            .filter(|(_, r)| (edge(r, side) - border).abs() < ALIGNED)
            .map(|(i, _)| *i)
            .collect();
        let root = carve(&rects, &row, id, side)?;
        Some(Tree { root: Some(root) })
    }

    /// Da a todas las celdas la misma superficie.
    pub fn balance(&mut self) {
        fn walk(node: &mut Node) -> f64 {
            match node {
                Node::Leaf(_) => 1.0,
                Node::Split { ratio, a, b, .. } => {
                    let (na, nb) = (walk(a), walk(b));
                    *ratio = na / (na + nb);
                    na + nb
                }
            }
        }
        if let Some(root) = &mut self.root {
            walk(root);
        }
    }
}

/// Resultado de colocar una celda junto a otras.
pub struct Placement {
    pub tree: Tree,
    /// Cuántas celdas abarca.
    pub span: usize,
    /// Cuántas podría abarcar como mucho.
    pub available: usize,
}

/// Diferencia, en píxeles, por debajo de la cual dos bordes están alineados.
const ALIGNED: f64 = 1.0;

fn edge(r: &Rect, side: Direction) -> f64 {
    match side {
        Direction::Left => r.x,
        Direction::Right => r.x + r.w,
        Direction::Up => r.y,
        Direction::Down => r.y + r.h,
    }
}

/// Inicio y fin de `r` a lo largo del lado `side`.
fn extent(r: &Rect, side: Direction) -> (f64, f64) {
    match side.axis() {
        Axis::Horizontal => (r.y, r.y + r.h),
        Axis::Vertical => (r.x, r.x + r.w),
    }
}

/// Celdas contiguas con el lado `side` alineado con el de `target`: primero ella,
/// después las que le siguen y, al final, las anteriores.
fn aligned(rects: &[(TileId, Rect)], target: TileId, side: Direction) -> Vec<TileId> {
    let Some((_, from)) = rects.iter().find(|(i, _)| *i == target) else {
        return Vec::new();
    };
    let same: Vec<_> = rects
        .iter()
        .filter(|(_, r)| (edge(r, side) - edge(from, side)).abs() < ALIGNED)
        .map(|(i, r)| (*i, extent(r, side)))
        .collect();
    let (mut start, mut end) = extent(from, side);
    let mut row = vec![target];
    while let Some((i, e)) = same.iter().find(|(_, e)| (e.0 - end).abs() < ALIGNED) {
        row.push(*i);
        end = e.1;
    }
    while let Some((i, e)) = same.iter().find(|(_, e)| (e.1 - start).abs() < ALIGNED) {
        row.push(*i);
        start = e.0;
    }
    row
}

/// Recorta las celdas de `row` por `side` y pone `id` en la franja que queda libre.
fn carve(rects: &[(TileId, Rect)], row: &[TileId], id: TileId, side: Direction) -> Option<Node> {
    let chosen = || {
        rects
            .iter()
            .filter(|(i, _)| row.contains(i))
            .map(|(_, r)| r)
    };
    let depth = chosen()
        .map(|r| match side.axis() {
            Axis::Horizontal => r.w,
            Axis::Vertical => r.h,
        })
        .reduce(f64::min)?
        / 2.0;
    let start = chosen().map(|r| extent(r, side).0).reduce(f64::min)?;
    let end = chosen().map(|r| extent(r, side).1).reduce(f64::max)?;
    let at = chosen().map(|r| edge(r, side)).next()?;

    let mut out = rects.to_vec();
    for (i, r) in &mut out {
        if row.contains(i) {
            match side {
                Direction::Left => (r.x, r.w) = (r.x + depth, r.w - depth),
                Direction::Right => r.w -= depth,
                Direction::Up => (r.y, r.h) = (r.y + depth, r.h - depth),
                Direction::Down => r.h -= depth,
            }
        }
    }
    let len = end - start;
    out.push((
        id,
        match side {
            Direction::Left => Rect::new(at, start, depth, len),
            Direction::Right => Rect::new(at - depth, start, depth, len),
            Direction::Up => Rect::new(start, at, len, depth),
            Direction::Down => Rect::new(start, at - depth, len, depth),
        },
    ));
    from_rects(&out)
}

/// Reconstruye el árbol a partir de la geometría, cortando de lado a lado por la
/// línea más centrada. `None` si no hay ningún corte limpio.
fn from_rects(rects: &[(TileId, Rect)]) -> Option<Node> {
    if let [(id, _)] = rects {
        return Some(Node::Leaf(*id));
    }
    let mut best: Option<(f64, Axis, f64, f64)> = None;
    for (axis, side) in [
        (Axis::Horizontal, Direction::Up),
        (Axis::Vertical, Direction::Left),
    ] {
        let ranges: Vec<_> = rects.iter().map(|(_, r)| extent(r, side)).collect();
        let start = ranges.iter().map(|r| r.0).reduce(f64::min)?;
        let end = ranges.iter().map(|r| r.1).reduce(f64::max)?;
        for &(cut, _) in &ranges {
            let clean = cut > start + ALIGNED
                && ranges
                    .iter()
                    .all(|r| r.1 <= cut + ALIGNED || r.0 >= cut - ALIGNED);
            let ratio = (cut - start) / (end - start);
            let off = (ratio - 0.5).abs();
            if clean && best.is_none_or(|b| off < b.0 - 1e-6) {
                best = Some((off, axis, cut, ratio));
            }
        }
    }
    let (_, axis, cut, ratio) = best?;
    let (a, b): (Vec<_>, Vec<_>) = rects.iter().partition(|(_, r)| match axis {
        Axis::Horizontal => r.x + r.w / 2.0 < cut,
        Axis::Vertical => r.y + r.h / 2.0 < cut,
    });
    if a.is_empty() || b.is_empty() {
        return None;
    }
    Some(Node::Split {
        axis,
        ratio,
        a: Box::new(from_rects(&a)?),
        b: Box::new(from_rects(&b)?),
    })
}

fn find_leaf(node: &mut Node, id: TileId) -> Option<&mut Node> {
    if matches!(node, Node::Leaf(l) if *l == id) {
        return Some(node);
    }
    match node {
        Node::Split { a, b, .. } => find_leaf(a, id).or_else(|| find_leaf(b, id)),
        Node::Leaf(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1600.0,
        h: 900.0,
    };

    /// 1 a la izquierda; 2 arriba a la derecha; 3 abajo a la derecha.
    fn three() -> Tree {
        let mut t = Tree::default();
        t.insert(1, None, AREA, 0.0);
        t.insert(2, Some(1), AREA, 0.0);
        t.insert(3, Some(2), AREA, 0.0);
        t
    }

    fn rect(t: &Tree, id: TileId) -> Rect {
        t.layout(AREA, 0.0)
            .iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
    }

    #[test]
    fn insert_splits_the_longest_side() {
        let t = three();
        assert_eq!(rect(&t, 1), Rect::new(0.0, 0.0, 800.0, 900.0));
        assert_eq!(rect(&t, 2), Rect::new(800.0, 0.0, 800.0, 450.0));
        assert_eq!(rect(&t, 3), Rect::new(800.0, 450.0, 800.0, 450.0));
    }

    #[test]
    fn tiles_cover_the_area_minus_gaps_without_overlap() {
        let mut t = Tree::default();
        for id in 0..13 {
            t.insert(id, t.biggest(AREA, 6.0), AREA, 6.0);
        }
        let rects = t.layout(AREA, 6.0);
        assert_eq!(rects.len(), 13);
        for (i, (_, a)) in rects.iter().enumerate() {
            assert!(a.x >= 0.0 && a.x + a.w <= 1600.001 && a.y + a.h <= 900.001);
            for (_, b) in &rects[i + 1..] {
                let apart = a.x + a.w <= b.x + 0.001
                    || b.x + b.w <= a.x + 0.001
                    || a.y + a.h <= b.y + 0.001
                    || b.y + b.h <= a.y + 0.001;
                assert!(apart, "{a:?} {b:?}");
            }
        }
        let sizes: Vec<f64> = rects.iter().map(|(_, r)| r.w * r.h).collect();
        let max = sizes.iter().cloned().fold(0.0, f64::max);
        let min = sizes.iter().cloned().fold(f64::MAX, f64::min);
        assert!(max / min < 2.5);
    }

    #[test]
    fn remove_gives_space_to_the_sibling() {
        let mut t = three();
        assert_eq!(t.remove(3), Some(2));
        assert_eq!(rect(&t, 2), Rect::new(800.0, 0.0, 800.0, 900.0));
        assert_eq!(t.remove(1), Some(2));
        assert_eq!(t.remove(2), None);
        assert!(t.is_empty());
    }

    #[test]
    fn neighbors_follow_the_geometry() {
        let t = three();
        assert_eq!(t.neighbor(2, Direction::Left, AREA), Some(1));
        assert_eq!(t.neighbor(3, Direction::Left, AREA), Some(1));
        assert_eq!(t.neighbor(2, Direction::Down, AREA), Some(3));
        assert_eq!(t.neighbor(3, Direction::Up, AREA), Some(2));
        assert_eq!(t.neighbor(1, Direction::Left, AREA), None);
        assert!(t.neighbor(1, Direction::Right, AREA).is_some());
    }

    #[test]
    fn swap_exchanges_places() {
        let mut t = three();
        let (one, three_) = (rect(&t, 1), rect(&t, 3));
        t.swap(1, 3);
        assert_eq!(rect(&t, 3), one);
        assert_eq!(rect(&t, 1), three_);
    }

    #[test]
    fn resize_moves_the_nearest_fence_on_that_axis() {
        let mut t = three();
        t.resize(3, Direction::Left, 0.1);
        assert!((rect(&t, 1).w - 640.0).abs() < 0.001);
        assert!((rect(&t, 2).h - 450.0).abs() < 0.001);
        t.resize(3, Direction::Down, 0.1);
        assert!((rect(&t, 2).h - 540.0).abs() < 0.001);
        for _ in 0..50 {
            t.resize(3, Direction::Left, 0.1);
        }
        assert!(rect(&t, 1).w > 0.0);
    }

    #[test]
    fn handles_address_their_split() {
        let mut t = three();
        let handles = t.handles(AREA, 0.0);
        assert_eq!(handles.len(), 2);
        assert_eq!(handles[1].pos, 450.0);
        t.set_ratio(&handles[1].path, 0.25);
        assert_eq!(rect(&t, 2).h, 225.0);
        assert_eq!(rect(&t, 1).w, 800.0);
    }

    /// Cuadrícula de 3 columnas y 2 filas: 1 2 3 / 4 5 6, más 7 abajo del todo.
    fn grid() -> Tree {
        let cell =
            |i: u64, col: f64, row: f64| (i, Rect::new(col * 500.0, row * 300.0, 500.0, 300.0));
        let mut rects: Vec<_> = (0..6)
            .map(|i| cell(i + 1, (i % 3) as f64, (i / 3) as f64))
            .collect();
        rects.push((7, Rect::new(0.0, 600.0, 1500.0, 300.0)));
        Tree {
            root: from_rects(&rects),
        }
    }

    const GRID: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1500.0,
        h: 900.0,
    };

    fn near(t: &Tree, id: TileId, want: Rect) {
        let r = t
            .layout(GRID, 0.0)
            .iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1;
        let off = [r.x - want.x, r.y - want.y, r.w - want.w, r.h - want.h];
        assert!(off.iter().all(|d| d.abs() < 1.0), "{r:?} != {want:?}");
    }

    #[test]
    fn place_spans_the_requested_columns() {
        // Al sacar la 7, su hueco pasa a la segunda fila: 300 y 600.
        for (span, width) in [(1, 500.0), (2, 1000.0), (3, 1500.0), (9, 1500.0)] {
            let p = grid().place(7, 1, Direction::Up, Some(span), GRID).unwrap();
            assert_eq!((p.span, p.available), (span.min(3), 3));
            near(&p.tree, 7, Rect::new(0.0, 0.0, width, 150.0));
            near(&p.tree, 1, Rect::new(0.0, 150.0, 500.0, 150.0));
            near(&p.tree, 6, Rect::new(1000.0, 300.0, 500.0, 600.0));
        }
        // Desde la última columna se extiende hacia atrás.
        let p = grid().place(7, 6, Direction::Down, Some(2), GRID).unwrap();
        near(&p.tree, 7, Rect::new(500.0, 600.0, 1000.0, 300.0));
    }

    #[test]
    fn place_spans_rows_too() {
        let p = grid().place(7, 2, Direction::Left, Some(2), GRID).unwrap();
        assert_eq!(p.span, 2);
        near(&p.tree, 7, Rect::new(500.0, 0.0, 250.0, 900.0));
    }

    #[test]
    fn border_takes_a_whole_row_or_column() {
        let t = grid().place_at_border(5, Direction::Up, GRID).unwrap();
        let top = t.layout(GRID, 0.0).iter().find(|(i, _)| *i == 5).unwrap().1;
        assert!(top.y == 0.0 && (top.w - 1500.0).abs() < 1.0);
        let t = grid().place_at_border(5, Direction::Right, GRID).unwrap();
        let right = t.layout(GRID, 0.0).iter().find(|(i, _)| *i == 5).unwrap().1;
        assert!((right.h - 900.0).abs() < 1.0 && (right.x + right.w - 1500.0).abs() < 1.0);
    }

    #[test]
    fn place_never_loses_or_overlaps_tiles() {
        let mut t = grid();
        let sides = [
            Direction::Up,
            Direction::Right,
            Direction::Down,
            Direction::Left,
        ];
        for step in 0..400_u64 {
            let (id, target) = (step * 5 % 7 + 1, step * 3 % 7 + 1);
            if id == target {
                continue;
            }
            let side = sides[(step / 3 % 4) as usize];
            let span = Some((step % 4 + 1) as usize);
            t = t
                .place(id, target, side, span, GRID)
                .expect("siempre cabe una")
                .tree;
            if step % 10 == 0 {
                t.balance();
            }
            let mut ids = t.ids();
            ids.sort();
            assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7]);
            let total: f64 = t.layout(GRID, 0.0).iter().map(|(_, r)| r.w * r.h).sum();
            assert!((total - 1500.0 * 900.0).abs() < 1.0);
        }
    }

    #[test]
    fn toggle_and_balance() {
        let mut t = three();
        t.toggle_axis(3);
        assert_eq!(rect(&t, 3), Rect::new(1200.0, 0.0, 400.0, 900.0));
        t.balance();
        for id in 1..=3 {
            assert!((rect(&t, id).w - 1600.0 / 3.0).abs() < 0.001);
        }
    }
}
