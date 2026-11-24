$lum_handler_installed = $false
try {
    Import-Module PSReadLine -ErrorAction Stop
    $global:lum_previous_history_handler = (Get-PSReadLineOption).AddToHistoryHandler
    $global:lum_previous_prompt = (Get-Command prompt -CommandType Function -ErrorAction Stop).ScriptBlock
    if ($null -eq $global:lum_previous_history_handler -or $null -eq $global:lum_previous_prompt) { throw 'unsupported shell configuration' }
    Set-PSReadLineOption -AddToHistoryHandler {
        param($line)
        $decision = $global:lum_previous_history_handler.Invoke($line)
        if (($decision -is [bool] -and $decision) -or "$decision" -eq 'MemoryAndFile') {
            $bytes = [Text.Encoding]::UTF8.GetBytes($line)
            $count = [Math]::Min($bytes.Length, 240)
            $hex = [BitConverter]::ToString($bytes, 0, $count).Replace('-', '')
            $suffix = if ($bytes.Length -gt $count) { ';truncated' } else { '' }
            [Console]::Write(([char]27) + ']133;C;lumhex:' + $hex + $suffix + ([char]7))
        }
        return $decision
    }
    $lum_handler_installed = $true
    function global:prompt {
        $values = @($?, (& $global:lum_previous_prompt))
        $status = if ($values[0]) { 'lum-ok' } else { 'lum-fail' }
        [Console]::Write(([char]27) + ']133;D;' + $status + ([char]7))
        if ($values.Length -gt 1) { $values[1..($values.Length - 1)] }
    }
    [Console]::Write(([char]27) + ']1337;LUM;PS;ready' + ([char]7))
} catch {
    if ($lum_handler_installed) {
        try { Set-PSReadLineOption -AddToHistoryHandler $global:lum_previous_history_handler } catch { }
        try { Set-Item Function:\global:prompt -Value $global:lum_previous_prompt } catch { }
    }
    try { [Console]::Write(([char]27) + ']1337;LUM;PS;failed' + ([char]7)) } catch { }
    [Console]::Error.WriteLine('LUM: PowerShell command block integration unavailable.')
}
