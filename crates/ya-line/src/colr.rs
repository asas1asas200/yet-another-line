//! Colour emoji fonts made fit for the application under Wine (ticket 50). The application's Qt
//! draws a colour glyph only when its base glyph, the glyph the text maps to, has ink: it measures
//! the base glyph before it asks DirectWrite for the colour layers. A COLR (version 0) font may
//! leave its base glyphs empty and draw everything in the layers, and then every emoji draws
//! nothing. [`outline_base_glyphs`] gives each empty base glyph its own layers as a composite
//! outline, so that it has the ink of the whole emoji; the layers and their colours stay as they
//! are. Only TrueType outlines (`glyf`) are handled; the font is otherwise left byte for byte.

/// A font after [`outline_base_glyphs`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outlined {
    /// The font's bytes: the input itself when no base glyph needed an outline.
    pub font: Vec<u8>,
    /// How many base glyphs were given an outline.
    pub outlined: usize,
}

/// Component flags of a composite glyph (OpenType's `glyf` table).
const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
const ARGS_ARE_XY_VALUES: u16 = 0x0002;
const WE_HAVE_A_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;

/// What OpenType's `head.checkSumAdjustment` is computed from.
const CHECKSUM_MAGIC: u32 = 0xB1B0_AFBA;

/// How deep composite glyphs may nest before the font is taken for a broken one.
const DEEPEST: u16 = 16;

fn u16_at(data: &[u8], at: usize) -> Result<u16, String> {
    data.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| format!("the font ends before byte {}", at + 2))
}

fn i16_at(data: &[u8], at: usize) -> Result<i16, String> {
    u16_at(data, at).map(|v| v as i16)
}

fn u32_at(data: &[u8], at: usize) -> Result<u32, String> {
    data.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| format!("the font ends before byte {}", at + 4))
}

/// One table of the font: its tag, and where its bytes are.
#[derive(Debug, Clone)]
struct Table {
    tag: [u8; 4],
    offset: usize,
    length: usize,
}

/// The font's tables, in the order its directory lists them.
fn tables(font: &[u8]) -> Result<Vec<Table>, String> {
    match u32_at(font, 0)? {
        0x0001_0000 | 0x7472_7565 => {}
        0x4F54_544F => return Err("the font has CFF outlines, not TrueType ones".into()),
        0x7474_6366 => return Err("the file is a font collection".into()),
        _ => return Err("the file is not an OpenType font".into()),
    }
    let count = usize::from(u16_at(font, 4)?);
    let mut tables = Vec::with_capacity(count);
    for i in 0..count {
        let at = 12 + 16 * i;
        let record = font
            .get(at..at + 16)
            .ok_or("the font ends inside its table directory")?;
        let tag = [record[0], record[1], record[2], record[3]];
        let offset = u32_at(font, at + 8)? as usize;
        let length = u32_at(font, at + 12)? as usize;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > font.len())
        {
            return Err(format!(
                "the table {} lies outside the font",
                String::from_utf8_lossy(&tag)
            ));
        }
        tables.push(Table {
            tag,
            offset,
            length,
        });
    }
    Ok(tables)
}

fn find<'a>(font: &'a [u8], tables: &[Table], tag: &[u8; 4]) -> Result<&'a [u8], String> {
    tables
        .iter()
        .find(|t| &t.tag == tag)
        .map(|t| &font[t.offset..t.offset + t.length])
        .ok_or_else(|| format!("the font has no {} table", String::from_utf8_lossy(tag)))
}

/// What a glyph adds to a composite that uses it: its points and contours once flattened, and
/// how deep its own components nest (0 for a simple glyph).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Weight {
    points: u32,
    contours: u32,
    depth: u16,
}

/// The outline an empty base glyph is given: the glyphs it is made of, in drawing order, their
/// box, and its own [`Weight`].
#[derive(Debug, Clone, Default)]
struct Plan {
    parts: Vec<u16>,
    bounds: [i16; 4],
    weight: Weight,
}

/// The font's glyphs, as `loca` cuts `glyf`.
struct Glyphs<'a> {
    glyf: &'a [u8],
    offsets: Vec<usize>,
}

impl Glyphs<'_> {
    fn data(&self, glyph: u16) -> Result<&[u8], String> {
        let g = usize::from(glyph);
        let (start, end) = match (self.offsets.get(g), self.offsets.get(g + 1)) {
            (Some(&start), Some(&end)) => (start, end),
            _ => return Err(format!("glyph {glyph} is not in the font")),
        };
        if start > end || end > self.glyf.len() {
            return Err(format!("glyph {glyph} lies outside the glyf table"));
        }
        Ok(&self.glyf[start..end])
    }

    /// The glyph's box, `(xMin, yMin, xMax, yMax)`; `None` for a glyph with no outline.
    fn bounds(&self, glyph: u16) -> Result<Option<[i16; 4]>, String> {
        let data = self.data(glyph)?;
        if data.is_empty() {
            return Ok(None);
        }
        Ok(Some([
            i16_at(data, 2)?,
            i16_at(data, 4)?,
            i16_at(data, 6)?,
            i16_at(data, 8)?,
        ]))
    }

    /// The glyphs a composite glyph is made of; none for a simple glyph.
    fn components(&self, glyph: u16) -> Result<Vec<u16>, String> {
        let data = self.data(glyph)?;
        if data.is_empty() || i16_at(data, 0)? >= 0 {
            return Ok(Vec::new());
        }
        let mut at = 10;
        let mut found = Vec::new();
        loop {
            let flags = u16_at(data, at)?;
            found.push(u16_at(data, at + 2)?);
            at += 4;
            at += if flags & ARG_1_AND_2_ARE_WORDS != 0 {
                4
            } else {
                2
            };
            if flags & WE_HAVE_A_SCALE != 0 {
                at += 2;
            } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
                at += 4;
            } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
                at += 8;
            }
            if flags & MORE_COMPONENTS == 0 {
                return Ok(found);
            }
        }
    }

    /// The glyph's [`Weight`], the way `maxp` counts it.
    fn weight(&self, glyph: u16, level: u16) -> Result<Weight, String> {
        if level > DEEPEST {
            return Err(format!("glyph {glyph}'s components nest too deep"));
        }
        let data = self.data(glyph)?;
        if data.is_empty() {
            return Ok(Weight::default());
        }
        let contours = i16_at(data, 0)?;
        if contours >= 0 {
            let contours = u16::try_from(contours).unwrap_or(0);
            let points = if contours == 0 {
                0
            } else {
                u32::from(u16_at(data, 10 + 2 * (usize::from(contours) - 1))?) + 1
            };
            return Ok(Weight {
                points,
                contours: u32::from(contours),
                depth: 0,
            });
        }
        let mut total = Weight::default();
        for component in self.components(glyph)? {
            let part = self.weight(component, level + 1)?;
            total.points += part.points;
            total.contours += part.contours;
            total.depth = total.depth.max(part.depth);
        }
        total.depth += 1;
        Ok(total)
    }
}

/// The COLR table's version-0 base glyphs, each with its layers' glyphs in drawing order.
fn base_glyphs(colr: &[u8]) -> Result<Vec<(u16, Vec<u16>)>, String> {
    match u16_at(colr, 0)? {
        0 => {}
        version => return Err(format!("COLR version {version} is not version 0")),
    }
    let count = usize::from(u16_at(colr, 2)?);
    let bases = u32_at(colr, 4)? as usize;
    let layers = u32_at(colr, 8)? as usize;
    let layer_count = usize::from(u16_at(colr, 12)?);
    let mut found = Vec::with_capacity(count);
    for i in 0..count {
        let at = bases + 6 * i;
        let glyph = u16_at(colr, at)?;
        let first = usize::from(u16_at(colr, at + 2)?);
        let number = usize::from(u16_at(colr, at + 4)?);
        if first + number > layer_count {
            return Err(format!("glyph {glyph}'s layers are not in the COLR table"));
        }
        let mut glyphs = Vec::with_capacity(number);
        for layer in first..first + number {
            glyphs.push(u16_at(colr, layers + 4 * layer)?);
        }
        found.push((glyph, glyphs));
    }
    Ok(found)
}

/// The sum OpenType's table checksums and `head.checkSumAdjustment` use: of the bytes as
/// big-endian 32-bit numbers, the last one padded with zeros.
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn put_u16(data: &mut [u8], at: usize, value: u16) {
    data[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

/// Gives each empty base glyph of the font's COLR table a composite outline of its layers' glyphs,
/// each once and at no offset, its box theirs and its left side bearing that box's left edge. The
/// font must have TrueType outlines and a COLR table of version 0. A font none of whose base
/// glyphs is empty comes back as it was.
pub fn outline_base_glyphs(font: &[u8]) -> Result<Outlined, String> {
    let tables = tables(font)?;
    let head = find(font, &tables, b"head")?;
    let maxp = find(font, &tables, b"maxp")?;
    let hhea = find(font, &tables, b"hhea")?;
    let hmtx = find(font, &tables, b"hmtx")?;
    let loca = find(font, &tables, b"loca")?;
    let glyf = find(font, &tables, b"glyf")?;
    let colr = find(font, &tables, b"COLR")?;
    if u32_at(maxp, 0)? != 0x0001_0000 || maxp.len() < 32 {
        return Err("the font's maxp table is not TrueType's".into());
    }
    let count = usize::from(u16_at(maxp, 4)?);
    let long = match i16_at(head, 50)? {
        0 => false,
        1 => true,
        other => return Err(format!("the font's loca format {other} is unknown")),
    };
    let offsets = (0..=count)
        .map(|g| {
            if long {
                u32_at(loca, 4 * g).map(|o| o as usize)
            } else {
                u16_at(loca, 2 * g).map(|o| 2 * usize::from(o))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let glyphs = Glyphs { glyf, offsets };
    let metrics = usize::from(u16_at(hhea, 34)?);
    if metrics == 0 || metrics > count || hmtx.len() < 4 * metrics + 2 * (count - metrics) {
        return Err("the font's hmtx table does not match its glyphs".into());
    }

    // The outline each empty base glyph gets, by glyph.
    // What each empty base glyph is to be made of, by glyph: found again until nothing changes, as
    // a layer may itself be a base glyph given an outline here.
    let bases = base_glyphs(colr)?;
    let mut plans: std::collections::BTreeMap<u16, Plan> = Default::default();
    loop {
        let mut added = false;
        for (base, layers) in &bases {
            if plans.contains_key(base)
                || usize::from(*base) >= count
                || !glyphs.data(*base)?.is_empty()
            {
                continue;
            }
            let mut plan = Plan::default();
            let mut bounds: Option<[i16; 4]> = None;
            for layer in layers {
                if plan.parts.contains(layer) {
                    continue;
                }
                let (b, weight) = match plans.get(layer) {
                    Some(planned) => (Some(planned.bounds), planned.weight),
                    None => (glyphs.bounds(*layer)?, glyphs.weight(*layer, 1)?),
                };
                let Some(b) = b else {
                    continue;
                };
                plan.parts.push(*layer);
                plan.weight.points += weight.points;
                plan.weight.contours += weight.contours;
                plan.weight.depth = plan.weight.depth.max(weight.depth);
                bounds = Some(match bounds {
                    None => b,
                    Some(a) => [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ],
                });
            }
            let Some(bounds) = bounds else {
                continue;
            };
            plan.bounds = bounds;
            plan.weight.depth += 1;
            plans.insert(*base, plan);
            added = true;
        }
        if !added {
            break;
        }
    }
    let mut new: std::collections::BTreeMap<u16, (Vec<u8>, i16)> = Default::default();
    let mut elements = u16_at(maxp, 28)?;
    let mut depth = u16_at(maxp, 30)?;
    let mut points = u32::from(u16_at(maxp, 10)?);
    let mut contours = u32::from(u16_at(maxp, 12)?);
    for (base, plan) in &plans {
        let mut glyph = Vec::with_capacity(10 + 8 * plan.parts.len() + 2);
        glyph.extend_from_slice(&(-1i16).to_be_bytes());
        for edge in plan.bounds {
            glyph.extend_from_slice(&edge.to_be_bytes());
        }
        for (i, part) in plan.parts.iter().enumerate() {
            let mut flags = ARG_1_AND_2_ARE_WORDS | ARGS_ARE_XY_VALUES;
            if i + 1 < plan.parts.len() {
                flags |= MORE_COMPONENTS;
            }
            glyph.extend_from_slice(&flags.to_be_bytes());
            glyph.extend_from_slice(&part.to_be_bytes());
            glyph.extend_from_slice(&[0, 0, 0, 0]);
        }
        // A glyph starts at an offset `loca` can name in either of its formats.
        while !glyph.len().is_multiple_of(4) {
            glyph.push(0);
        }
        let too_many = || format!("glyph {base}'s outline would be too large for the font");
        elements = elements.max(u16::try_from(plan.parts.len()).map_err(|_| too_many())?);
        depth = depth.max(plan.weight.depth);
        points = points.max(plan.weight.points);
        contours = contours.max(plan.weight.contours);
        new.insert(*base, (glyph, plan.bounds[0]));
    }
    if new.is_empty() {
        return Ok(Outlined {
            font: font.to_vec(),
            outlined: 0,
        });
    }
    let too_large = || "the font's outlines would be too large".to_owned();

    // glyf and loca anew, every other glyph's bytes as they were.
    let mut glyf_new: Vec<u8> = Vec::with_capacity(glyf.len());
    let mut starts: Vec<usize> = Vec::with_capacity(count + 1);
    for g in 0..count {
        starts.push(glyf_new.len());
        let g = u16::try_from(g).map_err(|_| too_large())?;
        match new.get(&g) {
            Some((outline, _)) => glyf_new.extend_from_slice(outline),
            None => glyf_new.extend_from_slice(glyphs.data(g)?),
        }
    }
    starts.push(glyf_new.len());
    let long_now = long || glyf_new.len() > 2 * 0xFFFF || starts.iter().any(|s| s % 2 != 0);
    let mut loca_new = Vec::with_capacity((count + 1) * if long_now { 4 } else { 2 });
    for start in &starts {
        if long_now {
            let start = u32::try_from(*start).map_err(|_| too_large())?;
            loca_new.extend_from_slice(&start.to_be_bytes());
        } else {
            let half = u16::try_from(start / 2).map_err(|_| too_large())?;
            loca_new.extend_from_slice(&half.to_be_bytes());
        }
    }
    let mut head_new = head.to_vec();
    put_u16(&mut head_new, 50, u16::from(long_now));
    head_new[8..12].copy_from_slice(&[0, 0, 0, 0]);
    let mut maxp_new = maxp.to_vec();
    put_u16(
        &mut maxp_new,
        10,
        u16::try_from(points).map_err(|_| too_large())?,
    );
    put_u16(
        &mut maxp_new,
        12,
        u16::try_from(contours).map_err(|_| too_large())?,
    );
    put_u16(&mut maxp_new, 28, elements);
    put_u16(&mut maxp_new, 30, depth);
    let mut hmtx_new = hmtx.to_vec();
    for (base, (_, left)) in &new {
        let g = usize::from(*base);
        let at = if g < metrics {
            4 * g + 2
        } else {
            4 * metrics + 2 * (g - metrics)
        };
        hmtx_new[at..at + 2].copy_from_slice(&left.to_be_bytes());
    }

    // The font again: the directory in its order, each table where its order among the font's
    // tables puts it, on a four-byte boundary.
    let replaced = |table: &Table| -> Vec<u8> {
        match &table.tag {
            b"glyf" => glyf_new.clone(),
            b"loca" => loca_new.clone(),
            b"head" => head_new.clone(),
            b"maxp" => maxp_new.clone(),
            b"hmtx" => hmtx_new.clone(),
            _ => font[table.offset..table.offset + table.length].to_vec(),
        }
    };
    let directory_end = 12 + 16 * tables.len();
    let mut out = font[..directory_end].to_vec();
    let mut by_place: Vec<usize> = (0..tables.len()).collect();
    by_place.sort_by_key(|&i| (tables[i].offset, i));
    let mut placed = vec![(0usize, 0usize, 0u32); tables.len()];
    for i in by_place {
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        let data = replaced(&tables[i]);
        placed[i] = (out.len(), data.len(), checksum(&data));
        out.extend_from_slice(&data);
    }
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    let mut head_at = None;
    for (i, (offset, length, sum)) in placed.into_iter().enumerate() {
        let at = 12 + 16 * i;
        out[at + 4..at + 8].copy_from_slice(&sum.to_be_bytes());
        out[at + 8..at + 12].copy_from_slice(
            &u32::try_from(offset)
                .map_err(|_| too_large())?
                .to_be_bytes(),
        );
        out[at + 12..at + 16].copy_from_slice(
            &u32::try_from(length)
                .map_err(|_| too_large())?
                .to_be_bytes(),
        );
        if &tables[i].tag == b"head" {
            head_at = Some(offset);
        }
    }
    let head_at = head_at.expect("the font has a head table, found above");
    let adjustment = CHECKSUM_MAGIC.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    Ok(Outlined {
        font: out,
        outlined: new.len(),
    })
}

/// A small COLR font for tests elsewhere: one empty base glyph whose two layers have outlines.
#[cfg(test)]
pub(crate) fn sample_font() -> Vec<u8> {
    tests::emoji(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A simple glyph: one contour of `n` points in the box `b`.
    fn simple(b: [i16; 4], n: u16) -> Vec<u8> {
        let mut g = Vec::new();
        g.extend_from_slice(&1i16.to_be_bytes());
        for v in b {
            g.extend_from_slice(&v.to_be_bytes());
        }
        g.extend_from_slice(&(n - 1).to_be_bytes());
        g.extend_from_slice(&0u16.to_be_bytes());
        // Flags, then coordinates, enough bytes for the reader here, which reads no further.
        g.extend(std::iter::repeat_n(0u8, usize::from(n) * 3));
        while !g.len().is_multiple_of(2) {
            g.push(0);
        }
        g
    }

    /// A font with these glyphs and COLR base glyphs, in the short `loca` format unless `long`.
    fn font(glyphs: &[Vec<u8>], bases: &[(u16, &[u16])], long: bool, colr_version: u16) -> Vec<u8> {
        let count = u16::try_from(glyphs.len()).unwrap();
        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for g in glyphs {
            if long {
                loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
            } else {
                loca.extend_from_slice(&u16::try_from(glyf.len() / 2).unwrap().to_be_bytes());
            }
            glyf.extend_from_slice(g);
        }
        if long {
            loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        } else {
            loca.extend_from_slice(&u16::try_from(glyf.len() / 2).unwrap().to_be_bytes());
        }
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        put_u16(&mut head, 50, u16::from(long));
        let mut maxp = vec![0u8; 32];
        maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        put_u16(&mut maxp, 4, count);
        let mut hhea = vec![0u8; 36];
        put_u16(&mut hhea, 34, 2);
        let mut hmtx = Vec::new();
        for _ in 0..2 {
            hmtx.extend_from_slice(&1000u16.to_be_bytes());
            hmtx.extend_from_slice(&7i16.to_be_bytes());
        }
        for _ in 2..count {
            hmtx.extend_from_slice(&7i16.to_be_bytes());
        }
        let mut colr = Vec::new();
        colr.extend_from_slice(&colr_version.to_be_bytes());
        colr.extend_from_slice(&u16::try_from(bases.len()).unwrap().to_be_bytes());
        colr.extend_from_slice(&14u32.to_be_bytes());
        let layers_at = 14 + 6 * bases.len();
        colr.extend_from_slice(&u32::try_from(layers_at).unwrap().to_be_bytes());
        let layer_count: usize = bases.iter().map(|(_, l)| l.len()).sum();
        colr.extend_from_slice(&u16::try_from(layer_count).unwrap().to_be_bytes());
        let mut first = 0u16;
        for (glyph, layers) in bases {
            colr.extend_from_slice(&glyph.to_be_bytes());
            colr.extend_from_slice(&first.to_be_bytes());
            colr.extend_from_slice(&u16::try_from(layers.len()).unwrap().to_be_bytes());
            first += u16::try_from(layers.len()).unwrap();
        }
        for (_, layers) in bases {
            for (i, layer) in layers.iter().enumerate() {
                colr.extend_from_slice(&layer.to_be_bytes());
                colr.extend_from_slice(&u16::try_from(i).unwrap().to_be_bytes());
            }
        }
        let tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"COLR", colr),
            (b"glyf", glyf),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
            (b"loca", loca),
            (b"maxp", maxp),
        ];
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&u16::try_from(tables.len()).unwrap().to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut offset = 12 + 16 * tables.len();
        let mut data = Vec::new();
        for (tag, table) in &tables {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&checksum(table).to_be_bytes());
            out.extend_from_slice(&u32::try_from(offset).unwrap().to_be_bytes());
            out.extend_from_slice(&u32::try_from(table.len()).unwrap().to_be_bytes());
            data.extend_from_slice(table);
            while !data.len().is_multiple_of(4) {
                data.push(0);
            }
            offset = 12 + 16 * tables.len() + data.len();
        }
        out.extend_from_slice(&data);
        out
    }

    fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> &'a [u8] {
        find(font, &tables(font).unwrap(), tag).unwrap()
    }

    /// Glyph 1 is an empty base glyph whose layers are glyphs 2 and 3 (2 twice); glyph 4 is a base
    /// glyph with an outline of its own; glyph 5 is an empty base glyph whose one layer is glyph 1;
    /// glyph 6 is an empty base glyph whose one layer is itself.
    pub(super) fn emoji(long: bool) -> Vec<u8> {
        font(
            &[
                simple([0, 0, 500, 700], 4),
                Vec::new(),
                simple([10, -20, 300, 400], 4),
                simple([-5, 30, 900, 800], 3),
                simple([0, 0, 100, 100], 4),
                Vec::new(),
                Vec::new(),
            ],
            &[(1, &[2, 3, 2]), (4, &[2]), (5, &[1]), (6, &[6])],
            long,
            0,
        )
    }

    #[test]
    fn an_empty_base_glyph_becomes_a_composite_of_its_layers_and_others_stay() {
        for long in [false, true] {
            let before = emoji(long);
            let after = outline_base_glyphs(&before).unwrap();
            assert_eq!(after.outlined, 2, "long={long}");
            let font = &after.font;
            let glyphs = Glyphs {
                glyf: table(font, b"glyf"),
                offsets: (0..=7)
                    .map(|g| {
                        let loca = table(font, b"loca");
                        if i16_at(table(font, b"head"), 50).unwrap() == 1 {
                            u32_at(loca, 4 * g).unwrap() as usize
                        } else {
                            2 * usize::from(u16_at(loca, 2 * g).unwrap())
                        }
                    })
                    .collect(),
            };
            // Each layer once, in drawing order, in the box of both.
            assert_eq!(glyphs.components(1).unwrap(), [2, 3], "long={long}");
            assert_eq!(glyphs.bounds(1).unwrap(), Some([-5, -20, 900, 800]));
            // A base glyph with an outline of its own, and one with no outlined layer, as they were.
            assert_eq!(glyphs.bounds(4).unwrap(), Some([0, 0, 100, 100]));
            // A layer outlined here counts; a glyph that is its own layer has nothing to show.
            assert_eq!(glyphs.components(5).unwrap(), [1]);
            assert_eq!(glyphs.bounds(5).unwrap(), Some([-5, -20, 900, 800]));
            assert!(glyphs.data(6).unwrap().is_empty());
            for g in [0u16, 2, 3, 4] {
                assert!(glyphs.bounds(g).unwrap().is_some(), "glyph {g}");
            }
            // Its left side bearing is its box's left edge; the others' stay.
            let hmtx = table(font, b"hmtx");
            assert_eq!(i16_at(hmtx, 6).unwrap(), -5);
            assert_eq!(i16_at(hmtx, 8 + 2 * 3).unwrap(), -5);
            assert_eq!(i16_at(hmtx, 2).unwrap(), 7);
            assert_eq!(i16_at(hmtx, 8 + 2).unwrap(), 7);
            assert_eq!(i16_at(hmtx, 8 + 2 * 4).unwrap(), 7);
            // maxp counts the new composites: two components at most, nested two levels in glyph
            // 5, 7 points and 2 contours flattened.
            let maxp = table(font, b"maxp");
            assert_eq!(u16_at(maxp, 28).unwrap(), 2);
            assert_eq!(u16_at(maxp, 30).unwrap(), 2);
            assert_eq!(u16_at(maxp, 10).unwrap(), 7);
            assert_eq!(u16_at(maxp, 12).unwrap(), 2);
            assert_eq!(u16_at(maxp, 4).unwrap(), 7);
            // The other tables are as they were.
            for tag in [b"COLR", b"hhea"] {
                assert_eq!(table(font, tag), table(&before, tag));
            }
        }
    }

    #[test]
    fn the_checksums_are_the_ones_opentype_asks_for() {
        let font = outline_base_glyphs(&emoji(false)).unwrap().font;
        assert_eq!(font.len() % 4, 0);
        assert_eq!(checksum(&font), CHECKSUM_MAGIC);
        for table in tables(&font).unwrap() {
            let at = 12
                + 16 * tables(&font)
                    .unwrap()
                    .iter()
                    .position(|t| t.tag == table.tag)
                    .unwrap();
            let mut data = font[table.offset..table.offset + table.length].to_vec();
            if &table.tag == b"head" {
                data[8..12].copy_from_slice(&[0, 0, 0, 0]);
            }
            assert_eq!(u32_at(&font, at + 4).unwrap(), checksum(&data));
            assert_eq!(table.offset % 4, 0);
        }
    }

    #[test]
    fn processing_is_the_same_each_time_and_a_processed_font_comes_back_as_it_is() {
        let once = outline_base_glyphs(&emoji(false)).unwrap();
        assert_eq!(outline_base_glyphs(&emoji(false)).unwrap(), once);
        let twice = outline_base_glyphs(&once.font).unwrap();
        assert_eq!((twice.outlined, &twice.font), (0, &once.font));
    }

    #[test]
    fn a_font_with_nothing_to_outline_is_given_back_byte_for_byte() {
        let plain = font(
            &[simple([0, 0, 1, 1], 4), simple([0, 0, 1, 1], 4)],
            &[(1, &[0])],
            false,
            0,
        );
        assert_eq!(
            outline_base_glyphs(&plain).unwrap(),
            Outlined {
                font: plain.clone(),
                outlined: 0
            }
        );
    }

    #[test]
    fn a_short_loca_that_would_overflow_becomes_a_long_one() {
        // Layers that fill glyf to just under what the short format can name (131,070 bytes),
        // and base glyphs whose outlines push it past.
        let mut glyphs = vec![simple([0, 0, 1, 1], 4)];
        let layer = simple([0, 0, 10, 10], 1000);
        glyphs.extend((0..43).map(|_| layer.clone()));
        let layers: Vec<u16> = (1..=43).collect();
        let base = u16::try_from(glyphs.len()).unwrap();
        glyphs.extend((0..8).map(|_| Vec::new()));
        let bases: Vec<(u16, &[u16])> = (base..base + 8).map(|b| (b, &layers[..])).collect();
        let before = font(&glyphs, &bases, false, 0);
        assert_eq!(i16_at(table(&before, b"head"), 50).unwrap(), 0);
        assert!(table(&before, b"glyf").len() <= 2 * 0xFFFF);
        let after = outline_base_glyphs(&before).unwrap();
        assert_eq!(after.outlined, 8);
        assert!(table(&after.font, b"glyf").len() > 2 * 0xFFFF);
        assert_eq!(i16_at(table(&after.font, b"head"), 50).unwrap(), 1);
        assert_eq!(table(&after.font, b"loca").len(), 4 * (glyphs.len() + 1));
    }

    #[test]
    fn fonts_it_cannot_handle_are_refused_with_a_reason() {
        let mut cff = emoji(false);
        cff[0..4].copy_from_slice(b"OTTO");
        assert!(outline_base_glyphs(&cff).unwrap_err().contains("CFF"));
        let mut collection = emoji(false);
        collection[0..4].copy_from_slice(b"ttcf");
        assert!(
            outline_base_glyphs(&collection)
                .unwrap_err()
                .contains("collection")
        );
        let colr1 = font(
            &[simple([0, 0, 1, 1], 4), Vec::new()],
            &[(1, &[0])],
            false,
            1,
        );
        assert!(
            outline_base_glyphs(&colr1)
                .unwrap_err()
                .contains("version 1")
        );
        let short = emoji(false);
        assert!(outline_base_glyphs(&short[..40]).is_err());
        // A table directory that points past the end.
        let mut broken = emoji(false);
        let len = broken.len();
        broken.truncate(len - 8);
        assert!(outline_base_glyphs(&broken).is_err());
        // A layer outside the COLR table's layers.
        let mut bad_layer = emoji(false);
        let colr = tables(&bad_layer)
            .unwrap()
            .into_iter()
            .find(|t| &t.tag == b"COLR")
            .unwrap();
        put_u16(&mut bad_layer, colr.offset + 12, 1);
        assert!(outline_base_glyphs(&bad_layer).is_err());
    }
}
