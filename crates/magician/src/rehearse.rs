//! Inspect the model and draws the supplied archives actually produce, without touching the game install.

use crate::{gamefiles::GameFiles, jsonout, modctx::ModCtx, resources::View, R};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, ExitCode};

fn read_mod(args: &[String]) -> Result<ModCtx, String> {
    match crate::flag(args, "--mod") {
        Some(p) => ModCtx::load(Path::new(&p), "--mod"),
        None => ModCtx::discover()?.ok_or("pass --mod or run inside a project".into()),
    }
}

fn selector(ctx: &ModCtx, args: &[String]) -> Result<String, String> {
    let material = grade::manifest::string(&ctx.text, "target", "material");
    let requested = crate::flag(args, "--part");
    if requested.is_some() && requested == grade::manifest::string(&ctx.text, "target", "part") {
        return material.ok_or_else(|| "the [target] part alias needs a material path".into());
    }
    requested.or(material)
        .ok_or("name a material path, mesh name or mesh#draw with --part, or set [target] material".into())
}

fn compiled(path: &str) -> String {
    lint::deep::compiled(&path.replace('\\', "/")).to_ascii_lowercase()
}

fn matches_part(surface: &mesh::Surface, part: &str) -> bool {
    surface.mesh.eq_ignore_ascii_case(part) || format!("{}#{}", surface.mesh, surface.draw).eq_ignore_ascii_case(part)
        || compiled(&surface.material) == compiled(part)
}

fn influences<'a>(surface: &'a mesh::Surface, model: &'a mesh::Model) -> impl Iterator<Item = (&'a str, f64)> + 'a {
    surface.joints.iter().zip(&surface.weights).flat_map(move |(joints, weights)| {
        joints.iter().zip(weights).filter_map(move |(&j, &w)| {
            model.skeleton.names.get(usize::from(j)).filter(|_| w > 0.0).map(|name| (name.as_str(), f64::from(w)))
        })
    })
}

struct Case {
    view: View,
    model: String,
    data: Vec<u8>,
    hero: String,
    part: String,
}

impl Case {
    fn load(ctx: &ModCtx, extra: &str, part: String, game: &Path) -> Result<Self, String> {
        let table = crate::heroes::Heroes::from_game(game)?;
        let hero = table.resolve(ctx.hero().as_deref().ok_or("set [mod] hero in the mod.toml")?)?;
        if hero.model.is_empty() { return Err(format!("{} has no installed model", hero.name)); }
        let model = compiled(&hero.model);
        let mut paks: Vec<_> = ctx.paks(Some(game))?.into_iter().map(|p| p.path).collect();
        if paks.is_empty() { return Err(format!("{} has no archives to inspect", ctx.label())); }
        if extra != "stock" {
            let path = Path::new(extra);
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
                paks.push(path.to_path_buf());
            } else {
                let over = ModCtx::load(path, "--over")?;
                let overlay = over.paks(Some(game))?;
                if overlay.is_empty() { return Err(format!("{} has no archives to mount", over.label())); }
                paks.extend(overlay.into_iter().map(|p| p.path));
            }
        }
        let view = View::open(&paks)?;
        let stock = GameFiles::open(game, None);
        let data = view.files.iter().find(|f| f.path == model).map(|f| f.data.clone())
            .or_else(|| lint::Game::read(&stock, &model)).ok_or_else(|| format!("could not read {model}"))?;
        Ok(Self { view, model, data, hero: hero.name.clone(), part })
    }

    fn provider(&self, path: &str, stock: &GameFiles) -> Option<String> {
        self.view.providers.get(path).map(|&i| self.view.archives[i].path.display().to_string())
            .or_else(|| stock.paks.iter().find(|p| p.find(path).is_some()).map(|_| "stock".into()))
    }

    fn describe(&self, stock: &GameFiles) -> Result<(String, Vec<String>), String> {
        let model = mesh::parse(&self.data).map_err(|e| format!("{}: {e}", self.model))?;
        let (surfaces, omitted) = model.surfaces(0);
        let mut selected: Vec<_> = surfaces.iter().filter(|s| matches_part(s, &self.part)).map(|s| (s, None)).collect();
        let direct = !selected.is_empty();
        if !direct {
            if let Some(reference) = lint::Game::read(stock, &self.model).and_then(|data| mesh::parse(&data).ok()) {
                let stock_surfaces = reference.surfaces(0).0;
                let bones: BTreeSet<_> = stock_surfaces.iter().filter(|s| matches_part(s, &self.part))
                    .flat_map(|s| influences(s, &reference).map(|(bone, _)| bone)).collect();
                if !bones.is_empty() {
                    // Grouped render primitives may split a former single draw. Measure whole-draw skin influence
                    // so a body draw touching the region at one edge does not count as a replacement for the part.
                    selected = surfaces.iter().filter_map(|s| {
                        let (shared, total) = influences(s, &model).fold((0.0, 0.0), |(shared, total), (bone, weight)| {
                            (shared + if bones.contains(bone) { weight } else { 0.0 }, total + weight)
                        });
                        if total > 0.0 && shared / total >= 0.80 { Some((s, Some(shared / total))) } else { None }
                    }).collect();
                }
            }
        }
        let materials: BTreeSet<_> = selected.iter().map(|(s, _)| compiled(&s.material)).collect();
        let mut reads = BTreeMap::new();
        for material in &materials {
            let data = self.view.files.iter().find(|f| &f.path == material).map(|f| f.data.clone())
                .or_else(|| lint::Game::read(stock, material));
            let dependencies = data.as_ref().and_then(|d| resource::parse(d).ok()).map(|r| lint::ref_targets(&r)).unwrap_or_default();
            reads.insert(material, jsonout::Obj::new().str("path", material)
                .opt_str("provider", self.provider(material, stock).as_deref())
                .raw("dependencies", jsonout::arr(dependencies.iter().map(|d| jsonout::Obj::new().str("path", d)
                    .opt_str("provider", self.provider(d, stock).as_deref()).build()))).build());
        }
        let draws = selected.iter().map(|(s, score)| {
            let bones: BTreeSet<_> = influences(s, &model).map(|(name, _)| name).collect();
            jsonout::Obj::new().str("mesh", &s.mesh).int("draw", s.draw as i64).int("triangles", s.tris.len() as i64)
                .str("material", &compiled(&s.material)).strs("bones", &bones.into_iter().collect::<Vec<_>>())
                .raw("shared_skin_weight", score.map_or_else(|| "null".into(), |x| format!("{x:.4}"))).build()
        });
        let possible: BTreeSet<_> = surfaces.iter().map(|s| format!("{}#{} {}", s.mesh, s.draw, s.material)).collect();
        let doc = jsonout::Obj::new().str("schema", "magician.part/1").str("hero", &self.hero).str("part", &self.part)
            .str("model", &self.model).opt_str("model_provider", self.provider(&self.model, stock).as_deref())
            .str("part_match", if direct { "direct" } else if selected.is_empty() { "unresolved" } else { "stock_skin_influence" })
            .raw("draws", jsonout::arr(draws)).raw("materials", jsonout::arr(reads.into_values()))
            .strs("archive_order", &self.view.archives.iter().map(|a| a.path.display().to_string()).collect::<Vec<_>>())
            .strs("available_draws", &possible.into_iter().collect::<Vec<_>>())
            .strs("omitted_draws", &omitted).strs("shadowed", &self.view.shadowed).build();
        Ok((doc, materials.into_iter().collect()))
    }
}

pub fn inspect(args: &[String]) -> R {
    let ctx = read_mod(args)?;
    let game = crate::game_dir(args)?;
    let case = Case::load(&ctx, crate::flag(args, "--over").as_deref().unwrap_or("stock"), selector(&ctx, args)?, &game)?;
    let (document, materials) = case.describe(&GameFiles::open(&game, None))?;
    if crate::json_mode() {
        outln!("{document}");
    } else {
        say!("{document}");
    }
    Ok(ExitCode::from(if materials.is_empty() { 1 } else { 0 }))
}

pub fn rehearse(args: &[String]) -> R {
    let ctx = read_mod(args)?;
    let game = crate::game_dir(args)?;
    let part = selector(&ctx, args)?;
    let out = std::path::absolute(crate::flag(args, "--out").ok_or("rehearse needs --out DIR")?).map_err(|e| e.to_string())?;
    let toolkit = crate::paths::toolkit()?.path;
    let script = toolkit.join("qa/run_qa.py");
    if !script.is_file() { return Err(format!("{} is missing", script.display()).into()); }
    let stock = GameFiles::open(&game, None);
    let (python, pre) = crate::paths::python()?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut overlays = crate::flags(args, "--over");
    if overlays.is_empty() { overlays.push("stock".into()); }
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut verdict = ExitCode::SUCCESS;
    let mut reference_poses = None;
    for (i, over) in overlays.iter().enumerate() {
        let case = Case::load(&ctx, over, part.clone(), &game)?;
        let (document, materials) = case.describe(&stock)?;
        let dir = out.join(format!("{:02}", i + 1));
        std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        std::fs::write(dir.join("part.json"), document).map_err(|e| e.to_string())?;
        if materials.is_empty() {
            say!("over {over}: no effective draw matches {part} (see {}/part.json)", dir.display());
            verdict = ExitCode::from(1);
            continue;
        }
        let mut files: Vec<_> = case.view.files.into_iter().map(|f| (f.path, f.data)).collect();
        if !files.iter().any(|(p, _)| p == &case.model) {
            files.push((case.model.clone(), case.data));
        }
        let archive = dir.join("pak01_dir.vpk");
        vpk::write(&archive, &files).map_err(|e| format!("{}: {e}", archive.display()))?;
        let profile = dir.join("profile.json");
        let mut f = std::fs::File::create(&profile).map_err(|e| e.to_string())?;
        writeln!(f, "{}", jsonout::Obj::new().str("hero", &case.hero).str("model", &case.model)
            .strs("part_materials", &materials).str("part_mesh", &part).raw("clip_sets", "{}".into())
            .raw("classes", r#"{"mesh":{},"material":{},"default":"gear"}"#.into()).build()).map_err(|e| e.to_string())?;
        say!("rehearsing {part} over {over}: {}", dir.display());
        let mut cmd = Command::new(&python.path);
        cmd.args(&pre).arg("-I").arg(&script).arg("--hero").arg(&profile).arg("--vpk").arg(&archive)
            .args(["--steps", "stage,export,cache,part", "--who", "ours"]).arg("--out").arg(dir.join("frames"))
            .arg("--work").arg(out.join("work")).env("MAGICIAN_EXE", &me).env("DEADLOCK_GAME", &game);
        if let Some(vrf) = crate::flag(args, "--vrf") { cmd.env("MAGICIAN_VRF", vrf); }
        if let Some(path) = &reference_poses { cmd.arg("--poses-from").arg(path); }
        let status = cmd.status().map_err(|e| format!("{}: {e}", script.display()))?;
        let frames = dir.join("frames/part/ours/part.json");
        if !status.success() || !frames.is_file() {
            verdict = ExitCode::from(1);
        } else if reference_poses.is_none() {
            reference_poses = Some(frames);
        }
    }
    Ok(verdict)
}
