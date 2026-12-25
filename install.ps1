# Installs Taricha on Windows, or updates it. In PowerShell:
#   irm https://raw.githubusercontent.com/marcikicnemking/Taricha/main/install.ps1 | iex
# It downloads the setup of the newest release and runs it, for you alone and without administrator rights.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # Windows PowerShell downloads many times slower with the progress bar
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $from = 'https://github.com/marcikicnemking/Taricha/releases/latest/download/Taricha-Setup.exe'
    $folder = Join-Path ([IO.Path]::GetTempPath()) "taricha-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $folder | Out-Null
    try {
        $setup = Join-Path $folder 'Taricha-Setup.exe'
        Write-Host 'Downloading Taricha...'
        try { Invoke-WebRequest $from -OutFile $setup -UseBasicParsing }
        catch { Write-Host "Couldn't download Taricha: $($_.Exception.Message)" -ForegroundColor Red; return }
        Write-Host 'Installing...'
        $run = Start-Process $setup '/P' -Wait -PassThru # /P: without questions
        if ($run.ExitCode -ne 0) { Write-Host "The setup stopped with code $($run.ExitCode)." -ForegroundColor Red; return }
        Write-Host 'Done. Taricha is on your desktop and in the Start menu.' -ForegroundColor Green
    } finally {
        Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
    }
}
