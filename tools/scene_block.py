"""The optional full hero-page scene, as a release ships it: no script file, a block the player pastes.

A scene patch (scene-patch.txt + files/, `magician scene make`) holds only the author's files; the rest of the page's
map comes from the player's own game. A release carries those files in one VPK beside its paks, `hero-page-scene.vpk`,
every path under `scene/` so that a mod manager that installs every .vpk in a zip as an addon gives the game nothing
it would load. Its README carries two blocks of Windows PowerShell 5.1 (no Magician, no download):

  install  finds Deadlock ($env:DEADLOCK_GAME, else Steam's library list), reads the player's stock
           maps/ui/hero_prefabs/<hero>.vpk and this zip's scene files, builds the map (every stock file, ours over
           them, Magician's deterministic VPK layout) and writes it to citadel/addons/maps/ui/hero_prefabs/<hero>.vpk
           only when its sha256 is the scene the author tested; a changed map writes nothing.
  undo     removes that file when it is this scene, and leaves any other file there alone.

bundle.py calls `scene_release` for each spec `scenes` entry and `blocks` for the README section.
"""
import hashlib, io, os

import scene_install as SI

DATA_NAME = "hero-page-scene.vpk"
PREFIX = "scene/"


def vpk_bytes(files):
    """write_vpk's bytes, in memory."""
    import tempfile
    fd, tmp = tempfile.mkstemp(suffix=".vpk")
    os.close(fd)
    try:
        SI.write_vpk(tmp, files)
        with open(tmp, "rb") as f:
            return f.read()
    finally:
        os.remove(tmp)


def compose(stock, ours):
    """The block's algorithm: every file of the stock map, ours over them."""
    files = dict(stock)
    files.update(ours)
    return vpk_bytes(files)


def scene_release(src, game):
    """One scene patch folder against this machine's game: (hero, our files, the result's sha256).

    The result is built the way the block builds it and must be the scene the patch itself builds (scene_install's
    checks: every Valve file the patch keeps or replaces as the author saw it) and, when the patch records one, the
    result it was tested as. Raises SI.Refused otherwise."""
    p = SI.read_patch(src)
    hero = p["map"].rsplit("/", 1)[1][:-4]
    stock = SI.read_vpk(SI.native(os.path.join(game, "citadel"), p["map"]))
    patch_scene = vpk_bytes(SI.scene_files(p, game))
    ours = {}
    for e in p["replace"] + p["add"]:
        with open(SI.native(p["dir"], "files", e["path"]), "rb") as f:
            ours[e["path"]] = f.read()
    built = compose(stock, ours)
    if built != patch_scene:
        raise SI.Refused(f"{src}: the stock map holds files the patch does not keep, so the pasted block would build a "
                         "different scene from the patch's; remake the patch (`magician scene make`)")
    if p["result"] and SI.crc(built) != p["result"]:
        raise SI.Refused(f"{src}: the scene built from this game ({SI.crc(built)}) is not the patch's result "
                         f"({p['result']}); remake the patch against this build")
    return hero, ours, hashlib.sha256(built).hexdigest()


def data_vpk(scenes):
    """hero-page-scene.vpk: every scene's files, under scene/."""
    files = {}
    for _hero, ours, _sha in scenes:
        for path, b in ours.items():
            files[PREFIX + path] = b
    return vpk_bytes(files)


FIND_GAME = r"""$game = $env:DEADLOCK_GAME
if (-not $game) {
  $st = (Get-ItemProperty HKCU:\Software\Valve\Steam).SteamPath
  $libs = @($st) + ([regex]::Matches((Get-Content "$st\steamapps\libraryfolders.vdf" -Raw), '"path"\s+"([^"]+)"') | ForEach-Object { $_.Groups[1].Value -replace '\\\\', '\' })
  $game = $libs | ForEach-Object { "$_\steamapps\common\Deadlock\game" } | Where-Object { Test-Path "$_\citadel\gameinfo.gi" } | Select-Object -First 1
}
if (-not $game) { throw 'Deadlock not found. Set $env:DEADLOCK_GAME to its game folder and paste again.' }"""

# C# 5: what Add-Type compiles in Windows PowerShell 5.1. Build(map, data, prefix): the stock map's files, the data
# VPK's files under prefix over them (prefix's leading "scene/" dropped), written as scene_install.write_vpk writes.
CSHARP = r"""using System; using System.IO; using System.Text; using System.Collections.Generic;
public static class HeroPageScene1 {
  static uint[] T = new uint[256];
  static HeroPageScene1() { for (uint n = 0; n < 256; n++) { uint c = n; for (int k = 0; k < 8; k++) c = (c & 1) != 0 ? 0xEDB88320 ^ (c >> 1) : c >> 1; T[n] = c; } }
  static Dictionary<string, byte[]> Read(string path) {
    byte[] d = File.ReadAllBytes(path); var f = new Dictionary<string, byte[]>(StringComparer.Ordinal);
    if (BitConverter.ToUInt32(d, 0) != 0x55AA1234) throw new Exception(path + " is not a VPK");
    int pos = BitConverter.ToInt32(d, 4) == 2 ? 28 : 12, start = pos + BitConverter.ToInt32(d, 8);
    Func<string> s = () => { int e = Array.IndexOf(d, (byte)0, pos); string r = Encoding.UTF8.GetString(d, pos, e - pos); pos = e + 1; return r; };
    for (string x; (x = s()) != "";) for (string dir; (dir = s()) != "";) for (string n; (n = s()) != "";) {
      int pre = BitConverter.ToUInt16(d, pos + 4), off = BitConverter.ToInt32(d, pos + 8), len = BitConverter.ToInt32(d, pos + 12);
      if (BitConverter.ToUInt16(d, pos + 6) != 0x7FFF && len > 0) throw new Exception(path + ": data in another archive");
      byte[] b = new byte[pre + len]; Array.Copy(d, pos + 18, b, 0, pre); Array.Copy(d, start + off, b, pre, len); pos += 18 + pre;
      f[(dir == " " ? "" : dir + "/") + n + (x == " " ? "" : "." + x)] = b; }
    return f; }
  public static byte[] Build(string map, string data, string prefix) {
    var f = Read(map);
    foreach (var kv in Read(data)) if (kv.Key.StartsWith(prefix, StringComparison.Ordinal)) f[kv.Key.Substring(6)] = kv.Value;
    var tree = new SortedDictionary<string, SortedDictionary<string, SortedDictionary<string, byte[]>>>(StringComparer.Ordinal);
    foreach (var kv in f) {
      int i = kv.Key.LastIndexOf('/'); string dir = i < 0 ? "" : kv.Key.Substring(0, i), fn = kv.Key.Substring(i + 1);
      int j = fn.LastIndexOf('.'); string name = j < 0 ? fn : fn.Substring(0, j), ext = j < 0 ? "" : fn.Substring(j + 1);
      if (dir == "") dir = " "; if (name == "") name = " "; if (ext == "") ext = " ";
      if (!tree.ContainsKey(ext)) tree[ext] = new SortedDictionary<string, SortedDictionary<string, byte[]>>(StringComparer.Ordinal);
      if (!tree[ext].ContainsKey(dir)) tree[ext][dir] = new SortedDictionary<string, byte[]>(StringComparer.Ordinal);
      tree[ext][dir][name] = kv.Value; }
    var t = new MemoryStream(); var w = new BinaryWriter(t); var blob = new MemoryStream();
    Action<string> z = q => { w.Write(Encoding.UTF8.GetBytes(q)); w.Write((byte)0); };
    foreach (var e in tree) { z(e.Key); foreach (var dd in e.Value) { z(dd.Key); foreach (var nn in dd.Value) { z(nn.Key);
      byte[] b = nn.Value; uint c = 0xFFFFFFFF; foreach (byte y in b) c = T[(c ^ y) & 255] ^ (c >> 8);
      w.Write(~c); w.Write((ushort)0); w.Write((ushort)0x7FFF); w.Write((int)blob.Length); w.Write(b.Length); w.Write((ushort)0xFFFF); blob.Write(b, 0, b.Length); }
      w.Write((byte)0); } w.Write((byte)0); } w.Write((byte)0);
    var o = new MemoryStream(); var h = new BinaryWriter(o);
    foreach (uint u in new uint[] { 0x55AA1234, 2, (uint)t.Length, (uint)blob.Length, 0, 0, 0 }) h.Write(u);
    t.WriteTo(o); blob.WriteTo(o); return o.ToArray(); }
}"""


def table(scenes):
    return "@{ " + "; ".join(f"'{hero}' = '{sha}'" for hero, _ours, sha in scenes) + " }"


def install_block(scenes):
    return "\n".join([
        "$ErrorActionPreference = 'Stop'",
        f"$scenes = {table(scenes)}",
        f"$data = \"$PWD\\{DATA_NAME}\"",
        f"if (-not (Test-Path $data)) {{ throw 'Run this in the unzipped folder that holds {DATA_NAME}.' }}",
        FIND_GAME,
        "Add-Type -TypeDefinition @'",
        CSHARP,
        "'@",
        "foreach ($h in $scenes.Keys) {",
        f"  $b = [HeroPageScene1]::Build(\"$game\\citadel\\maps\\ui\\hero_prefabs\\$h.vpk\", $data, \"{PREFIX}maps/ui/hero_prefabs/$h\")",
        "  $sha = -join ([Security.Cryptography.SHA256]::Create().ComputeHash($b) | ForEach-Object { $_.ToString('x2') })",
        "  if ($sha -ne $scenes[$h]) { throw \"Your game's $h hero page is not the one this scene was made for (a game update?). Nothing was written.\" }",
        "  $dir = \"$game\\citadel\\addons\\maps\\ui\\hero_prefabs\"",
        "  New-Item -ItemType Directory -Force $dir | Out-Null",
        "  [IO.File]::WriteAllBytes(\"$dir\\$h.vpk\", $b)",
        "  \"Installed $dir\\$h.vpk\"",
        "}",
    ])


def undo_block(scenes):
    return "\n".join([
        "$ErrorActionPreference = 'Stop'",
        f"$scenes = {table(scenes)}",
        FIND_GAME,
        "foreach ($h in $scenes.Keys) {",
        "  $f = \"$game\\citadel\\addons\\maps\\ui\\hero_prefabs\\$h.vpk\"",
        "  if (-not (Test-Path $f)) { \"No scene installed for $h.\" }",
        "  elseif ((Get-FileHash $f).Hash -eq $scenes[$h]) { Remove-Item $f; \"Removed $f\" }",
        "  else { \"Left $f alone: it is not this skin's scene.\" }",
        "}",
    ])


def readme_section(scenes, about):
    """The README's section: what the full scene adds (`about`, the spec's words), the two blocks."""
    lines = [
        "## The full hero-page scene (optional)",
        "",
        "The skin's own pak already dresses the hero page, under the game's lighting. The full scene goes further: "
        + about.strip(),
        "",
        f"It is built on your PC from your own game's hero-page map and this zip's `{DATA_NAME}`. Nothing is downloaded,"
        " and Valve's files are not changed: it adds one file to `citadel\\addons\\maps\\ui\\hero_prefabs\\`.",
        "",
        "1. Close Deadlock.",
        "2. Open the unzipped folder, click the address bar, type `powershell` and press Enter.",
        "3. Paste this into the window and press Enter:",
        "",
        "```powershell",
        install_block(scenes),
        "```",
        "",
        "To remove it, paste this into Windows PowerShell (from any folder). Remove it before a game update changes the"
        " hero page, then install it again from the skin's next version.",
        "",
        "```powershell",
        undo_block(scenes),
        "```",
        "",
    ]
    return "\n".join(lines)
