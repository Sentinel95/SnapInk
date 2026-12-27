param(
    [switch]$OfflineLink,
    [string]$Wix = "$env:WIX\bin",
    [string]$Out = "$PSScriptRoot\..\..\target\msi",
    [string]$Version = '0.6.2',
    [string]$ProductCode = 'BE12A722-60D5-428F-97D3-A28081A0EE3C'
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
$obj="$Out\SnapInk.wixobj"
$msi="$Out\SnapInk-v$Version-Setup-x64.msi"
& "$Wix\candle.exe" -nologo -arch x64 "-dProject=$Project" "-dAssets=$Out" "-dEditorExe=$exe" "-dVersion=$Version" "-dProductCode=$ProductCode" -out $obj "$PSScriptRoot\SnapInk.wxs"
if($LASTEXITCODE){throw 'WiX compiler failed'}
$LinkOptions=@()
if($OfflineLink){$LinkOptions+='-sval'}
& "$Wix\light.exe" -nologo @LinkOptions -ext WixUIExtension -cultures:en-us -out $msi $obj
if($LASTEXITCODE){throw 'WiX linker failed'}
Get-Item $msi | Select-Object FullName,Length
