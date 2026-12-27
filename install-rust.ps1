# Installs Nimbus, from the source folder (after a build) or from the downloaded zip, as a Windows program of its own, for this user (no administrator needed, nothing
# downloaded): its files in %LOCALAPPDATA%\Programs\Nimbus, Start menu entry, "Installed apps" entry with uninstall. Run it again
# to update. At sign-in Windows starts it before the taskbar is drawn: the app itself takes care of that (startup.rs, taskbar.rs).
param([string]$Dir = "$env:LOCALAPPDATA\Programs\Nimbus", [switch]$StageOnly)
$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot; $new = "$Dir.new"; $old = "$Dir.old"; $built = "$src\native\target\release"
$zip = Test-Path "$src\Nimbus.exe" # the downloaded one: built and stamped already
if ($zip) { $built = $src }
$ver = if ($zip) { (Get-Item "$src\Nimbus.exe").VersionInfo.FileVersion } else { [regex]::Match([IO.File]::ReadAllText("$src\native\nimbus\Cargo.toml"), '(?m)^version = "(.+?)"').Groups[1].Value }
$files = "$built\Nimbus.exe", "$built\NimbusHelper.exe", "$built\NimbusHook.dll", $(if ($zip) { "$src\icon.ico" } else { "$src\build\icon.ico" })
foreach ($f in $files) { if (-not (Test-Path $f)) { throw "Missing: $f" } }

# --- everything is prepared beside the installed copy, then swapped in
if (Test-Path $new) { Remove-Item $new -Recurse -Force }
New-Item -ItemType Directory -Force $new | Out-Null
Copy-Item $files $new; Copy-Item $(if ($zip) { "$src\uninstall.ps1" } else { "$src\uninstall-rust.ps1" }) "$new\uninstall.ps1"
# --- Nimbus.exe gets its own icon and name (what Task Manager and the taskbar show)
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.IO; using System.Runtime.InteropServices; using System.Text;
public static class ExeStamp {
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr BeginUpdateResource(string f, bool del);
  [DllImport("kernel32", SetLastError = true)] static extern bool UpdateResource(IntPtr h, IntPtr type, IntPtr name, ushort lang, byte[] data, int n);
  [DllImport("kernel32", SetLastError = true)] static extern bool EndUpdateResource(IntPtr h, bool discard);
  static byte[] Node(string key, byte[] val, ushort vlen, ushort type, params byte[][] kids) {
    var m = new MemoryStream(); var w = new BinaryWriter(m);
    w.Write((ushort)0); w.Write(vlen); w.Write(type); w.Write(Encoding.Unicode.GetBytes(key + "\0")); Pad(w, m); w.Write(val);
    foreach (var k in kids) { Pad(w, m); w.Write(k); }
    var b = m.ToArray(); b[0] = (byte)b.Length; b[1] = (byte)(b.Length >> 8); return b;
  }
  static void Pad(BinaryWriter w, MemoryStream m) { while (m.Length % 4 != 0) w.Write((byte)0); }
  static byte[] Str(string k, string v) { return Node(k, Encoding.Unicode.GetBytes(v + "\0"), (ushort)(v.Length + 1), 1); }
  static void Put(IntPtr h, int type, int name, byte[] d) { if (!UpdateResource(h, (IntPtr)type, (IntPtr)name, 1033, d, d.Length)) throw new System.ComponentModel.Win32Exception(); }
  public static void Run(string exe, string ico, string ver, string file) {
    var h = BeginUpdateResource(exe, false); if (h == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
    var i = File.ReadAllBytes(ico); int n = BitConverter.ToUInt16(i, 4); var g = new MemoryStream(); var w = new BinaryWriter(g); w.Write(i, 0, 6);
    for (int k = 0; k < n; k++) { int at = 6 + k * 16, size = BitConverter.ToInt32(i, at + 8), off = BitConverter.ToInt32(i, at + 12); var img = new byte[size]; Array.Copy(i, off, img, 0, size); Put(h, 3, k + 1, img); w.Write(i, at, 12); w.Write((ushort)(k + 1)); }
    Put(h, 14, 1, g.ToArray());
    var v = Array.ConvertAll((ver + ".0.0.0").Split('.'), s => { int x; int.TryParse(s, out x); return (uint)x; }); uint hi = v[0] << 16 | v[1], lo = v[2] << 16 | v[3];
    var fx = new MemoryStream(); var f = new BinaryWriter(fx); foreach (uint x in new uint[] { 0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0 }) f.Write(x);
    var tab = Node("040904B0", new byte[0], 0, 1, Str("FileDescription", "Nimbus"), Str("ProductName", "Nimbus"), Str("CompanyName", "aeliok"), Str("FileVersion", ver), Str("ProductVersion", ver), Str("InternalName", "Nimbus"), Str("OriginalFilename", file));
    Put(h, 16, 1, Node("VS_VERSION_INFO", fx.ToArray(), 52, 0, Node("StringFileInfo", new byte[0], 0, 1, tab), Node("VarFileInfo", new byte[0], 0, 1, Node("Translation", new byte[] { 9, 4, 0xB0, 4 }, 4, 0))));
    if (!EndUpdateResource(h, false)) throw new System.ComponentModel.Win32Exception();
  }
}
'@
if (-not $zip) { [ExeStamp]::Run("$new\Nimbus.exe", "$src\build\icon.ico", $ver, 'Nimbus.exe') }
"Prepared: $new ($([Math]::Round((Get-ChildItem $new -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)) MB)"
if ($StageOnly) { return }

# --- the running copy closes by itself (and gives the taskbar back), then the new one takes its place
if (Test-Path "$Dir\Nimbus.exe") {
  Start-Process "$Dir\Nimbus.exe" '--quit'
  for ($i = 0; $i -lt 60; $i++) { if (-not (Get-Process Nimbus, NimbusHelper -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dir\*" })) { break }; Start-Sleep -Milliseconds 250 }
}
if (Test-Path $old) { Remove-Item $old -Recurse -Force }
# Windows can hold the folder a moment longer than the programs in it: tried again for a while, and if it stays held the copy that was there starts again
for ($i = 0; Test-Path $Dir; $i++) {
  try { Rename-Item $Dir (Split-Path $old -Leaf) -ErrorAction Stop }
  catch { if ($i -ge 30) { Start-Process "$Dir\Nimbus.exe"; throw }; Start-Sleep -Milliseconds 500 }
}
try { Rename-Item $new (Split-Path $Dir -Leaf) } catch { if (Test-Path $old) { Rename-Item $old (Split-Path $Dir -Leaf) }; throw }
if (Test-Path $old) { Remove-Item $old -Recurse -Force -ErrorAction SilentlyContinue }

$sh = New-Object -ComObject WScript.Shell
$l = $sh.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Nimbus.lnk"); $l.TargetPath = "$Dir\Nimbus.exe"; $l.WorkingDirectory = $Dir; $l.IconLocation = "$Dir\icon.ico"; $l.Description = 'Nimbus'; $l.Save()
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Nimbus'; New-Item $k -Force | Out-Null
$un = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$Dir\uninstall.ps1`""
$size = [int]((Get-ChildItem $Dir -Recurse -File | Measure-Object Length -Sum).Sum / 1KB)
@{ DisplayName = 'Nimbus'; DisplayVersion = $ver; Publisher = 'aeliok'; InstallLocation = $Dir; DisplayIcon = "$Dir\icon.ico"; UninstallString = $un }.GetEnumerator() | ForEach-Object { Set-ItemProperty $k $_.Key $_.Value }
@{ NoModify = 1; NoRepair = 1; EstimatedSize = $size }.GetEnumerator() | ForEach-Object { Set-ItemProperty $k $_.Key $_.Value -Type DWord }
"Installed: $Dir\Nimbus.exe $ver"
