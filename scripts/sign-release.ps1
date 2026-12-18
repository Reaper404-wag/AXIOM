param([Parameter(Mandatory=$true)][string]$Archive)
$ErrorActionPreference = 'Stop'
$file = Get-Item -LiteralPath $Archive
if ($file.Name -cnotmatch '^AXIOM-([0-9]+\.[0-9]+\.[0-9]+)-windows-x64\.zip$') { throw 'Unexpected release filename' }
$version = $Matches[1]
$sha = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
$payload = [Text.Encoding]::ASCII.GetBytes("AXIOM/windows-x64/$version/$sha")
$key = [Security.Cryptography.CngKey]::Open('AXIOM.Reaper404-wag.WindowsRelease.v1')
try {
    $point = $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    $public = '04' + [BitConverter]::ToString($point[8..71]).Replace('-','').ToLowerInvariant()
    if ($public -cne '0484634d2a2ca1954ba66413aefea432f4e4de86baaf56973ca5d554a575df76a2f26bd154ec7aee9e9ed92e1bf0c816c221a2b4ae0dd6aee9510fc37478e42c77') { throw 'Unexpected release key' }
    $signer = [Security.Cryptography.ECDsaCng]::new($key)
    try {
        $digest = [Security.Cryptography.SHA256]::Create().ComputeHash($payload)
        $signature = $signer.SignHash($digest)
        if ($signature.Length -ne 64 -or !$signer.VerifyHash($digest,$signature)) { throw 'Signature check failed' }
        $dest = [IO.File]::Open($file.FullName + '.sig',[IO.FileMode]::CreateNew)
        try { $dest.Write($signature,0,$signature.Length) } finally { $dest.Dispose() }
    } finally { $signer.Dispose() }
} finally { $key.Dispose() }
