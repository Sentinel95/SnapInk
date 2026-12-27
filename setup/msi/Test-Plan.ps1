$ErrorActionPreference='Stop'
$msi=(Resolve-Path "$PSScriptRoot\..\..\target\msi\SnapInk-v0.6.2-Setup-x64.msi").Path
$wi=New-Object -ComObject WindowsInstaller.Installer
$wi.UILevel=2
function Test-Plan([int]$link,[string]$scenario) {
 $s=$wi.OpenPackage($msi,1)
 try {
 if($link){$s.Property('DESKTOPSHORTCUT')='1'}
 foreach($action in 'FindRelatedProducts','AppSearch') { if($s.DoAction($action) -ne 1){throw $action} }
 if($scenario -eq 'legacy'){$s.Property('WINDOWSBUILD')='19045'}
 if($scenario -eq 'downgrade'){$s.Property('WIX_DOWNGRADE_DETECTED')='1'}
 "Scenario $scenario OS build $($s.Property('WINDOWSBUILD')) x64 $($s.Property('VersionNT64'))"
 $status=$s.DoAction('LaunchConditions')
 if($scenario -ne 'clean'){if($status -eq 1){throw "unexpected pass for $scenario"}; "PASS launch blocked $status";return}
 if($status -ne 1){throw "LaunchConditions $status"}
 foreach($action in 'CostInitialize','FileCost','CostFinalize'){if($s.DoAction($action) -ne 1){throw $action}}
 $s.SetInstallLevel(1)
 "Editor $($s.FeatureRequestState('EditorFeature')) Desktop $($s.FeatureRequestState('DesktopFeature'))"
 if($s.FeatureRequestState('EditorFeature') -ne 3 -or (($s.FeatureRequestState('DesktopFeature') -eq 3) -ne [bool]$link)){throw 'Feature plan mismatch'}
 if(!$s.Property('INSTALLFOLDER').EndsWith('\Programs\SnapInk\')){throw 'Folder'}
 if($s.Property('ALLUSERS')){throw 'Unexpected machine install'}
 "PASS per-user plan $($s.Property('INSTALLFOLDER')) previous startup $($s.Property('PREVIOUSRUN'))"
 }finally{[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($s)}
}
Test-Plan 0 clean
Test-Plan 1 clean
Test-Plan 0 downgrade
Test-Plan 0 legacy

