param(
    [Parameter(Mandatory)][string]$SourceZip,
    [Parameter(Mandatory)][string]$CpuZip,
    [string]$VSRoot,
    [string]$ModelLicense
)
# Build against the b13368 public C API and package only its CPU runtime.
# All inputs must already be on disk. Never execute tools from either ZIP.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$project = (Resolve-Path "$PSScriptRoot\..\..").Path
$work = "$project\target\hybuild\worker"
$dest = "$project\target\release\Translator"
if (!$ModelLicense) { $ModelLicense = "$project\models\LICENSE-Hy-MT2.txt" }

function Confirm-InputHash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash -ne $Expected) {
        throw "SHA-256 mismatch for $Path"
    }
}
Confirm-InputHash $SourceZip '4b7bd84e4dd0d35bd086dc6c29e165edad1b6276014d584203f71b06b52d3efb'
Confirm-InputHash $CpuZip '6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f'
if (!(Get-Item -LiteralPath $ModelLicense).Length) { throw 'Missing Hy-MT2 license' }

if (!$VSRoot) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $VSRoot = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
$vc = Get-ChildItem -Directory "$VSRoot\VC\Tools\MSVC" | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
$tools = "$($vc.FullName)\bin\Hostx64\x64"
$sdk = "${env:ProgramFiles(x86)}\Windows Kits\10"
$ver = (Get-ChildItem -Directory "$sdk\Include" -Filter '10.*' | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1).Name
if (!(Test-Path "$tools\cl.exe") -or !$ver) { throw 'Visual C++ x64 and Windows SDK required' }

New-Item -ItemType Directory -Path $work,$dest -Force | Out-Null
$headers = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $SourceZip).Path)
try {
    foreach ($entry in $headers.Entries) {
        if ($entry.FullName -match '^llama\.cpp-b13368/(ggml/)?include/[^/]+\.h$') {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, "$work\$($entry.Name)", $true)
        }
    }
    [IO.Compression.ZipFileExtensions]::ExtractToFile($headers.GetEntry('llama.cpp-b13368/LICENSE'), "$work\LICENSE-llama.cpp.txt", $true)
} finally { $headers.Dispose() }

$cpu = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $CpuZip).Path)
try {
    $dlls = foreach ($entry in $cpu.Entries) {
        if ($entry.FullName -match '^(llama|ggml|ggml-base|libomp|ggml-cpu-[a-z0-9_-]+)\.dll$') {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, "$work\$($entry.Name)", $true)
            $entry.Name
        }
    }
    [IO.Compression.ZipFileExtensions]::ExtractToFile($cpu.GetEntry('LICENSE-LLVM-OpenMP'), "$work\LICENSE-LLVM-OpenMP.txt", $true)
} finally { $cpu.Dispose() }

# Precompiled releases omit import libraries. Only import named C functions.
$imports = foreach ($name in 'llama','ggml','ggml-base') {
    $symbols = & "$tools\dumpbin.exe" /nologo /exports "$work\$name.dll"
    if ($LASTEXITCODE) { throw "Could not read $name.dll" }
    $exports = foreach ($line in $symbols) {
        if ($line -match '^\s*\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+((?:llama|ggml|gguf)_\w+)\s*$') { $Matches[1] }
    }
    if (!$exports) { throw "No C exports in $name.dll" }
    @("LIBRARY $name.dll", 'EXPORTS') + $exports | Set-Content -LiteralPath "$work\$name.def" -Encoding Ascii
    & "$tools\lib.exe" /nologo /machine:x64 "/def:$work\$name.def" "/out:$work\$name.lib" | Out-Host
    if ($LASTEXITCODE) { throw "Import library failed for $name" }
    "$work\$name.lib"
}
$flags = @(
    '/nologo','/O2','/EHsc','/MT','/utf-8','/std:c++17','/DLLAMA_SHARED','/DGGML_SHARED',
    "/I$work","/I$($vc.FullName)\include","/I$sdk\Include\$ver\ucrt","/I$sdk\Include\$ver\shared","/I$sdk\Include\$ver\um",
    "/Fo$work\worker.obj","/Fe$work\SnapInkTranslate.exe","$PSScriptRoot\worker.cpp",
    '/link','/SUBSYSTEM:CONSOLE',"/LIBPATH:$($vc.FullName)\lib\x64","/LIBPATH:$sdk\Lib\$ver\ucrt\x64","/LIBPATH:$sdk\Lib\$ver\um\x64"
)
& "$tools\cl.exe" @flags @imports
if ($LASTEXITCODE) { throw 'SnapInkTranslate compile or link failed' }

foreach ($file in $dlls + @('LICENSE-llama.cpp.txt','LICENSE-LLVM-OpenMP.txt','SnapInkTranslate.exe')) {
    Copy-Item -LiteralPath "$work\$file" -Destination "$dest\$file" -Force
}
if ((Resolve-Path -LiteralPath $ModelLicense).Path -ne "$dest\LICENSE-Hy-MT2.txt") {
    Copy-Item -LiteralPath $ModelLicense -Destination "$dest\LICENSE-Hy-MT2.txt" -Force
}
Get-Item -LiteralPath "$dest\SnapInkTranslate.exe" | Select-Object FullName,Length
