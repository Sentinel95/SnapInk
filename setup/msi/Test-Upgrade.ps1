param([string]$MsiPath = "$PSScriptRoot\..\..\target\msi\SnapInk-v0.9.9-Setup-x64.msi", [string]$ExtractedAction)
$ErrorActionPreference='Stop'
$msi=(Resolve-Path -LiteralPath $MsiPath).Path
$wi=New-Object -ComObject WindowsInstaller.Installer
$wi.UILevel=2

$root=Join-Path (Split-Path $msi) ('upgrade-test-'+[guid]::NewGuid().ToString('N'))
$install="$root\Installed Copy"
$portable="$root\Portable"
New-Item -ItemType Directory -Path $install,$portable | Out-Null
$children=@()
function Start-TestTray($path) {
    $info=[Diagnostics.ProcessStartInfo]::new($path)
    $info.CreateNoWindow=$true
    $info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true
    $proc=[Diagnostics.Process]::Start($info)
    if($proc.StandardOutput.ReadLine() -ne 'ready'){throw 'Fixture failed'}
    return $proc
}
try {
    & rustc --edition 2024 "$PSScriptRoot\tray_fixture.rs" -o "$root\fixture.exe"
    if($LASTEXITCODE){throw 'fixture build'}
    & rustc --edition 2024 --test "$PSScriptRoot\close.rs" -o "$root\testclose.exe"
    if($LASTEXITCODE){throw 'test build'}
    & "$root\testclose.exe"
    if($LASTEXITCODE){throw 'close tests'}
    $db=$wi.OpenDatabase($msi,0)
    $view=$db.OpenView('SELECT * FROM InstallExecuteSequence')
    $view.Execute()
    $seq=@{}
    while($row=$view.Fetch()){$seq[$row.StringData(1)]=$row.IntegerData(3)}
    $view.Close()
    if(!($seq.CostFinalize -lt $seq.CloseSnapInk -and $seq.CloseSnapInk -lt $seq.InstallValidate)){throw 'Incorrect upgrade sequencing'}
    "PASS close action after costing and before file validation"
    $view=$db.OpenView('SELECT * FROM InstallUISequence')
    $view.Execute()
    $ui=@{}
    while($row=$view.Fetch()){$ui[$row.StringData(1)]=$row.IntegerData(3)}
    $view.Close()
    if(!($ui.WelcomeDlg -lt $ui.ProgressDlg -and $ui.ProgressDlg -lt $ui.CloseSnapInk -and $ui.CloseSnapInk -lt $ui.ExecuteAction)){throw 'Incorrect UI sequencing'}
    'PASS interactive exit follows Install confirmation and precedes execution'
    $s=$wi.OpenPackage($msi,0)
    $s.Property('INSTALLFOLDER')="$install\"
    foreach($name in 'CostInitialize','FileCost','CostFinalize'){
        if($s.DoAction($name) -ne 1){throw $name}
    }
    if($s.TargetPath('INSTALLFOLDER') -ne "$install\"){throw 'Unexpected target, stopping'}
    Copy-Item "$root\fixture.exe" "$portable\SnapInk.exe"
    # In a restricted test environment the Installer service may be unavailable.
    # In that case run the exact extracted entry point with a real isolated MSI session.
    if($ExtractedAction) {
        $dll=(Resolve-Path (Join-Path (Split-Path $msi) "CloseSnapInk.dll")).Path
        if((Get-FileHash $ExtractedAction).Hash -ne (Get-FileHash (Join-Path (Split-Path $msi) "CloseSnapInk.dll")).Hash){throw 'Action mismatch'}
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class TestSnapInkMsi {
    [DllImport("msi.dll",CharSet=CharSet.Unicode)] public static extern uint MsiOpenPackageExW(string path,uint flags,out uint session);
    [DllImport("msi.dll",CharSet=CharSet.Unicode)] public static extern uint MsiSetPropertyW(uint session,string key,string value);
    [DllImport("msi.dll",CharSet=CharSet.Unicode)] public static extern uint MsiDoActionW(uint session,string name);
    [DllImport("msi.dll")] public static extern uint MsiCloseHandle(uint session);
    [DllImport(@"$dll",ExactSpelling=true)] public static extern uint CloseSnapInk(uint session);
}
"@
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($s)
        $s=$null
        [uint32]$handle=0
        $code=[TestSnapInkMsi]::MsiOpenPackageExW($msi,1,[ref]$handle);if($code){throw "Open failed $code"}
        if([TestSnapInkMsi]::MsiSetPropertyW($handle,'INSTALLFOLDER',"$install\")){throw 'Set path failed'}
        foreach($name in 'CostInitialize','FileCost','CostFinalize'){
            if([TestSnapInkMsi]::MsiDoActionW($handle,$name)){throw $name}
        }
    }
    function Invoke-UpgradeCheck {
        if($ExtractedAction){return [TestSnapInkMsi]::CloseSnapInk($handle) -eq 0}
        return $s.DoAction('CloseSnapInk') -eq 1
    }
    $children+=Start-TestTray "$portable\SnapInk.exe"
    if(!(Invoke-UpgradeCheck)){throw 'Clean install action failed'}
    Copy-Item "$root\fixture.exe" "$install\SnapInk.exe"
    $children+=Start-TestTray "$install\SnapInk.exe"
    if(!(Invoke-UpgradeCheck)){throw 'Upgrade close failed'}
    if(!$children[1].HasExited -or $children[1].ExitCode -ne 0){throw 'Setup did not wait for successful exit'}
    if($children[0].HasExited){throw 'Closed portable copy'}
    Copy-Item "$PSScriptRoot\..\..\target\release\SnapInk.exe" "$install\SnapInk.exe" -Force
    if(!(Invoke-UpgradeCheck)){throw 'Already closed action failed'}
    'PASS clean, running, already closed, executable replacement, portable isolation'
} finally {
    foreach($proc in $children){if(!$proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
    if($handle){[void][TestSnapInkMsi]::MsiCloseHandle($handle)}
    if($s){[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($s)}
    if((Resolve-Path -LiteralPath $root).Path -eq $root -and (Split-Path $root -Leaf) -match '^upgrade-test-[a-f0-9]{32}$' -and (Split-Path $root) -eq (Split-Path $msi)){Remove-Item -LiteralPath $root -Recurse -Force}
}
