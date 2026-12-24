# Installs or updates ripen on Windows:
#
#   irm https://github.com/yusifaliyevpro/ripen/releases/latest/download/install.ps1 | iex
#
# $env:RIPEN_INSTALL   the folder for ripen. By default the one it is in already, or %LOCALAPPDATA%\Programs\ripen
# $env:RIPEN_VERSION   a version such as 2.1.0. By default the latest one
# $env:RIPEN_NO_PATH   set it to leave the PATH alone

function Install-Ripen {
    $ErrorActionPreference = 'Stop'
    # The progress bar makes downloads many times slower in Windows PowerShell.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $machine = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    $cpu = switch ($machine) {
        'AMD64' { 'x64' }
        'ARM64' { 'arm64' }
        default { throw "ripen: there is no build for $machine." }
    }

    $releases = if ($env:RIPEN_RELEASES) { $env:RIPEN_RELEASES } else { 'https://github.com/yusifaliyevpro/ripen/releases' }
    $from = if ($env:RIPEN_VERSION) { "$releases/download/v$($env:RIPEN_VERSION -replace '^v')" } else { "$releases/latest/download" }
    $archive = "ripen-win32-$cpu.zip"

    $folder = $env:RIPEN_INSTALL
    if (-not $folder) {
        # A ripen that was downloaded before. Package managers only have small programs or scripts there.
        $folder = Get-Command ripen -CommandType Application -All -ErrorAction SilentlyContinue |
            Where-Object { $_.Source -like '*.exe' -and $_.Source -notmatch '\\(node_modules|\.cargo|\.volta)\\' -and (Get-Item $_.Source).Length -gt 1MB } |
            Select-Object -First 1 | ForEach-Object { Split-Path $_.Source }
    }
    if (-not $folder) { $folder = Join-Path $env:LOCALAPPDATA 'Programs\ripen' }

    $temporary = Join-Path ([IO.Path]::GetTempPath()) "ripen-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $temporary | Out-Null
    try {
        Write-Host "Downloading ripen for win32-$cpu"
        Invoke-WebRequest "$from/$archive" -OutFile "$temporary\$archive" -UseBasicParsing
        Invoke-WebRequest "$from/SHA256SUMS" -OutFile "$temporary\SHA256SUMS" -UseBasicParsing
        $expected = Get-Content "$temporary\SHA256SUMS" | Where-Object { $_ -match "^([0-9a-f]{64}) [ *]$([regex]::Escape($archive))$" } | ForEach-Object { $Matches[1] }
        # Not Get-FileHash, which is missing when Windows PowerShell is started from PowerShell 7.
        $stream = [IO.File]::OpenRead("$temporary\$archive")
        try { $hash = [Security.Cryptography.SHA256]::Create().ComputeHash($stream) } finally { $stream.Dispose() }
        $actual = [BitConverter]::ToString($hash).Replace('-', '').ToLowerInvariant()
        if (-not $expected -or $actual -ne $expected) {
            throw 'ripen: the checksum of the download is wrong. Nothing was installed.'
        }

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [IO.Compression.ZipFile]::ExtractToDirectory("$temporary\$archive", "$temporary\program")
        $version = & "$temporary\program\ripen.exe" --version
        if ($LASTEXITCODE -ne 0) { throw "ripen: the program doesn't run on this system. Nothing was installed." }

        New-Item -ItemType Directory $folder -Force | Out-Null
        $target = Join-Path $folder 'ripen.exe'
        # Windows can't replace a program that is running, but it can rename it.
        Remove-Item "$target.old" -Force -ErrorAction SilentlyContinue
        if (Test-Path $target) { Move-Item $target "$target.old" -Force }
        Copy-Item "$temporary\program\ripen.exe" $target
        Remove-Item "$target.old" -Force -ErrorAction SilentlyContinue
        Write-Host "ripen $version is in $folder"
    } finally {
        Remove-Item $temporary -Recurse -Force -ErrorAction SilentlyContinue
    }

    if (($env:Path -split ';') -contains $folder) {
        $found = (Get-Command ripen -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
        if ($found -and $found -ne $target) { Write-Host "Another ripen comes first in your PATH: $found" }
    } elseif ($env:RIPEN_NO_PATH) {
        Write-Host "It isn't in your PATH."
    } else {
        # Read and written without replacing variables such as %USERPROFILE% in the other entries.
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        try {
            $path = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if (($path -split ';') -notcontains $folder) {
                $key.SetValue('Path', (@($path.TrimEnd(';'), $folder) | Where-Object { $_ }) -join ';', [Microsoft.Win32.RegistryValueKind]::ExpandString)
                # Setting any variable this way tells other programs to read them again.
                [Environment]::SetEnvironmentVariable('RIPEN_INSTALLER', $null, 'User')
            }
        } finally {
            $key.Dispose()
        }
        $env:Path = "$env:Path;$folder"
        Write-Host 'It was added to your PATH. Other terminals that are open have to be started again.'
    }
}

Install-Ripen
