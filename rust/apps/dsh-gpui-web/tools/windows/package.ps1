param(
    [Parameter(Mandatory)][string]$Binaries,
    [Parameter(Mandatory)][string]$Runtime,
    [Parameter(Mandatory)][string]$Node,
    [Parameter(Mandatory)][string]$WebDist,
    [Parameter(Mandatory)][string]$Output,
    [string]$Compiler = 'makensis.exe',
    [string]$Redist = "${env:ProgramFiles(x86)}\Windows Kits\10\Redist\D3D\x64",
    [string]$SignTool = 'signtool.exe',
    [string]$Certificate = $env:DSH_SIGN_THUMBPRINT,
    [string]$Timestamp = $env:DSH_SIGN_TIMESTAMP,
    [string]$TestRoot
)
$ErrorActionPreference = 'Stop'
$rust = (Resolve-Path "$PSScriptRoot\..\..\..\..").Path
$repo = Split-Path $rust
$outputFile = [IO.Path]::GetFullPath($Output)
if (Test-Path -LiteralPath $outputFile) { throw 'Choose a fresh output path.' }
$stage = Join-Path (Split-Path $outputFile) ([IO.Path]::GetRandomFileName())
$payload = Join-Path $stage 'payload'
New-Item -ItemType Directory -Path $payload | Out-Null
$icon = Join-Path $repo 'apps\desktop\resources\tray-windows.ico'

function Sign-Program([string]$Path) {
    if (!$Certificate) { return }
    if ($Certificate -notmatch '^[0-9a-fA-F]{40}$') { throw 'Use a certificate store thumbprint.' }
    $options = @('sign','/fd','SHA256','/sha1',$Certificate)
    if ($Timestamp) { $options += @('/tr',$Timestamp,'/td','SHA256') }
    & $SignTool @options $Path
    if ($LASTEXITCODE -ne 0) { throw 'Signing failed.' }
    & $SignTool verify /pa $Path
    if ($LASTEXITCODE -ne 0) { throw 'Signature verification failed.' }
}

foreach ($exe in 'dsh-native.exe','dsh.exe','dsh-computer-use.exe','windows-acl-runner.exe') {
    Copy-Item -LiteralPath (Join-Path $Binaries $exe) -Destination $payload
    Sign-Program (Join-Path $payload $exe)
}
Copy-Item -LiteralPath $Node -Destination "$payload\node.exe"
Copy-Item -LiteralPath $icon -Destination $payload
Copy-Item -LiteralPath "$rust\THIRD_PARTY_NOTICES.md" -Destination $payload
foreach ($dll in 'dxcompiler.dll','dxil.dll') {
    Copy-Item -LiteralPath (Join-Path $Redist $dll) -Destination $payload
}
foreach ($file in 'index.html','gpui\plugin-runtime.html') {
    if (!(Test-Path -LiteralPath (Join-Path $WebDist $file))) { throw "Missing web asset $file" }
}
foreach ($name in '@deepseek-ai\dsh', '@deepseek-ai\dsh-base', '@deepseek-ai\dsh-web-app', '@deepseek-ai\dsh-cua-bundle') {
    if (!(Test-Path -LiteralPath "$Runtime\node_modules\$name\package.json")) { throw "Missing $name" }
}
$modules = (Resolve-Path "$Runtime\node_modules").Path
$web = (Resolve-Path $WebDist).Path

# Delete only files belonging to this build. Never recursively remove the
# user's Program folder, and do not interpret filenames as NSIS variables.
$remove = Join-Path $stage 'remove.nsh'
$writer = [IO.StreamWriter]::new($remove, $false, [Text.UTF8Encoding]::new($true))
try {
    foreach ($base in @($payload,$modules,$web)) {
        $prefix = if ($base -eq $payload) { '' } elseif ($base -eq $modules) { '\node_modules' } else { '\web-dist' }
        $entries = Get-ChildItem -LiteralPath $base -Force -Recurse
        foreach ($entry in $entries | Sort-Object { $_.FullName.Length } -Descending) {
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Unexpected link in $base" }
            $relative = $prefix + $entry.FullName.Substring($base.Length).Replace('$','$$')
            if ($relative -in '\dsh-native.exe','\dsh.exe' -or $relative -match '\\(\.vite|\.vite-temp|\.package-lock\.json)(\\|$)') { continue }
            if ($entry.PSIsContainer) {
                $writer.WriteLine('RMDir "$INSTDIR' + $relative + '"')
            } else {
                $writer.WriteLine('Delete "$INSTDIR' + $relative + '"')
            }
        }
        if ($prefix) { $writer.WriteLine('RMDir "$INSTDIR' + $prefix + '"') }
    }
} finally {
    $writer.Dispose()
}
$version = (Get-Content -LiteralPath "$rust\VERSION" -Raw).Trim()
$defines = @("/DVERSION=$version","/DICON=$icon","/DPAYLOAD=$payload","/DMODULES=$modules","/DWEB_DIST=$web","/DREMOVE_FILES=$remove","/DOUTPUT=$outputFile")
if ($TestRoot) { $defines += "/DTEST_ROOT=$((Resolve-Path $TestRoot).Path)" }
& $Compiler /V2 @defines "$PSScriptRoot\installer.nsi"
if ($LASTEXITCODE -ne 0) { throw 'NSIS failed.' }
Sign-Program $outputFile
Get-FileHash -LiteralPath $outputFile -Algorithm SHA256
