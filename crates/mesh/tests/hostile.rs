//! Counts, offsets and numbers a stranger's model or export can name that the readers must refuse, not believe.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use mesh::glb::{parse_json, Glb, Json};
use mesh::model::{Attribute, Draw, IndexBuffer, Mesh, Model, VertexBuffer};
use resource::kv3::Value;

#[test]
fn an_index_sequence_count_past_the_buffer_is_an_error() {
    for count in [usize::MAX, usize::MAX - 4, 1 << 40] {
        assert!(mesh::meshopt::decode_index_sequence(count, &[0xd0, 0, 0, 0, 0]).is_err());
    }
}

#[test]
fn a_vertex_buffer_that_would_decode_past_a_gigabyte_is_refused() {
    // all-zero planes: the control bytes of a block of 32 vertices of 256 bytes are 64
    let mut buf = vec![0u8; 17 << 20];
    buf[0] = 0xa1;
    let e = mesh::meshopt::decode_vertex_buffer(8 << 20, 256, &buf).unwrap_err();
    assert!(e.contains("1 GiB"), "{e}");
}

/// A model of one triangle, three float positions, in raw buffers.
fn model() -> Model {
    let data: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    let attrs = vec![Attribute { semantic: "POSITION".into(), index: 0, format: 6, offset: 0, shader_semantic: String::new() }];
    let draw = Draw { material: "materials/x.vmat".into(), primitive: String::new(), base_vertex: 0, vertex_count: 3, start_index: 0, index_count: 3, applied_index_offset: 0, index_buffer: 0, vertex_buffers: vec![(0, 0)], uv_density: 0.0, alpha: 1.0 };
    let mesh = Mesh {
        name: "body".into(),
        mesh_index: 0,
        data_block: 0,
        lod_mask: 1,
        group_mask: u64::MAX,
        vbs: vec![VertexBuffer { block: 0, count: 3, stride: 12, attrs, data: Ok(data), encoded_bytes: 36 }],
        ibs: vec![IndexBuffer { block: 0, count: 3, size: 2, data: Ok(vec![0, 1, 2]) }],
        draws: vec![draw],
        bones: vec![],
        bone_weight_count: 0,
        morph: false,
    };
    Model { meshes: vec![mesh], default_group_mask: u64::MAX, ..Default::default() }
}

#[test]
fn a_lod_past_the_mask_has_no_surfaces() {
    let m = model();
    assert_eq!(m.surfaces(0).0.len(), 1);
    for lod in [64, 65, u32::MAX] {
        assert!(m.surfaces(lod).0.is_empty());
    }
}

#[test]
fn draw_calls_that_repeat_one_range_without_end_are_not_all_read() {
    let mut m = model();
    m.meshes[0].ibs[0].data = Ok((0..30_000).map(|i| i % 3).collect());
    m.meshes[0].draws[0].index_count = 30_000;
    let d = m.meshes[0].draws[0].clone();
    m.meshes[0].draws = vec![d; 100_000];
    for (surfaces, notes) in [m.surfaces(0), m.every_surface()] {
        assert_eq!(surfaces.len(), 4, "four times what the buffer holds");
        assert!(notes.len() == 1 && notes[0].contains("more indices than"), "{notes:?}");
    }
}

/// A glb of `body`: one primitive over `positions` (with `kind` as the accessor's type) and `indices`.
fn glb(kind: &str, positions: &[f32], indices: &[u16]) -> Vec<u8> {
    let mut bin: Vec<u8> = positions.iter().flat_map(|f| f.to_le_bytes()).collect();
    let at = bin.len();
    bin.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
    let components = if kind == "SCALAR" { 1 } else { 3 };
    let json = format!(
        r#"{{"bufferViews":[{{"byteOffset":0}},{{"byteOffset":{at}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"{kind}"}},{{"bufferView":1,"componentType":5123,"count":{},"type":"SCALAR"}}],"meshes":[{{"name":"x.body","primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]}}"#,
        positions.len() / components,
        indices.len()
    );
    let mut j = json.into_bytes();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    for x in [2u32, 0, j.len() as u32] {
        out.extend(x.to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(&j);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(&bin);
    sized(out)
}

/// A glb with its own length written into its header.
fn sized(mut glb: Vec<u8>) -> Vec<u8> {
    let n = glb.len() as u32;
    glb[8..12].copy_from_slice(&n.to_le_bytes());
    glb
}

const TRI: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];

#[test]
fn an_export_that_agrees_proves_the_model() {
    let p = mesh::prove(&model(), &glb("VEC3", &TRI, &[0, 1, 2])).unwrap();
    assert!(p.ok() && p.vertices == 3, "{:?}", p.failures);
}

#[test]
fn a_position_that_is_not_a_number_fails_the_proof() {
    let mut bad = TRI;
    bad[4] = f32::NAN;
    let p = mesh::prove(&model(), &glb("VEC3", &bad, &[0, 1, 2])).unwrap();
    assert!(!p.ok() && p.max_position_error.is_infinite(), "{p:?}");
}

#[test]
fn an_export_or_a_model_that_points_past_its_own_data_is_reported_not_a_panic() {
    let good = glb("VEC3", &TRI, &[0, 1, 2]);
    // an index past the export's vertices, positions that are not three numbers each, none at all
    for g in [glb("VEC3", &TRI, &[0, 1, 900]), glb("SCALAR", &TRI[..3], &[0, 1, 2]), glb("VEC3", &[], &[0, 1, 2])] {
        assert!(mesh::prove(&model(), &g).map_or(true, |p| !p.ok()));
    }
    let breaks: [fn(&mut Mesh); 9] = [
        |m| m.draws[0].index_buffer = 9,
        |m| m.draws[0].vertex_buffers.clear(),
        |m| m.draws[0].vertex_buffers = vec![(9, 0)],
        |m| m.draws[0].start_index = u32::MAX,
        |m| m.draws[0].index_count = u32::MAX,
        |m| m.draws[0].base_vertex = u32::MAX,
        |m| m.vbs[0].stride = usize::MAX / 2,
        |m| m.vbs[0].attrs[0].offset = u32::MAX,
        |m| m.vbs[0].attrs[0].format = 9999,
    ];
    for (i, f) in breaks.iter().enumerate() {
        let mut m = model();
        f(&mut m.meshes[0]);
        assert!(mesh::prove(&m, &good).map_or(true, |p| !p.ok()), "break {i}");
    }
}

#[test]
fn an_accessor_that_never_advances_is_refused() {
    let json = parse_json(r#"{"bufferViews":[{"byteStride":0}],"accessors":[{"bufferView":0,"componentType":5126,"count":1e30,"type":"VEC3"}]}"#).unwrap();
    assert!(Glb { json, bin: vec![0; 12] }.accessor(0).is_err());
}

#[test]
fn json_reads_surrogate_pairs_and_refuses_what_is_not_json() {
    assert_eq!(parse_json(r#""\uD83D\uDE00""#).unwrap(), Json::Str("\u{1F600}".into()));
    assert_eq!(parse_json(r#""a\uD83Db\uDE00\/""#).unwrap(), Json::Str("a\u{fffd}b\u{fffd}/".into()));
    assert_eq!(parse_json(r#""\uD83D\u0041""#).unwrap(), Json::Str("\u{fffd}A".into()));
    for bad in ["+1", ".5", "1.", "01", "-", "1e", "1e999", r#""\q""#, r#""\u+12a""#, r#""\u12""#] {
        assert!(parse_json(bad).is_err(), "{bad}");
    }
    for (good, n) in [("0", 0.0), ("-0.5", -0.5), ("12.25e+2", 1225.0), ("1E-2", 0.01)] {
        assert_eq!(parse_json(good).unwrap(), Json::Num(n), "{good}");
    }
}

fn obj(m: Vec<(&str, Value)>) -> Value {
    Value::Object(m.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

#[test]
fn a_cloth_has_no_more_nodes_than_it_describes() {
    let names = Value::Array(vec![Value::Str("a".into()), Value::Str("b".into())]);
    let fe = obj(vec![("m_CtrlName", names), ("m_nNodeCount", Value::Int(i64::MAX))]);
    let c = mesh::cloth::from_value(&obj(vec![("m_pFeModel", fe)])).unwrap();
    assert_eq!(c.node_count, 2);
}

#[test]
fn many_chains_and_rods_are_grouped_quickly() {
    let n = 40_000;
    let names = Value::Array((0..n).map(|i| Value::Str(format!("bone{i}x"))).collect());
    let rods = Value::Array((0..n).map(|i| obj(vec![("nNode", Value::Array(vec![Value::Int(i), Value::Int((i + 1) % n)]))])).collect());
    let fe = obj(vec![("m_CtrlName", names), ("m_nNodeCount", Value::Int(n)), ("m_Rods", rods)]);
    let c = mesh::cloth::from_value(&obj(vec![("m_pFeModel", fe)])).unwrap();
    let t = std::time::Instant::now();
    let (chains, _) = mesh::cloth::chains(&c);
    assert!(chains.len() == n as usize && chains.iter().all(|c| c.rods_out == 2));
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

#[test]
fn a_proof_reads_eight_influence_streams_as_surfaces_do() {
    // `R16G16B16A16_UINT` here is eight one-byte indices and `R16G16B16A16_UNORM` eight one-byte weights
    let mut m = model();
    let mesh = &mut m.meshes[0];
    let mut data = Vec::new();
    for p in TRI.chunks(3) {
        p.iter().for_each(|f| data.extend(f.to_le_bytes()));
        data.extend([1, 0, 0, 0, 0, 0, 0, 0]);
        data.extend([255, 0, 0, 0, 0, 0, 0, 0]);
    }
    mesh.vbs[0].stride = 28;
    mesh.vbs[0].data = Ok(data);
    for (semantic, format, offset) in [("BLENDINDICES", 12, 12), ("BLENDWEIGHT", 11, 20)] {
        mesh.vbs[0].attrs.push(Attribute { semantic: semantic.into(), index: 0, format, offset, shader_semantic: String::new() });
    }
    mesh.bones = ["root", "head"].map(|n| mesh::model::MeshBone { name: n.into(), inv_bind: [0.0; 12] }).to_vec();
    // the export: joints 0 = head, weighted 1
    let mut bin: Vec<u8> = TRI.iter().flat_map(|f| f.to_le_bytes()).collect();
    bin.extend([0u16, 1, 2, 0].iter().flat_map(|i| i.to_le_bytes()));
    bin.extend([0u8; 12]);
    (0..3).for_each(|_| bin.extend([1.0f32, 0.0, 0.0, 0.0].iter().flat_map(|f| f.to_le_bytes())));
    let json = br#"{"nodes":[{"name":"head"}],"skins":[{"joints":[0]}],"bufferViews":[{"byteOffset":0},{"byteOffset":36},{"byteOffset":44},{"byteOffset":56}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"},{"bufferView":2,"componentType":5121,"count":3,"type":"VEC4"},{"bufferView":3,"componentType":5126,"count":3,"type":"VEC4"}],"meshes":[{"name":"x.body","primitives":[{"attributes":{"POSITION":0,"JOINTS_0":2,"WEIGHTS_0":3},"indices":1}]}]}"#;
    let mut j = json.to_vec();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    let mut g = b"glTF".to_vec();
    for x in [2u32, 0, j.len() as u32] {
        g.extend(x.to_le_bytes());
    }
    g.extend(b"JSON");
    g.extend(&j);
    g.extend((bin.len() as u32).to_le_bytes());
    g.extend(b"BIN\0");
    g.extend(&bin);
    let p = mesh::prove(&m, &sized(g)).unwrap();
    assert!(p.ok() && p.joint_mismatches == 0, "{:?}", p.failures);
    assert!(p.max_weight_error < 1e-6, "{}", p.worst_weight);
}
