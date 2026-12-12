param([string]$ExtensionId)
$ErrorActionPreference = 'Stop'
$extension = (Resolve-Path "$PSScriptRoot\extension").Path
if (!$ExtensionId) {
    $hash = [Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::Unicode.GetBytes($extension))
    $ExtensionId = -join ($hash[0..15] | ForEach-Object {
        [char](97 + ($_ -shr 4))
        [char](97 + ($_ -band 15))
    })
}
if ($ExtensionId -cnotmatch '^[a-p]{32}$') { throw 'Invalid extension ID' }
$null = Get-Command ffmpeg -ErrorAction Stop
$exe = (Resolve-Path "$PSScriptRoot\target\debug\chunklark.exe").Path
$manifest = "$PSScriptRoot\target\local.chunklark.json"
$config = @{
  name = 'local.chunklark'
  description = 'Chunklark native host'
  path = $exe
  type = 'stdio'
  allowed_origins = @("chrome-extension://$ExtensionId/")
}
[IO.File]::WriteAllText($manifest, ($config | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
foreach ($browser in 'Google\Chrome','Microsoft\Edge') {
    $key = "HKCU:\Software\$browser\NativeMessagingHosts\local.chunklark"
    New-Item -Path $key -Force | Out-Null
    Set-Item -Path $key -Value $manifest
}
Write-Output "Registered $exe for $ExtensionId"
