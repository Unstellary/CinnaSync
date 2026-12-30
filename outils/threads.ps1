# Lecture seule : d'ou viennent les threads de CinnaSync. Ne modifie et ne ferme rien.
param([string]$Nom = 'CinnaSync')
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class FilsCinna {
 [DllImport("kernel32.dll")] public static extern IntPtr OpenThread(uint a, bool h, uint id);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
 [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr h, out IntPtr p);
 [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr p);
 [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr h, int c, out IntPtr v, int n, IntPtr r);
 public static string Nom(IntPtr h){ IntPtr p; if(GetThreadDescription(h,out p)<0) return "?"; string s=Marshal.PtrToStringUni(p); LocalFree(p); return s; }
 public static long Depart(IntPtr h){ IntPtr v; return NtQueryInformationThread(h,9,out v,IntPtr.Size,IntPtr.Zero)==0 ? v.ToInt64() : 0; }
}
"@
$p = Get-Process $Nom | Sort-Object { $_.Threads.Count } -Descending | Select-Object -First 1
$mods = $p.Modules | ForEach-Object { [pscustomobject]@{ N = $_.ModuleName; A = $_.BaseAddress.ToInt64(); Z = $_.BaseAddress.ToInt64() + $_.ModuleMemorySize } }
$cache = @{}
"PID $($p.Id), $($p.Threads.Count) threads, $($p.HandleCount) handles, version $($p.MainModule.FileVersionInfo.FileVersion), $(Get-Date -f 'dd/MM HH:mm:ss')"
$p.Threads | ForEach-Object {
  $h = [FilsCinna]::OpenThread(0x40, $false, $_.Id); if ($h -eq [IntPtr]::Zero) { return }
  $a = [FilsCinna]::Depart($h); $n = [FilsCinna]::Nom($h); [void][FilsCinna]::CloseHandle($h)
  if (-not $cache.ContainsKey($a)) { $m = $mods | Where-Object { $a -ge $_.A -and $a -lt $_.Z } | Select-Object -First 1; $cache[$a] = if ($m) { '{0}+0x{1:x}' -f $m.N, ($a - $m.A) } else { '0x{0:x}' -f $a } }
  "$($cache[$a]) | $n | $($_.WaitReason)"
} | Group-Object | Sort-Object Count -Descending | Select-Object -First 15 | ForEach-Object { '{0,6} x {1}' -f $_.Count, $_.Name }
Get-ChildItem "$env:APPDATA\CinnaSync" -Recurse -Filter *.log -ErrorAction SilentlyContinue | Where-Object Name -match '^(icue|musique)' | ForEach-Object { "== $($_.Name)"; Get-Content $_.FullName -Tail 6 -Encoding UTF8 }
