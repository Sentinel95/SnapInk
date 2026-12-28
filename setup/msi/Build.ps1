param(
    [switch]$OfflineLink,
    [string]$Wix = "$env:WIX\bin",
    [string]$Out = "$PSScriptRoot\..\..\target\msi",
    [string]$Version = '0.9.9',
    [string]$ProductCode = '82E27D83-77F8-42B9-82B3-3C157A8AC61B'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Path $Out -Force | Out-Null
$Out = (Resolve-Path $Out).Path
if (!(Test-Path "$Wix\candle.exe")) { throw "Pass -Wix with the path to the WiX 3 bin directory." }
$Wix = (Resolve-Path $Wix).Path
$Project = (Resolve-Path "$PSScriptRoot\..\..").Path
$exe = (Resolve-Path "$Project\target\release\SnapInk.exe").Path
if(!(Select-String -Path "$Project\Cargo.toml" -SimpleMatch ('version = "'+$Version+'"'))){throw "Version mismatch"}

# Only package files explicitly staged for the offline translator. Never
# download a model or run an installer custom action to populate this folder.
$translator = "$Project\target\release\Translator"
$payload = @(Get-ChildItem -LiteralPath $translator -File -Force | Sort-Object Name)
foreach ($required in 'SnapInkTranslate.exe', 'llama.dll', 'ggml.dll', 'ggml-base.dll', 'libomp.dll', 'ggml-cpu-x64.dll', 'LICENSE-llama.cpp.txt', 'LICENSE-LLVM-OpenMP.txt', 'LICENSE-Hy-MT2.txt') {
    if ($required -notin $payload.Name) { throw "Missing Translator\$required" }
}
$entries = foreach ($file in $payload) {
    if ($file.PSIsContainer -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        !$file.Length -or $file.Extension -in '.pdb','.obj','.lib','.exp','.ilk','.log','.tmp' -or
        ($file.Name -notmatch '^(SnapInkTranslate\.exe|(ggml(-base|-cpu-[a-z0-9]+)?|libomp|llama)\.dll|LICENSE-(Hy-MT2|llama\.cpp|LLVM-OpenMP)\.txt)$')) {
        throw "Unexpected item in Translator staging folder: $($file.Name)"
    }
    $id = 'Translator_' + ($file.Name -replace '[^A-Za-z0-9_.]', '_')
    $name = [Security.SecurityElement]::Escape($file.Name)
    '<File Id="{0}" Name="{1}" Source="$(var.Project)\target\release\Translator\{1}" />' -f $id, $name
}
@(
    '<Include xmlns="http://schemas.microsoft.com/wix/2006/wi">'
    $entries
    '</Include>'
) | Set-Content -LiteralPath "$Out\Translator.wxi" -Encoding UTF8

$iconFile = Get-ChildItem "$Project\target\release\build\snapink*\*\out\icon.ico","$Project\target\release\build\snapink-*\out\icon.ico" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
Copy-Item -LiteralPath $iconFile.FullName -Destination "$Out\SnapInk.ico" -Force

function New-SnapInkPanel([string]$Name,[int]$Width,[int]$Height,[int]$Size,[int]$Left,[int]$Top) {
    $image = [Drawing.Bitmap]::new($Width,$Height,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [Drawing.Graphics]::FromImage($image)
    $g.Clear([Drawing.Color]::White)
    if($Name -eq 'side'){
        $brush=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(20,20,20))
        $g.FillRectangle($brush,0,0,162,$Height)
        $brush.Dispose()
        $g.SetClip([Drawing.Rectangle]::new(0,0,162,$Height))
        $g.SmoothingMode=[Drawing.Drawing2D.SmoothingMode]::AntiAlias
        foreach($radius in 73,95,130,176,233,299){
            $pen=[Drawing.Pen]::new([Drawing.Color]::FromArgb(50,50,50),1)
            $g.DrawEllipse($pen,81-$radius,117-$radius,2*$radius,2*$radius)
            $pen.Dispose()
        }
        $g.ResetClip()
    }
    $icon=[Drawing.Icon]::new("$Out\SnapInk.ico",$Size,$Size)
    $g.DrawIcon($icon,[Drawing.Rectangle]::new($Left,$Top,$Size,$Size))
    $image.Save("$Out\$Name.bmp",[Drawing.Imaging.ImageFormat]::Bmp)
    $icon.Dispose()
    $g.Dispose()
    $image.Dispose()
}
New-SnapInkPanel side 493 312 96 33 69
New-SnapInkPanel banner 493 58 40 434 9
& rustc --edition 2024 --crate-type cdylib -C panic=abort -C opt-level=s -C target-feature=+crt-static --target x86_64-pc-windows-msvc "$PSScriptRoot\close.rs" -o "$Out\CloseSnapInk.dll"
if($LASTEXITCODE){throw 'Failed to build the installer shutdown action'}
$obj="$Out\SnapInk.wixobj"
$msi="$Out\SnapInk-v$Version-Setup-x64.msi"
& "$Wix\candle.exe" -nologo -arch x64 "-dProject=$Project" "-dAssets=$Out" "-dEditorExe=$exe" "-dVersion=$Version" "-dProductCode=$ProductCode" -out $obj "$PSScriptRoot\SnapInk.wxs"
if($LASTEXITCODE){throw 'WiX compiler failed'}
$LinkOptions=@()
if($OfflineLink){$LinkOptions+='-sval'}
& "$Wix\light.exe" -nologo @LinkOptions -ext WixUIExtension -cultures:en-us -out $msi $obj
if($LASTEXITCODE){throw 'WiX linker failed'}
Get-Item $msi | Select-Object FullName,Length
