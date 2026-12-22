$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$Model = 'redimnet2_plus_fp32.onnx'
$Expected = '567e20568262b39b1d78fb34d0b783759ce33a8033fb6fdc0436a6bd315e17ec'
$Uri = 'https://huggingface.co/suprim/redimnet2-plus-onnx/resolve/9a2023b6956223baf85591b2db7ee62ae63c3603/speaker/' + $Model
$Output = Join-Path $PSScriptRoot 'target\release'
New-Item -ItemType Directory -Path $Output -Force | Out-Null
$Path = Join-Path $Output $Model
if (-not (Test-Path -LiteralPath $Path)) {
    Invoke-WebRequest -Uri $Uri -OutFile $Path
}
if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) { throw 'ReDimNet2+ checksum mismatch' }
Copy-Item -LiteralPath '..\Support\ThirdPartyLicenses\ReDimNet2Plus-LICENSE.txt' -Destination $Output
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
