param([string]$MsiPath = "$PSScriptRoot\..\..\target\msi\SnapInk-v0.9.9-Setup-x64.msi")
$ErrorActionPreference='Stop'
$msi=(Resolve-Path -LiteralPath $MsiPath).Path
$wi=New-Object -ComObject WindowsInstaller.Installer
$wi.UILevel=2

function Test-TranslatorPayload {
    $db = $wi.OpenDatabase($msi, 0)
    try {
        $media = $db.OpenView('SELECT `Cabinet` FROM `Media`')
        $media.Execute()
        if ($media.Fetch().StringData(1) -ne '#SnapInk.cab' -or $media.Fetch()) {
            throw 'Expected a single embedded cabinet'
        }
        $media.Close()
        $streams = $db.OpenView('SELECT `Name` FROM `_Streams` WHERE `Name` = ''SnapInk.cab''')
        $streams.Execute()
        if (!$streams.Fetch()) { throw 'Missing SnapInk cabinet stream' }
        $streams.Close()

        $files = $db.OpenView('SELECT `FileName`, `FileSize` FROM `File` WHERE `Component_` = ''OfflineTranslator''')
        $files.Execute()
        $packaged = @{}
        while ($record = $files.Fetch()) {
            # MSI stores a generated short name before the long filename.
            $name = $record.StringData(1).Split('|')[-1]
            $packaged[$name] = $record.IntegerData(2)
        }
        $files.Close()
        if (($packaged.Keys -match '\.gguf$') -or
            !$packaged['SnapInkTranslate.exe'] -or !$packaged['llama.dll'] -or !$packaged['LICENSE-Hy-MT2.txt']) {
            throw 'Missing or incomplete offline translator'
        }
        $source = "$PSScriptRoot\..\..\target\release\Translator"
        if (Test-Path -LiteralPath $source -PathType Container) {
            $staged = @(Get-ChildItem -LiteralPath $source -File -Force)
            if ($staged.Count -ne $packaged.Count) { throw 'Translator file count mismatch' }
            foreach ($item in $staged) {
                if ($packaged[$item.Name] -ne $item.Length) { throw "Payload mismatch for $($item.Name)" }
            }
        }
        "PASS embedded offline translator ($($packaged.Count) files)"
    } finally {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($db)
    }
}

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
 if($s.ComponentRequestState('OfflineTranslator') -ne 3 -or
    $s.Property('TRANSLATORFOLDER') -ne ($s.Property('INSTALLFOLDER') + 'Translator\')){throw 'Translator plan mismatch'}
 if($s.Property('ALLUSERS')){throw 'Unexpected machine install'}
 "PASS per-user plan $($s.Property('INSTALLFOLDER')) previous startup $($s.Property('PREVIOUSRUN'))"
 }finally{[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($s)}
}
Test-TranslatorPayload
Test-Plan 0 clean
Test-Plan 1 clean
Test-Plan 0 downgrade
Test-Plan 0 legacy

