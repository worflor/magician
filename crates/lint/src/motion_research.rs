use super::*;
use std::io::Write;

fn read(pak: &vpk::Vpk, path: &str) -> Value {
    let bytes = pak.read(pak.find(path).unwrap_or_else(|| panic!("{path} is missing"))).unwrap();
    resource::kv3_block(&bytes, b"DATA").unwrap().unwrap()
}

#[test]
#[ignore = "requires local VPKs and writes a research trace"]
fn export_compiled_motion() {
    let env = |name| std::env::var(name).expect("see docs/research/motion-continuity.md");
    let stock = vpk::Vpk::open(env("MAGICIAN_MOTION_STOCK")).unwrap();
    let subject = vpk::Vpk::open(env("MAGICIAN_MOTION_PAK")).unwrap();
    let clips = env("MAGICIAN_MOTION_CLIPS");
    let out_path = env("MAGICIAN_MOTION_OUT");
    let mut out = std::io::BufWriter::new(std::fs::File::create(out_path).unwrap());
    writeln!(out, "[").unwrap();
    for (index, path) in clips.split(',').enumerate() {
        if index > 0 {
            writeln!(out, ",").unwrap();
        }
        // paths and bone identifiers come from Source 2. Debug formatting quotes these ASCII strings.
        let clip = read(&subject, path);
        let skeleton_path = crate::deep::compiled(clip.get("m_skeleton").unwrap().as_str().unwrap());
        if let Some(entry) = subject.find(&skeleton_path) {
            assert_eq!(subject.read(entry).unwrap(), stock.read(stock.find(&skeleton_path).unwrap()).unwrap(), "replacement skeleton differs");
        }
        let skeleton = read(&stock, &skeleton_path);
        let names: Vec<_> = skeleton.get("m_boneIDs").unwrap().as_array().iter().map(|v| v.as_str().unwrap()).collect();
        let parents = skeleton.get("m_parentIndices").unwrap().numbers();
        let reference: Vec<_> = skeleton
            .get("m_parentSpaceReferencePose").unwrap().as_array().iter()
            .map(|t| Pose::from_reference(&t.numbers()).rot).collect();
        let duration = clip.get("m_flDuration").and_then(Value::as_f64).unwrap_or(0.0);
        let additive = clip.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false);
        assert_eq!(names.len(), parents.len());
        assert_eq!(names.len(), reference.len());
        assert!(std::iter::once(path).chain(names.iter().copied()).all(|s| s.bytes().all(|b| b.is_ascii_graphic())));
        assert!(duration.is_finite());
        let mut frames = Vec::<Vec<_>>::new();
        visit_clip_poses(&clip, |frame, _, pose| {
            if frames.len() == frame {
                frames.push(Vec::new());
            }
            let [x, y, z, w] = pose.rot;
            let [a, b, c] = pose.pos;
            let values = [x, y, z, w, a, b, c, pose.scale];
            assert!(values.iter().all(|v| v.is_finite()));
            frames[frame].push(values);
        }).unwrap();
        let declared_frames = clip.get("m_nNumFrames").and_then(Value::as_f64).unwrap() as usize;
        assert!(frames.len() == 1 || frames.len() == declared_frames);
        assert!(frames.iter().all(|f| f.len() == names.len()));
        write!(out, "{{\"clip\":{path:?},\"duration\":{duration:?},\"additive\":{additive},\"bones\":{names:?},\"parents\":{parents:?},\"reference_rotations\":{reference:?},\"frames\":[").unwrap();
        for (i, frame) in frames.iter().enumerate() {
            if i > 0 {
                write!(out, ",").unwrap();
            }
            write!(out, "{frame:?}").unwrap();
        }
        write!(out, "]}}").unwrap();
    }
    writeln!(out, "]").unwrap();
    out.flush().unwrap();
}

#[test]
#[ignore = "requires the audited release and local game VPK"]
fn audit_release_motion() {
    let env = |key| std::env::var(key).unwrap();
    let stock = vpk::Vpk::open(env("MAGICIAN_MOTION_STOCK")).unwrap();
    let pak = vpk::Vpk::open(env("MAGICIAN_MOTION_PAK")).unwrap();
    let get = |archive: &vpk::Vpk, path: &str| archive.find(path).and_then(|e| archive.read(e).ok());
    let resolve = |p: &str| get(&pak, p).or_else(|| get(&stock, p));
    let decode = |bytes: &[u8]| resource::kv3_block(bytes, b"DATA").and_then(Result::ok);
    let finger_policy = std::env::var("MAGICIAN_MOTION_FINGER_POLICY").ok().map(|s| {
        let limits: Vec<f64> = s.split(',').map(|v| v.parse().unwrap()).collect();
        <[f64; 7]>::try_from(limits).expect("three thumb limits, three finger limits, then slack")
    });
    let mut shipped = BTreeSet::new();
    let mut queue = Vec::new();
    for entry in &pak.entries {
        if entry.path.ends_with(".vnmclip_c") {
            shipped.insert(entry.path.clone());
        }
        if entry.path.ends_with(".vnmgraph_c") {
            queue.push(entry.path.clone());
        }
        if entry.path.ends_with(".vmdl_c") {
            queue.extend(played(&pak.read(entry).unwrap(), &resolve));
        }
    }
    let model = crate::deep::compiled(&env("MAGICIAN_MOTION_MODEL"));
    queue.extend(played(&resolve(&model).expect("hero model missing"), &resolve));
    let mut reached = BTreeSet::new();
    let mut missing_graph = Vec::new();
    while let Some(path) = queue.pop() {
        if !reached.insert(path.clone()) || !path.ends_with(".vnmgraph_c") {
            continue;
        }
        if let Some(graph) = resolve(&path).and_then(|b| resource::parse(&b).ok()) {
            queue.extend(graph.ext_refs.iter().map(|r| r.compiled_path())
                         .filter(|p| p.ends_with(".vnmclip_c") || p.ends_with(".vnmgraph_c")));
        } else {
            missing_graph.push(path);
        }
    }
    let reachable_clips: BTreeSet<_> = reached.into_iter().filter(|p| p.ends_with(".vnmclip_c")).collect();
    println!("inventory\t{}\t{}\t{}", shipped.len(), reachable_clips.len(), missing_graph.len());
    for path in missing_graph {
        println!("unread_graph\t{path}");
    }
    for path in shipped.union(&reachable_clips) {
        let origin = if shipped.contains(path) { "shipped" } else { "stock" };
        let Some(b) = resolve(path) else {
            println!("unread\t{origin}\t{path}\tmissing");
            continue;
        };
        let Some(d) = decode(&b) else {
            println!("unread\t{origin}\t{path}\tclip DATA");
            continue;
        };
        let original = (origin == "shipped").then(|| get(&stock, path)).flatten();
        let same_bytes = origin == "stock" || original.as_ref().is_some_and(|bytes| bytes == &b);
        let secondary = d.get("m_secondaryAnimations").map_or(0, |x| x.as_array().len());
        let additive = d.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false);
        let sk = d.get("m_skeleton").and_then(Value::as_str).map(crate::deep::compiled);
        let Some(skeleton) = sk.and_then(|p| resolve(&p)).and_then(|b| decode(&b)) else {
            println!("unread\t{origin}\t{path}\tskeleton");
            continue;
        };
        let bones = skeleton.get("m_boneIDs").map_or(0, |v| v.as_array().len());
        let tracks = d.get("m_trackCompressionSettings").map_or(0, |v| v.as_array().len());
        let mut samples = 0u64;
        let mut frames = 0usize;
        let mut invalid = 0u64;
        let mut max_rotation = 0.0f64;
        let mut max_translation = 0.0f64;
        let mut actual_fingers = Vec::new();
        let finger_check = origin == "shipped" && finger_policy.is_some();
        let mut previous = vec![Pose::IDENTITY; tracks];
        if let Err(e) = visit_clip_poses(&d, |frame, bone, pose| {
            frames = frame + 1;
            samples += 1;
            let qn = pose.rot.iter().map(|v| v*v).sum::<f64>();
            if !qn.is_finite() || (qn-1.0).abs() > 0.001 || !pose.scale.is_finite() || !pose.pos.iter().all(|v| v.is_finite()) {
                invalid += 1;
            }
            if frame != 0 {
                let jump = previous[bone].from(&pose);
                max_rotation = max_rotation.max(jump.degrees);
                max_translation = max_translation.max(jump.units);
            }
            previous[bone] = pose;
            if finger_check {
                actual_fingers.push(pose);
            }
        }) {
            println!("unread\t{origin}\t{path}\t{e}");
            continue;
        }
        let expected_frames = d.get("m_nNumFrames").and_then(Value::as_f64).unwrap_or(0.0) as usize;
        if tracks != bones || (frames != 1 && frames != expected_frames) {
            println!("layout_mismatch\t{origin}\t{path}\t{bones}/{tracks} bones/tracks\t{expected_frames}/{frames} frames");
        }
        println!("clip\t{origin}\t{path}\t{additive}\t{same_bytes}\t{bones}\t{tracks}\t{frames}\t{samples}\t{invalid}\t{secondary}\t{max_rotation:.4}\t{max_translation:.4}");
        if let Some(root) = d.get("m_rootMotion") {
            let transforms = root.get("m_transforms").map(Value::as_array).unwrap_or(&[]);
            let valid_transform = |v: &Value| {
                let n = v.numbers();
                n.len() == 8 && n.iter().all(|x| x.is_finite())
                    && (n[4..].iter().map(|x| x*x).sum::<f64>() - 1.0).abs() <= 0.001
            };
            let bad = transforms.iter().filter(|v| !valid_transform(v)).count()
                + usize::from(root.get("m_totalDelta").is_some_and(|v| !valid_transform(v)));
            println!("root_motion\t{origin}\t{path}\t{}\t{bad}", transforms.len());
        }
        if let Some(limits) = finger_policy.filter(|_| finger_check) {
            let reference = original.as_deref().and_then(decode);
            audit_fingers(path, &d, reference.as_ref(), &skeleton, &actual_fingers, limits);
        }
    }
}

fn audit_fingers(path: &str, clip: &Value, stock: Option<&Value>, skeleton: &Value, poses: &[Pose], limits: [f64; 7]) {
    let additive = |d: &Value| d.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false);
    let Some(stock) = stock.filter(|d| !additive(d) && !additive(clip) &&
        ["m_skeleton", "m_nNumFrames", "m_flDuration"].iter().all(|k| d.get(k) == clip.get(k))) else {
        println!("finger_unscored\t{path}\tno matching absolute stock timeline");
        return;
    };
    let names = skeleton.get("m_boneIDs").unwrap().as_array();
    let bind = skeleton.get("m_parentSpaceReferencePose").unwrap().as_array();
    let mut samples = Vec::new();
    if visit_clip_poses(stock, |_, _, pose| samples.push(pose)).is_err() || samples.len() != poses.len() || names.is_empty() || names.len() != bind.len() {
        println!("finger_unscored\t{path}\tincompatible decoded data");
        return;
    }
    let mut worst = None::<(f64, &str, usize)>;
    let mut checked = 0usize;
    for (i, (reference, sample)) in samples.into_iter().zip(poses).enumerate() {
        let joint = i % names.len();
        let Some(name) = names[joint].as_str() else { continue };
        let mut parts = name.split('_');
        if parts.next() != Some("finger") { continue }
        let offset = match parts.next() {
            Some("thumb") => 0,
            Some("index" | "middle" | "ring" | "pinky") => 3,
            _ => continue,
        };
        let Some(chain) = parts.next().and_then(|j| j.parse::<usize>().ok()).filter(|&j| j < 3) else { continue };
        if !matches!(parts.next(), Some("L" | "R")) || parts.next().is_some() { continue }
        let bind_pose = Pose::from_reference(&bind[joint].numbers());
        let floor = (-limits[offset+chain]).min(rotation_delta(bind_pose, reference)[2]) - limits[6];
        let excess = floor - rotation_delta(bind_pose, *sample)[2];
        if worst.is_none_or(|(previous, _, _)| excess > previous) {
            worst = Some((excess, name, i / names.len()));
        }
        checked += 1;
    }
    if let Some((excess, bone, frame)) = worst {
        println!("finger_policy\t{path}\t{checked}\t{excess:.8}\t{bone}\t{frame}");
    } else {
        println!("finger_unscored\t{path}\tno supported joints");
    }
}
