param([ValidateSet('check','major','minor','patch')][string]$Action='check')
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$patterns=[ordered]@{
    'Cargo.toml'='(?m)^version = "(\d+\.\d+\.\d+)"\r?$'
    'Cargo.lock'='(?m)^name = "chunklark"\r?\nversion = "(\d+\.\d+\.\d+)"\r?$'
    'extension/manifest.json'='(?m)^  "version": "(\d+\.\d+\.\d+)",'
}
$files=@{}
$version=$null
foreach ($name in $patterns.Keys) {
    $path=Join-Path $root $name
    $text=[IO.File]::ReadAllText($path)
    $found=[regex]::Matches($text,$patterns[$name])
    if ($found.Count -ne 1) {throw "Expected one release version in $name"}
    $field=$found[0].Groups[1]
    if (!$version) {$version=$field.Value}
    if ($field.Value -ne $version) {throw "$name has $($field.Value), expected $version from Cargo.toml"}
    $files[$path]=@{text=$text;field=$field}
}
$parts=[int[]]($version.Split('.'))
if ($Action -ne 'check') {
    $index=[array]::IndexOf(@('major','minor','patch'),$Action)
    $parts[$index]++
    for ($i=$index+1;$i -lt 3;$i++) {$parts[$i]=0}
}
if (($parts | Measure-Object -Maximum).Maximum -gt 65535) {throw 'Version component exceeds the Windows and browser limit'}
$next=$parts -join '.'
if ($Action -ne 'check') {
    foreach ($path in $files.Keys) {
        $item=$files[$path]
        $updated=$item.text.Remove($item.field.Index,$item.field.Length).Insert($item.field.Index,$next)
        [IO.File]::WriteAllText($path,$updated,[Text.UTF8Encoding]::new($false))
    }
}
$next
