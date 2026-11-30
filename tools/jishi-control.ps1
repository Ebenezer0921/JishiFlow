param(
    [Parameter(Mandatory=$true)][string]$Action,
    [string]$ArgumentsJson = '{}',
    [string]$InputFile
)

$ErrorActionPreference = 'Stop'
try {
    $endpointPath = Join-Path $env:APPDATA 'com.jishi.reminder\agent-control.json'
    if (-not (Test-Path -LiteralPath $endpointPath)) { throw '找不到本机控制通道，请先启动支持 Agent 控制的及时提醒。' }
    $endpoint = Get-Content -LiteralPath $endpointPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($InputFile) { $ArgumentsJson = Get-Content -LiteralPath $InputFile -Raw -Encoding UTF8 }
    $arguments = ConvertFrom-Json -InputObject $ArgumentsJson
    if ($null -eq $arguments -or $arguments -isnot [pscustomobject]) { throw '参数必须是 JSON 对象。' }
    $request = @{}; foreach ($property in $arguments.PSObject.Properties) { $request[$property.Name] = $property.Value }
    $request.action = $Action
    $request.token = [string]$endpoint.token
    $client = [System.Net.Sockets.TcpClient]::new()
    try {
        $client.Connect('127.0.0.1', [int]$endpoint.port)
        $client.ReceiveTimeout = 15000
        $client.SendTimeout = 5000
        $stream = $client.GetStream()
        $utf8 = [System.Text.UTF8Encoding]::new($false)
        $writer = [System.IO.StreamWriter]::new($stream, $utf8, 4096, $true)
        $reader = [System.IO.StreamReader]::new($stream, $utf8, $false, 4096, $true)
        $writer.WriteLine((ConvertTo-Json -InputObject $request -Depth 20 -Compress))
        $writer.Flush()
        $line = $reader.ReadLine()
        if (-not $line) { throw '程序没有返回结果。' }
        $response = ConvertFrom-Json -InputObject $line
        Write-Output $line
        if (-not $response.ok) { exit 1 }
    } finally { $client.Dispose() }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
