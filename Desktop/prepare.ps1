$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$Output = Join-Path $PSScriptRoot 'target\release'
New-Item -ItemType Directory -Path $Output -Force | Out-Null

function Get-VerifiedFile([string]$Uri, [string]$Path, [string]$Hash) {
    if ((Test-Path -LiteralPath $Path) -and (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -eq $Hash) { return }
    curl.exe -fLSs --retry 3 --max-time 300 -o "$Path.part" $Uri
    if ($LASTEXITCODE -ne 0) { throw "Download failed for $Path" }
    if ((Get-FileHash -LiteralPath "$Path.part" -Algorithm SHA256).Hash -ne $Hash) { throw "Checksum mismatch for $Path" }
    Move-Item -LiteralPath "$Path.part" -Destination $Path -Force
}

$Model = 'redimnet2_plus_fp32.onnx'
Get-VerifiedFile "https://huggingface.co/suprim/redimnet2-plus-onnx/resolve/9a2023b6956223baf85591b2db7ee62ae63c3603/speaker/$Model" (Join-Path $Output $Model) '567e20568262b39b1d78fb34d0b783759ce33a8033fb6fdc0436a6bd315e17ec'
$Archive = Join-Path $PSScriptRoot 'target\onnxruntime-1.22.0.zip'
Get-VerifiedFile 'https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/1.22.0/microsoft.ml.onnxruntime.1.22.0.nupkg' $Archive 'd571e63a2329baacb713f441e65ad75284de354db6e1ac435fe4bebbb417986a'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$Package = [System.IO.Compression.ZipFile]::OpenRead($Archive)
try {
    $Files = @{
        'runtimes/win-x64/native/onnxruntime.dll' = 'onnxruntime.dll'
        'runtimes/win-x64/native/onnxruntime_providers_shared.dll' = 'onnxruntime_providers_shared.dll'
        'LICENSE' = 'ONNXRuntime-LICENSE.txt'
        'ThirdPartyNotices.txt' = 'ONNXRuntime-ThirdPartyNotices.txt'
    }
    foreach ($Entry in $Files.Keys) {
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($Package.GetEntry($Entry), (Join-Path $Output $Files[$Entry]), $true)
    }
} finally { $Package.Dispose() }
Copy-Item -LiteralPath '..\Support\ThirdPartyLicenses\ReDimNet2Plus-LICENSE.txt' -Destination $Output
cargo build --locked --release --message-format=short
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
