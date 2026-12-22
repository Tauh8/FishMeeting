$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$Version = (cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages[0].version
if (!$Version) { throw 'Missing version' }
$Name = "FishMeeting-$Version-windows-x64"
$Dist = Join-Path $PSScriptRoot 'target\dist'
$Stage = Join-Path $PSScriptRoot "target\package-$([guid]::NewGuid())"
$Folder = Join-Path $Stage $Name
New-Item -ItemType Directory -Path $Dist, $Folder -Force | Out-Null
foreach ($File in @('fishmeeting.exe', 'onnxruntime.dll', 'onnxruntime_providers_shared.dll',
        'redimnet2_plus_fp32.onnx', 'ReDimNet2Plus-LICENSE.txt', 'ONNXRuntime-LICENSE.txt', 'ONNXRuntime-ThirdPartyNotices.txt')) {
    Copy-Item -LiteralPath "target\release\$File" -Destination $Folder
}
Copy-Item -LiteralPath 'assets\icons\LICENSE' -Destination (Join-Path $Folder 'Lucide-LICENSE.txt')
Copy-Item -LiteralPath '..\LICENSE', 'README.md' -Destination $Folder
$Zip = Join-Path $Dist "$Name.zip"
Compress-Archive -LiteralPath $Folder -DestinationPath $Zip -Force
$Unpacked = Join-Path $Stage 'clean'
Expand-Archive -LiteralPath $Zip -DestinationPath $Unpacked
$Exe = Join-Path $Unpacked "$Name\fishmeeting.exe"
$Process = Start-Process -FilePath $Exe -ArgumentList '--self-test' -WorkingDirectory $Unpacked -PassThru
if (!$Process.WaitForExit(60000)) { $Process.Kill(); throw 'Portable app check timed out' }
if ($Process.ExitCode -ne 0) { throw "Portable app check failed with code $($Process.ExitCode)" }
$SHA = (Get-FileHash -LiteralPath $Zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$SHA  $Name.zip" | Set-Content -Path (Join-Path $Dist 'SHA256SUMS') -Encoding ascii
Write-Host "Tested $Name.zip ($SHA)"
