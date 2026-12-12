param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference='Stop'
$setup=(Resolve-Path -LiteralPath $Installer).Path
$keys=@('Google\Chrome','Microsoft\Edge') | ForEach-Object { "HKCU:\Software\$_\NativeMessagingHosts\local.chunklark.installed" }
$uninstall='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Chunklark.Desktop_is1'
foreach ($key in ($keys + $uninstall)) {
    if (Test-Path -LiteralPath $key) { throw "An installation already exists at $key" }
}
if ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').Chunklark) {throw 'Existing startup entry'}
$test=Join-Path $env:TEMP ("Chunklark test "+[guid]::NewGuid())
$app="$test\Program"
$env:CHUNKLARK_DIR="$test\Downloads"
$env:CHUNKLARK_PORT='47839'
$base="http://127.0.0.1:$env:CHUNKLARK_PORT"
$flags='/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
function Invoke-TestSetup {
    $process=Start-Process -FilePath $setup -ArgumentList "$flags /DIR=""$app"" /NOICONS" -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode) {throw "Setup failed with code $($process.ExitCode)"}
}
$oldPath = $env:Path
try {
    # Only OS components should be visible to the installer and installed app.
    $env:Path="$env:SystemRoot\System32;$env:SystemRoot"
    Invoke-TestSetup
    $version=(Get-Item $setup).VersionInfo.ProductVersion.Trim()
    $extensionVersion=(Get-Content "$app\extension\manifest.json" -Raw | ConvertFrom-Json).version
    if ($version -ne $extensionVersion -or (Get-ItemProperty $uninstall).DisplayVersion -ne $version) {
        throw 'Setup, installed app and extension versions differ'
    }
    $manifest=Get-Content "$app\native-host.json" -Encoding UTF8 -Raw | ConvertFrom-Json
    foreach($key in $keys) {
        if ((Get-Item $key).GetValue('') -ne "$app\native-host.json") {throw "Registration failed at $key"}
    }
    if ($manifest.path -ne "$app\chunklark-host.exe") {throw 'Incorrect host path'}
    $hash=[Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::Unicode.GetBytes("$app\extension"))
    $id=-join ($hash[0..15] | ForEach-Object {[char](97+($_ -shr 4)); [char](97+($_ -band 15))})
    if ($manifest.allowed_origins[0] -ne "chrome-extension://$id/") {throw 'Extension ID mismatch'}
    if (!(Select-String -LiteralPath "$app\extension\save.js" -SimpleMatch $manifest.name)) {throw 'Host mismatch'}
    & "$app\ffmpeg.exe" -version | Select-Object -First 1
    if ($LASTEXITCODE) {throw 'Bundled ffmpeg failed'}
    $tray=Start-Process -FilePath "$app\Chunklark.exe" -ArgumentList '--background' -WindowStyle Hidden -PassThru
    Start-Sleep -Seconds 2
    if ($tray.HasExited -or (Invoke-RestMethod "$base/health") -ne 'downloader-v1') {throw 'Tray startup failed'}
    if (!(Invoke-WebRequest -UseBasicParsing "$base/").Content.Contains("Chunklark v$version")) {
        throw 'Dashboard version mismatch'
    }
    # Serve a short local audio track and make the installed Rust engine convert it.
    & "$app\ffmpeg.exe" -v error -f lavfi -i sine=duration=1 -c:a aac "$test\sample.m4a"
    if ($LASTEXITCODE) {throw 'Could not generate test audio'}
    $sample=[IO.File]::ReadAllBytes("$test\sample.m4a")
    $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
    $listener.Start()
    try {
        $request=$listener.AcceptTcpClientAsync()
        $job=@{action='add';name='test.mp3';folder=$env:CHUNKLARK_DIR;direct=$true;audio=$true;
            url="http://127.0.0.1:$($listener.LocalEndpoint.Port)/sample.m4a"}
        $null=Invoke-RestMethod "$base/api" -Method Post -ContentType 'application/json' -Headers @{Origin=$base} -Body ($job | ConvertTo-Json)
        if (!$request.Wait(8000)) {throw 'No request for test audio'}
        $client=$request.Result
        $stream=$client.GetStream()
        $stream.ReadTimeout=5000
        $reader=[IO.StreamReader]::new($stream)
        while ($reader.ReadLine()) {}
        $header=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: audio/mp4`r`nContent-Length: $($sample.Length)`r`nConnection: close`r`n`r`n")
        $stream.Write($header,0,$header.Length)
        $stream.Write($sample,0,$sample.Length)
    } finally {
        if ($client) {$client.Dispose()}
        $listener.Stop()
    }
    $output="$env:CHUNKLARK_DIR\test.mp3"
    for ($i=0;$i -lt 60 -and !(Test-Path -LiteralPath $output);$i++) {Start-Sleep -Milliseconds 200}
    & "$app\ffmpeg.exe" -v error -f mp3 -i $output -f null -
    if ($LASTEXITCODE) {throw 'Installed MP3 conversion failed'}
    Write-Output 'Dashboard MP3 conversion passed with a Windows-only PATH.'
    $again=Start-Process -FilePath "$app\Chunklark.exe" -ArgumentList '--background' -WindowStyle Hidden -PassThru
    if (!$again.WaitForExit(5000) -or $again.ExitCode -or $tray.HasExited) {throw 'Second launch failed'}
    Set-Content -LiteralPath "$env:CHUNKLARK_DIR\example.txt" -Value 'keep'
    Write-Output 'Registry, native host, extension ID, dashboard and duplicate launch passed.'
} finally {
    $env:Path=$oldPath
    if ($tray -and !$tray.HasExited -and $tray.Path -eq "$app\Chunklark.exe") {
        Stop-Process -InputObject $tray
        $tray.WaitForExit()
    }
    if (Test-Path -LiteralPath "$app\unins000.exe") {
        $uninstaller=Start-Process -FilePath "$app\unins000.exe" -ArgumentList $flags -WindowStyle Hidden -Wait -PassThru
        if ($uninstaller.ExitCode) {throw 'Uninstall failed'}
    }
}
foreach ($key in ($keys + $uninstall)) {
    if (Test-Path -LiteralPath $key) {throw "Leftover registration at $key"}
}
if ((Test-Path -LiteralPath "$app\Chunklark.exe") -or (Get-Content "$env:CHUNKLARK_DIR\example.txt") -ne 'keep') {throw 'Uninstall verification failed'}
Write-Output 'Uninstall removed registrations and preserved the test download.'
