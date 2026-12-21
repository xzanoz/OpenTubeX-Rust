//! Port of `src/renderer/helpers/player/vrLayout.js`. The unit tests below
//! mirror `tests/unit/vr-layout.test.mjs`.
//!
//! Shaka, the WebM reader and raw-deflate decompression stay with the
//! caller: it supplies the WebM video layout (the port in
//! `webm_projection.rs`) and inflates a `dfl8` mesh payload up to the
//! byte limit it is handed, where the JS uses `DecompressionStream`.
//! The segment is read right away, so callers may change it afterwards.

/// A mesh in Shaka's coordinates, where the view starts looking at +X with
/// +Z to its right, and with texture coordinates from the top left of the eye.
#[derive(Clone, Debug, PartialEq)]
pub struct VrMesh {
    pub vertices: Vec<f32>,
    pub texture_coords: Vec<f32>,
    pub indices: Vec<u32>,
}

/// How a VR video's frames hold the view: the part of each frame that the
/// left eye fills, as `[x, y, width, height]` from the top left, and the
/// mesh that maps it onto the sphere, if the stream has one. `key`
/// identifies the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct VrLayout {
    pub eye: [f64; 4],
    pub mesh: Option<VrMesh>,
    pub key: String,
}

/// What the caller read from a WebM segment, as `readWebmVideoLayout` in
/// `webmProjection.js` returns it.
#[derive(Clone, Debug, PartialEq)]
pub struct WebmVideoLayout {
    pub stereo_mode: i64,
    pub projection_type: Option<i64>,
    pub projection_private: Option<Vec<u8>>,
}

// MP4 `st3d` stereo modes, in the order of the specification.
const MP4_EYES: [[f64; 4]; 3] = [
    [0.0, 0.0, 1.0, 1.0],
    [0.0, 0.0, 1.0, 0.5],
    [0.0, 0.0, 0.5, 1.0],
];
const WEBM_MESH_PROJECTION: i64 = 3;
// Shaka draws with 16-bit indices, and WebGL 2 reserves 0xFFFF to restart primitives.
const MAX_VERTICES: u32 = 0xFFFF;
// Limits the work that a stream's mesh can cause; YouTube's have a few thousand triangles.
const MAX_INDICES: i64 = 3 * 0x20000;
const MAX_MESH_BYTES: usize = 0x1000000;

/// WebM StereoMode values.
fn webm_eye(stereo_mode: i64) -> Option<[f64; 4]> {
    match stereo_mode {
        0 => Some([0.0, 0.0, 1.0, 1.0]),
        1 => Some([0.0, 0.0, 0.5, 1.0]),
        2 => Some([0.0, 0.5, 1.0, 0.5]),
        3 => Some([0.0, 0.0, 1.0, 0.5]),
        11 => Some([0.5, 0.0, 0.5, 1.0]),
        _ => None,
    }
}

struct Metadata {
    eye: Option<[f64; 4]>,
    mesh: Option<Vec<u8>>,
}

/// Reads the layout of a VR video stream from its initialization segment.
/// YouTube's mesh streams describe it with Spherical Video V2 metadata: a
/// stereo mode, and a mesh that does not have to be equirectangular.
/// `None` when the data is no video initialization segment with a stereo
/// mode or a mesh. `inflate` decompresses a raw-deflate payload, giving
/// up (`None`, an empty mesh) past the byte limit; the JS promise rejects
/// on a corrupt stream instead.
pub fn read_vr_layout(
    bytes: &[u8],
    webm_layout: &impl Fn(&[u8]) -> Option<WebmVideoLayout>,
    inflate: &impl Fn(&[u8], usize) -> Option<Vec<u8>>,
) -> Option<VrLayout> {
    let metadata = match read_mp4_video_layout(bytes) {
        Some(metadata) => Some(metadata),
        None => read_webm_layout(bytes, webm_layout),
    }?;
    if metadata.eye.is_none() && metadata.mesh.is_none() {
        return None;
    }
    let eye = metadata.eye.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let key = format!(
        "{}:{}",
        eye.map(format_number).join(","),
        metadata
            .mesh
            .as_ref()
            .map(|mesh| mesh[..mesh.len().min(12)]
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(","))
            .unwrap_or_default()
    );
    let mesh = metadata
        .mesh
        .as_deref()
        .and_then(|mshp| decode_meshes(&inflate_mesh(mshp, inflate)));
    Some(VrLayout { eye, mesh, key })
}

/// JS number-to-string for the eye values, which are 0, 0.5 or 1.
fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn read_webm_layout(
    bytes: &[u8],
    webm_layout: &impl Fn(&[u8]) -> Option<WebmVideoLayout>,
) -> Option<Metadata> {
    let video = webm_layout(bytes)?;
    Some(Metadata {
        eye: webm_eye(video.stereo_mode),
        mesh: if video.projection_type == Some(WEBM_MESH_PROJECTION) {
            video.projection_private
        } else {
            None
        },
    })
}

/// moov > trak > mdia > minf > stbl > stsd > the visual sample entry >
/// st3d and sv3d > proj > mshp, which YouTube names ytmp.
fn read_mp4_video_layout(bytes: &[u8]) -> Option<Metadata> {
    if bytes.len() < 8 || read_type(bytes, 4) != Some(*b"ftyp") {
        return None;
    }

    let moov = find_box(bytes, 0, bytes.len(), b"moov")?;
    let mut current: Option<(usize, usize)> = None;
    for trak in find_boxes(bytes, moov.0, moov.1, b"trak") {
        let mdia = find_box(bytes, trak.0, trak.1, b"mdia");
        let hdlr = mdia.and_then(|mdia| find_box(bytes, mdia.0, mdia.1, b"hdlr"));
        // The full box header and pre_defined, then the handler type.
        if let Some(hdlr) = hdlr {
            if hdlr.1 >= hdlr.0 + 12 && read_type(bytes, hdlr.0 + 8) == Some(*b"vide") {
                current = mdia;
                break;
            }
        }
    }
    for box_type in [b"minf", b"stbl", b"stsd"] {
        current = current.and_then(|(start, end)| find_box(bytes, start, end, box_type));
    }
    let stsd = current?;
    // The stsd full box header and entry count, then the visual sample
    // entry's header and fields. A truncated entry holds neither a stereo
    // mode nor a mesh, and the WebM reader is not asked, as in the JS.
    let entry_start = stsd.0 + 8;
    let Some(entry_size) = read_uint32(bytes, entry_start) else {
        return Some(Metadata {
            eye: None,
            mesh: None,
        });
    };
    let entry = (
        entry_start + 8 + 78,
        (entry_start + entry_size as usize).min(stsd.1),
    );
    if entry.0 > entry.1 {
        return None;
    }

    let st3d = find_box(bytes, entry.0, entry.1, b"st3d");
    let stereo_mode =
        st3d.and_then(|st3d| (st3d.1 > st3d.0 + 4).then(|| bytes[st3d.0 + 4] as usize));

    let sv3d = find_box(bytes, entry.0, entry.1, b"sv3d");
    let projection = sv3d.and_then(|sv3d| find_box(bytes, sv3d.0, sv3d.1, b"proj"));
    let mesh = projection.and_then(|projection| {
        let mshp = find_box(bytes, projection.0, projection.1, b"ytmp")
            .or_else(|| find_box(bytes, projection.0, projection.1, b"mshp"))?;
        Some(bytes[mshp.0..mshp.1].to_vec())
    });
    Some(Metadata {
        eye: stereo_mode.and_then(|mode| MP4_EYES.get(mode).copied()),
        mesh,
    })
}

/// The payload of the first box of the type.
fn find_box(bytes: &[u8], start: usize, end: usize, box_type: &[u8; 4]) -> Option<(usize, usize)> {
    find_boxes(bytes, start, end, box_type).into_iter().next()
}

/// The payloads of the boxes of the type.
fn find_boxes(bytes: &[u8], start: usize, end: usize, box_type: &[u8; 4]) -> Vec<(usize, usize)> {
    let mut boxes = Vec::new();
    let mut offset = start;
    while offset + 8 <= end {
        let Some(size32) = read_uint32(bytes, offset) else {
            break;
        };
        let (size, header): (u64, usize) = match size32 {
            1 => {
                if offset + 16 > end {
                    break;
                }
                let high = read_uint32(bytes, offset + 8).unwrap_or(0) as u64;
                let low = read_uint32(bytes, offset + 12).unwrap_or(0) as u64;
                (high * 2u64.pow(32) + low, 16)
            }
            0 => ((end - offset) as u64, 8),
            size => (size as u64, 8),
        };
        if size < header as u64 {
            break;
        }
        if read_type(bytes, offset + 4) == Some(*box_type) {
            boxes.push((
                offset + header,
                (offset as u64 + size).min(end as u64) as usize,
            ));
        }
        offset = (offset as u64).saturating_add(size).min(usize::MAX as u64) as usize;
    }
    boxes
}

/// The payload of a mesh projection box: a full box header, a CRC, the
/// encoding, and the `mesh` boxes, raw or deflated.
fn inflate_mesh(mshp: &[u8], inflate: &impl Fn(&[u8], usize) -> Option<Vec<u8>>) -> Vec<u8> {
    if mshp.len() < 12 {
        return Vec::new();
    }
    let encoding = read_type(mshp, 8);
    let payload = &mshp[12..];
    if encoding == Some(*b"raw ") {
        return if payload.len() > MAX_MESH_BYTES {
            Vec::new()
        } else {
            payload.to_vec()
        };
    }
    if encoding != Some(*b"dfl8") {
        return Vec::new();
    }
    inflate(payload, MAX_MESH_BYTES)
        .filter(|bytes| bytes.len() <= MAX_MESH_BYTES)
        .unwrap_or_default()
}

/// Decodes the first `mesh` box, which is the left eye's for stereo video.
fn decode_meshes(bytes: &[u8]) -> Option<VrMesh> {
    let mesh_box = find_box(bytes, 0, bytes.len(), b"mesh")?;
    decode_mesh(&bytes[mesh_box.0..mesh_box.1])
}

/// Decodes a mesh from the Spherical Video V2 specification: a list of
/// coordinates, vertices that index them, and lists of triangles, strips
/// or fans that index the vertices. Indices are zigzag-encoded deltas.
fn decode_mesh(bytes: &[u8]) -> Option<VrMesh> {
    let mut reader = BitReader { bytes, bit: 0 };

    let coordinate_count = reader.read(32)? & 0x7FFF_FFFF;
    let mut coordinates = Vec::new();
    for _ in 0..coordinate_count {
        if reader.bit + 32 > bytes.len() * 8 {
            return None;
        }
        let at = reader.bit / 8;
        coordinates.push(f32::from_be_bytes(bytes[at..at + 4].try_into().ok()?));
        reader.bit += 32;
    }

    let vertex_count = reader.read(32)? & 0x7FFF_FFFF;
    if vertex_count == 0 || vertex_count > MAX_VERTICES {
        return None;
    }
    let coordinate_bits = ceil_log2(coordinate_count as u64 * 2);
    let mut vertices = Vec::new();
    let mut texture_coords = Vec::new();
    let mut index = [0i64; 5];
    for _ in 0..vertex_count {
        for slot in &mut index {
            *slot += reader.read_delta(coordinate_bits)?;
        }
        let mut values = [0f32; 5];
        for (value, at) in values.iter_mut().zip(index) {
            *value = *coordinates.get(usize::try_from(at).ok()?)?;
        }
        let [x, y, z, u, v] = values;
        // The mesh looks at -Z with +X to its right, and its texture
        // starts at the bottom left.
        vertices.extend([-z, y, x]);
        texture_coords.extend([u, 1.0 - v]);
    }
    reader.align_to_byte();

    let vertex_bits = ceil_log2(vertex_count as u64 * 2);
    let mut indices = Vec::new();
    let list_count = reader.read(32)?;
    for _ in 0..list_count {
        reader.read(8)?; // texture ID
        let list_type = reader.read(8)?;
        let count = reader.read(32)? as i64;
        let added = if list_type == 0 {
            count
        } else {
            3 * (count - 2)
        };
        if indices.len() as i64 + added > MAX_INDICES {
            return None;
        }
        let mut list = Vec::new();
        let mut vertex: i64 = 0;
        for _ in 0..count {
            vertex += reader.read_delta(vertex_bits)?;
            if vertex < 0 || vertex >= vertex_count as i64 {
                return None;
            }
            list.push(vertex as u32);
        }
        reader.align_to_byte();
        append_triangles(&mut indices, &list, list_type);
    }

    (!indices.is_empty()).then_some(VrMesh {
        vertices,
        texture_coords,
        indices,
    })
}

/// `Math.ceil(Math.log2(value))`, with the JS `-Infinity` for 0 reading no
/// bits, like 1.
fn ceil_log2(value: u64) -> u32 {
    if value <= 1 {
        0
    } else {
        64 - (value - 1).leading_zeros()
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    bit: usize,
}

impl BitReader<'_> {
    fn read(&mut self, bits: u32) -> Option<u32> {
        if self.bit + bits as usize > self.bytes.len() * 8 {
            return None;
        }
        let mut value: u64 = 0;
        for _ in 0..bits {
            value = value * 2 + ((self.bytes[self.bit >> 3] >> (7 - (self.bit & 7))) & 1) as u64;
            self.bit += 1;
        }
        Some(value as u32)
    }

    fn read_delta(&mut self, bits: u32) -> Option<i64> {
        let value = self.read(bits)? as i64;
        Some(if value % 2 == 0 {
            value / 2
        } else {
            -(value + 1) / 2
        })
    }

    fn align_to_byte(&mut self) {
        self.bit = self.bit.div_ceil(8) * 8;
    }
}

/// `list_type` 0 for triangles, 1 for a strip, 2 for a fan.
fn append_triangles(indices: &mut Vec<u32>, list: &[u32], list_type: u32) {
    if list_type == 0 {
        indices.extend_from_slice(&list[..list.len() - list.len() % 3]);
        return;
    }
    for i in 2..list.len() {
        let triangle = if list_type == 1 {
            [list[i - 2], list[i - 1], list[i]]
        } else {
            [list[0], list[i - 1], list[i]]
        };
        // Strips join their rows with degenerate triangles.
        if triangle[0] != triangle[1] && triangle[1] != triangle[2] && triangle[0] != triangle[2] {
            indices.extend(triangle);
        }
    }
}

fn read_uint32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn read_type(bytes: &[u8], offset: usize) -> Option<[u8; 4]> {
    bytes.get(offset..offset + 4)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BitWriter {
        bits: Vec<u8>,
    }

    impl BitWriter {
        fn write(&mut self, value: u64, length: u32) {
            for i in (0..length).rev() {
                self.bits.push(((value >> i) & 1) as u8);
            }
        }

        fn delta(&mut self, value: i64, length: u32) {
            self.write(
                if value >= 0 {
                    value as u64 * 2
                } else {
                    (-value as u64) * 2 - 1
                },
                length,
            );
        }

        fn align(&mut self) {
            while self.bits.len() % 8 != 0 {
                self.bits.push(0);
            }
        }

        fn bytes(&mut self) -> Vec<u8> {
            self.align();
            self.bits
                .chunks(8)
                .map(|chunk| chunk.iter().fold(0u8, |byte, bit| byte * 2 + bit))
                .collect()
        }
    }

    const COORDINATES: [f32; 4] = [-1.0, 0.0, 1.0, 0.5];
    // x, y, z, u and v of each vertex, as indices into COORDINATES.
    const VERTICES: [[i64; 5]; 4] = [
        [0, 1, 0, 1, 2],
        [2, 1, 0, 2, 2],
        [0, 2, 0, 1, 3],
        [2, 2, 0, 2, 3],
    ];
    // A strip with a degenerate join, like the ones YouTube's meshes use between rows.
    const STRIP: [i64; 6] = [0, 1, 2, 2, 1, 3];

    /// A Spherical Video V2 `mesh` box.
    fn mesh_box() -> Vec<u8> {
        let mut writer = BitWriter { bits: Vec::new() };
        writer.write(COORDINATES.len() as u64, 32);
        for coordinate in COORDINATES {
            writer.write(coordinate.to_bits() as u64, 32);
        }
        writer.write(VERTICES.len() as u64, 32);
        let mut previous = [0i64; 5];
        for vertex in VERTICES {
            for (i, index) in vertex.iter().enumerate() {
                writer.delta(index - previous[i], 3);
                previous[i] = *index;
            }
        }
        writer.align();
        writer.write(1, 32);
        writer.write(0, 8);
        writer.write(1, 8);
        writer.write(STRIP.len() as u64, 32);
        let mut previous_vertex = 0;
        for vertex in STRIP {
            writer.delta(vertex - previous_vertex, 3);
            previous_vertex = vertex;
        }
        box_bytes(b"mesh", &writer.bytes())
    }

    /// The payload of a deflated mesh projection box. The bytes after
    /// `dfl8` stand in for the deflate stream the caller's inflater reads.
    fn mshp_payload() -> Vec<u8> {
        let mut payload = vec![0, 0, 0, 0, 0x12, 0x34, 0x56, 0x78];
        payload.extend_from_slice(b"dfl8");
        payload.extend_from_slice(b"deflated mesh");
        payload
    }

    fn box_bytes(box_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let size = (payload.len() + 8) as u32;
        let mut bytes = size.to_be_bytes().to_vec();
        bytes.extend_from_slice(box_type);
        bytes.extend_from_slice(payload);
        bytes
    }

    fn mp4_init_segment(stereo_mode: Option<u8>, mesh: bool) -> Vec<u8> {
        let mut sample_entry_children = Vec::new();
        if let Some(mode) = stereo_mode {
            sample_entry_children.extend(box_bytes(b"st3d", &[0, 0, 0, 0, mode]));
        }
        if mesh {
            let proj = box_bytes(
                b"proj",
                &[
                    box_bytes(b"prhd", &[0; 16]),
                    box_bytes(b"ytmp", &mshp_payload()),
                ]
                .concat(),
            );
            sample_entry_children.extend(box_bytes(
                b"sv3d",
                &[box_bytes(b"svhd", &[0, 0, 0, 0, 0]), proj].concat(),
            ));
        }
        let stsd = box_bytes(
            b"stsd",
            &[
                vec![0, 0, 0, 0, 0, 0, 0, 1],
                box_bytes(b"av01", &[vec![0; 78], sample_entry_children].concat()),
            ]
            .concat(),
        );
        let trak = |handler: &[u8; 4], sample_description: Vec<u8>| {
            box_bytes(
                b"trak",
                &box_bytes(
                    b"mdia",
                    &[
                        box_bytes(
                            b"hdlr",
                            &[vec![0; 8], handler.to_vec(), vec![0; 13]].concat(),
                        ),
                        box_bytes(b"minf", &box_bytes(b"stbl", &sample_description)),
                    ]
                    .concat(),
                ),
            )
        };
        // An audio track comes first.
        let audio_stsd = box_bytes(
            b"stsd",
            &[vec![0, 0, 0, 0, 0, 0, 0, 1], box_bytes(b"mp4a", &[0; 28])].concat(),
        );
        let moov = box_bytes(
            b"moov",
            &[trak(b"soun", audio_stsd), trak(b"vide", stsd)].concat(),
        );
        [box_bytes(b"ftyp", b"dash\0\0\0\0"), moov].concat()
    }

    fn expected_mesh() -> VrMesh {
        VrMesh {
            // The mesh looks at -Z, Shaka's sphere at +X.
            vertices: vec![1.0, 0.0, -1.0, 1.0, 0.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0],
            // The mesh's texture starts at the bottom left, Shaka's at the top left.
            texture_coords: vec![0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 1.0, 0.5],
            indices: vec![0, 1, 2, 2, 1, 3],
        }
    }

    /// The caller's inflater: the payload is the marker the fixture wrote.
    fn inflate(payload: &[u8], _limit: usize) -> Option<Vec<u8>> {
        (payload == b"deflated mesh").then(mesh_box)
    }

    #[test]
    fn reads_the_left_eye_and_the_mesh_of_side_by_side_mp4_and_webm_streams() {
        // MP4 stereo mode 2 and WebM stereo mode 1 are both side by side.
        // The WebM reader is the caller's; here it reports what the JS
        // fixture's WebM segment holds.
        let mp4 = mp4_init_segment(Some(2), true);
        let layout = read_vr_layout(&mp4, &|_| None, &inflate).unwrap();
        assert_eq!(layout.eye, [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(layout.mesh, Some(expected_mesh()));

        let webm = [0x1a, 0x45, 0xdf, 0xa3];
        let layout = read_vr_layout(
            &webm,
            &|_| {
                Some(WebmVideoLayout {
                    stereo_mode: 1,
                    projection_type: Some(3),
                    projection_private: Some(mshp_payload()),
                })
            },
            &inflate,
        )
        .unwrap();
        assert_eq!(layout.eye, [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(layout.mesh, Some(expected_mesh()));
    }

    #[test]
    fn mono_streams_without_a_mesh_fill_the_frame_and_other_segments_have_no_layout() {
        // WebM's StereoMode defaults to mono.
        let mp4 = mp4_init_segment(Some(0), false);
        let layout = read_vr_layout(&mp4, &|_| None, &inflate).unwrap();
        assert_eq!(layout.eye, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(layout.mesh, None);

        let webm = [0x1a, 0x45, 0xdf, 0xa3];
        let layout = read_vr_layout(
            &webm,
            &|_| {
                Some(WebmVideoLayout {
                    stereo_mode: 0,
                    projection_type: None,
                    projection_private: None,
                })
            },
            &inflate,
        )
        .unwrap();
        assert_eq!(layout.eye, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(layout.mesh, None);

        assert_eq!(
            read_vr_layout(&mp4_init_segment(None, false), &|_| None, &inflate),
            None
        );
        assert_eq!(
            read_vr_layout(&[0x1a, 0x45, 0xdf, 0xa3, 0x80], &|_| None, &inflate),
            None
        );
        assert_eq!(read_vr_layout(&[0; 100], &|_| None, &inflate), None);
    }
}
