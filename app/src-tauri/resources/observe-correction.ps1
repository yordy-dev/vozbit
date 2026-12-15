$ErrorActionPreference = 'Stop'
$MaxObservedText = 200000
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
. (Join-Path $PSScriptRoot 'correction-diff.ps1')

function Stop-Observation([string]$reason) {
    if ($env:VOZBIT_LEARNING_TEST -eq '1') { [Console]::Error.WriteLine($reason) }
    [Console]::Out.WriteLine((@{kind='status';code=$reason}|ConvertTo-Json -Compress))
    [Console]::Out.Flush()
    exit
}

function Get-FieldPatterns($element) {
    $textPattern = $null
    $valuePattern = $null
    $legacyPattern = $null
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$valuePattern) -and $valuePattern.Current.IsReadOnly) { return $null }
    if (-not $element.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern, [ref]$textPattern)) {
        if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$valuePattern)) {
            if ($valuePattern.Current.IsReadOnly) { return $null }
        } else {
            $handle = [IntPtr]$element.Current.NativeWindowHandle
            if ($handle -eq [IntPtr]::Zero) { return $null }
            $legacyPattern = $handle
        }
    }
    return [pscustomobject]@{ Text = $textPattern; Value = $valuePattern; Legacy = $legacyPattern }
}

function Read-FieldText($patterns) {
    if ($null -ne $patterns.Text) { return [string]$patterns.Text.DocumentRange.GetText($MaxObservedText + 1) }
    if ($null -ne $patterns.Value) { return [string]$patterns.Value.Current.Value }
    return [VozbitLearningWindowText]::Read($patterns.Legacy)
}

function Get-CaretOffset($patterns) {
    if ($null -eq $patterns.Text) { return $null }
    $ranges = $patterns.Text.GetSelection()
    if ($ranges.Length -ne 1) { return $null }
    $before = $patterns.Text.DocumentRange.Clone()
    $before.MoveEndpointByRange(
        [System.Windows.Automation.Text.TextPatternRangeEndpoint]::End,
        $ranges[0],
        [System.Windows.Automation.Text.TextPatternRangeEndpoint]::Start)
    return $before.GetText($MaxObservedText + 1).Length
}

function Find-AnchoredTarget($request) {
    $anchor = $request.anchor
    $start = [int]$anchor.span_start
    $length = [int]$anchor.span_length
    $baseline = [string]$anchor.baseline
    if ($baseline.Length -gt $MaxObservedText -or $start -lt 0 -or $length -lt 1 -or $start -gt $baseline.Length -or $length -gt $baseline.Length - $start) { return $null }
    if ($baseline.Substring($start,$length) -cne [string]$request.text) { return $null }
    $runtime = @($anchor.runtime_id) -join ','
    if ([string]::IsNullOrWhiteSpace($runtime)) { return $null }
    $roots = [System.Collections.Generic.List[object]]::new()
    foreach ($handle in @([long]$anchor.focus,[long]$anchor.window) | Select-Object -Unique) {
        try {
            if ($handle -ne 0) { $roots.Add([System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$handle)) }
        } catch { continue }
    }
    foreach ($root in $roots) {
        $candidates = [System.Collections.Generic.List[object]]::new()
        $candidates.Add($root)
        foreach ($child in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)) { $candidates.Add($child) }
        foreach ($candidate in $candidates) {
            try {
                if ($candidate.Current.ProcessId -ne $request.pid -or $candidate.Current.IsPassword -or -not $candidate.Current.IsEnabled) { continue }
                if (($candidate.GetRuntimeId() -join ',') -cne $runtime) { continue }
                $patterns = Get-FieldPatterns $candidate
                if ($null -eq $patterns) { return $null }
                return [pscustomobject]@{Element=$candidate;Patterns=$patterns;Baseline=$baseline;Span=[pscustomobject]@{Start=$start;Length=$length}}
            } catch { continue }
        }
    }
    return $null
}

function Get-ElementIdentity($element) {
    $rectangle = $element.Current.BoundingRectangle
    return [pscustomobject]@{
        Runtime = ($element.GetRuntimeId() -join ',')
        AutomationId = [string]$element.Current.AutomationId
        ControlType = [string]$element.Current.ControlType.ProgrammaticName
        Left = [double]$rectangle.Left
        Top = [double]$rectangle.Top
        Width = [double]$rectangle.Width
        Height = [double]$rectangle.Height
    }
}

function Test-SameEditable($expected, $current) {
    if ($current.Runtime -ceq $expected.Runtime) { return $true }
    # A retained delivery anchor identifies one exact editor. A different tab
    # can have the same AutomationId and geometry; never learn its contents.
    if ($null -ne $request.anchor) { return $false }
    if ($current.ControlType -ne $expected.ControlType) { return $false }
    if ($expected.AutomationId.Length -gt 0 -and $current.AutomationId -ceq $expected.AutomationId) { return $true }
    $centerX1 = $expected.Left + ($expected.Width / 2)
    $centerY1 = $expected.Top + ($expected.Height / 2)
    $centerX2 = $current.Left + ($current.Width / 2)
    $centerY2 = $current.Top + ($current.Height / 2)
    return ([Math]::Abs($centerX1 - $centerX2) -le 16 -and [Math]::Abs($centerY1 - $centerY2) -le 16)
}

function ConvertTo-NormalizedText([string]$text) {
    $builder = [Text.StringBuilder]::new()
    $map = [System.Collections.Generic.List[int]]::new()
    $inWhitespace = $false
    for ($index = 0; $index -lt $text.Length; $index++) {
        $character = $text[$index]
        if ([char]::IsWhiteSpace($character) -or $character -eq [char]0x00A0) {
            if (-not $inWhitespace) {
                [void]$builder.Append(' ')
                $map.Add($index)
                $inWhitespace = $true
            }
        } else {
            [void]$builder.Append($character)
            $map.Add($index)
            $inWhitespace = $false
        }
    }
    return [pscustomobject]@{ Text = $builder.ToString(); Map = $map; OriginalLength = $text.Length }
}

function Find-DictatedSpan([string]$baseline, [string]$dictated, $caretOffset) {
    $variants = @($dictated)
    if ($dictated.EndsWith(' ')) { $variants += $dictated.TrimEnd() }
    foreach ($variant in $variants | Select-Object -Unique) {
        if ($variant.Length -eq 0) { continue }
        $positions = [System.Collections.Generic.List[int]]::new()
        $position = $baseline.IndexOf($variant, [StringComparison]::Ordinal)
        while ($position -ge 0) {
            $positions.Add($position)
            $position = $baseline.IndexOf($variant, $position + 1, [StringComparison]::Ordinal)
        }
        if ($positions.Count -gt 0) {
            $chosen = $positions[$positions.Count - 1]
            if ($null -ne $caretOffset) {
                $eligible = @($positions | Where-Object { $_ + $variant.Length -le $caretOffset + 1 })
                if ($eligible.Count -gt 0) { $chosen = $eligible[$eligible.Count - 1] }
            }
            return [pscustomobject]@{ Start = $chosen; Length = $variant.Length }
        }
    }

    $normalizedBaseline = ConvertTo-NormalizedText $baseline
    $normalizedDictated = (ConvertTo-NormalizedText $dictated.TrimEnd()).Text.Trim()
    if ($normalizedDictated.Length -eq 0) { return $null }
    $normalizedStart = $normalizedBaseline.Text.LastIndexOf($normalizedDictated, [StringComparison]::Ordinal)
    if ($normalizedStart -lt 0) { return $null }
    $start = $normalizedBaseline.Map[$normalizedStart]
    $lastNormalized = $normalizedStart + $normalizedDictated.Length - 1
    $end = if ($lastNormalized + 1 -lt $normalizedBaseline.Map.Count) {
        $normalizedBaseline.Map[$lastNormalized + 1]
    } else { $normalizedBaseline.OriginalLength }
    return [pscustomobject]@{ Start = $start; Length = $end - $start }
}

function Find-TargetElement([int]$targetPid, [string]$dictated) {
    $script:targetDebug = [System.Collections.Generic.List[string]]::new()
    $elements = [System.Collections.Generic.List[object]]::new()
    $focused = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($null -ne $focused -and $focused.Current.ProcessId -eq $targetPid) { $elements.Add($focused) }
    $process = Get-Process -Id $targetPid -ErrorAction SilentlyContinue
    $windowRoot = if ($null -ne $process -and $process.MainWindowHandle -ne [IntPtr]::Zero) {
        [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
    } else { $null }
    if ($null -ne $windowRoot) {
        $elements.Add($windowRoot)
        foreach ($candidate in $windowRoot.FindAll(
            [System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition)) {
            if ($candidate.Current.ProcessId -eq $targetPid) { $elements.Add($candidate) }
        }
    } else {
        $condition = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
            $targetPid)
        foreach ($candidate in [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
            [System.Windows.Automation.TreeScope]::Descendants,
            $condition)) {
            $elements.Add($candidate)
        }
    }
    $best = $null
    foreach ($candidate in $elements) {
        try {
            if ($candidate.Current.IsPassword) { continue }
            $candidatePatterns = Get-FieldPatterns $candidate
            if ($null -eq $candidatePatterns) { continue }
            $candidateText = Read-FieldText $candidatePatterns
            if ($env:VOZBIT_LEARNING_TEST -eq '1') {
                $script:targetDebug.Add("$($candidate.Current.ControlType.ProgrammaticName):$($candidateText.Length):$($candidateText | ConvertTo-Json -Compress)")
            }
            if ($candidateText.Length -gt $MaxObservedText) { continue }
            $candidateSpan = @(Find-DictatedSpan $candidateText $dictated $null) |
                Where-Object { $null -ne $_ } |
                Select-Object -Last 1
            if ($env:VOZBIT_LEARNING_TEST -eq '1') { $script:targetDebug.Add("span:$($candidateSpan.Start):$($candidateSpan.Length)") }
            if ($null -eq $candidateSpan) { continue }
            if ($null -ne $best -and $best.Baseline.Length -le $candidateText.Length) { continue }
            $best = [pscustomobject]@{
                Element = $candidate
                Patterns = $candidatePatterns
                Baseline = $candidateText
                Span = $candidateSpan
            }
            if ($env:VOZBIT_LEARNING_TEST -eq '1') { $script:targetDebug.Add('best-set') }
        } catch {
            if ($env:VOZBIT_LEARNING_TEST -eq '1') { $script:targetDebug.Add("error:$($_.Exception.Message)") }
            continue
        }
    }
    return $best
}

function Get-EditedDictatedText([string]$baseline, $span, [string]$current) {
    $prefix = $baseline.Substring(0, $span.Start)
    $suffix = $baseline.Substring($span.Start + $span.Length)
    if ($current.StartsWith($prefix, [StringComparison]::Ordinal) -and
        $current.EndsWith($suffix, [StringComparison]::Ordinal)) {
        $length = $current.Length - $prefix.Length - $suffix.Length
        if ($length -ge 0) { return $current.Substring($prefix.Length, $length) }
    }

    # Chromium and Electron may normalize line endings or non-breaking spaces
    # after insertion. Short local anchors keep the observed span stable without
    # requiring the entire editor document to remain byte-for-byte identical.
    $prefixAnchor = if ($prefix.Length -gt 96) { $prefix.Substring($prefix.Length - 96) } else { $prefix }
    $suffixAnchor = if ($suffix.Length -gt 96) { $suffix.Substring(0, 96) } else { $suffix }
    $normalizedCurrent = ConvertTo-NormalizedText $current
    $normalizedPrefix = (ConvertTo-NormalizedText $prefixAnchor).Text
    $normalizedSuffix = (ConvertTo-NormalizedText $suffixAnchor).Text
    $start = 0
    if ($normalizedPrefix.Length -gt 0) {
        $prefixAt = $normalizedCurrent.Text.LastIndexOf($normalizedPrefix, [StringComparison]::Ordinal)
        if ($prefixAt -lt 0) { return $null }
        $start = $prefixAt + $normalizedPrefix.Length
    }
    $end = $normalizedCurrent.Text.Length
    if ($normalizedSuffix.Length -gt 0) {
        $end = $normalizedCurrent.Text.IndexOf($normalizedSuffix, $start, [StringComparison]::Ordinal)
        if ($end -lt $start) { return $null }
    }
    $originalStart = if ($start -lt $normalizedCurrent.Map.Count) { $normalizedCurrent.Map[$start] } else { $normalizedCurrent.OriginalLength }
    $originalEnd = if ($end -lt $normalizedCurrent.Map.Count) { $normalizedCurrent.Map[$end] } else { $normalizedCurrent.OriginalLength }
    if ($originalEnd -lt $originalStart) { return $null }
    return $current.Substring($originalStart, $originalEnd - $originalStart).Trim()
}

function Write-Candidates([string]$before, [string]$after) {
    [object[]]$candidates = @(Get-CorrectionCandidates $before $after)
    if ($candidates.Count -eq 0) { return 0 }
    $batch = [ordered]@{
        original = $before
        edited = $after
        candidates = $candidates
    }
    [Console]::Out.WriteLine(($batch | ConvertTo-Json -Compress -Depth 5))
    [Console]::Out.Flush()
    return $candidates.Count
}

try {
    Add-Type -AssemblyName UIAutomationClient
    Add-Type -AssemblyName UIAutomationTypes
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class VozbitLearningWindowText {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextLength(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hWnd, StringBuilder value, int maxCount);
    public static string Read(IntPtr hWnd) {
        var length = GetWindowTextLength(hWnd);
        var value = new StringBuilder(Math.Max(1, length + 1));
        GetWindowText(hWnd, value, value.Capacity);
        return value.ToString();
    }
}
'@
    $request = [Console]::ReadLine() | ConvertFrom-Json
    $element = [System.Windows.Automation.AutomationElement]::FocusedElement
    if ($request.selection) {
        if ($null -eq $element -or $element.Current.IsPassword -or $element.Current.ProcessId -ne $request.pid) { Stop-Observation 'initial-focus' }
        $patterns = Get-FieldPatterns $element
        if ($null -eq $patterns) { Stop-Observation 'initial-pattern' }
        if ($null -eq $patterns.Text) { exit }
        $ranges = $patterns.Text.GetSelection()
        if ($ranges.Length -ne 1) { exit }
        $selected = $ranges[0].GetText(81).Trim()
        if ($selected.Length -lt 1 -or $selected.Length -gt 80 -or $selected -match '[\r\n]') { exit }
        @{term=$selected;replacement=$selected} | ConvertTo-Json -Compress
        exit
    }

    $target = $null
    for ($attempt = 0; $attempt -lt 15 -and $null -eq $target; $attempt++) {
        if ($null -ne $request.anchor) { $target = Find-AnchoredTarget $request }
        else { $target = Find-TargetElement ([int]$request.pid) ([string]$request.text) }
        if ($null -eq $target) { Start-Sleep -Milliseconds 100 }
    }
    if ($null -eq $target) {
        if ($env:VOZBIT_LEARNING_TEST -eq '1') { Stop-Observation ("initial-target " + ($script:targetDebug -join '|')) }
        Stop-Observation 'initial-target'
    }
    $element = $target.Element
    $patterns = $target.Patterns
    $baseline = $target.Baseline
    $span = $target.Span
    $identity = Get-ElementIdentity $element
    if ($null -eq $span) {
        if ($env:VOZBIT_LEARNING_TEST -eq '1') {
            Stop-Observation ("dictated-span baseline=" + ($baseline | ConvertTo-Json -Compress) + " request=" + ([string]$request.text | ConvertTo-Json -Compress))
        }
        Stop-Observation 'dictated-span'
    }
    $dictated = $baseline.Substring($span.Start, $span.Length)
    if ($env:VOZBIT_LEARNING_TEST -eq '1') { [Console]::Error.WriteLine('ready') }
    [Console]::Out.WriteLine((@{kind='status';code='ready'}|ConvertTo-Json -Compress))
    [Console]::Out.Flush()
    $last = ''
    $stable = 0
    $focusMisses = 0
    $anchorMisses = 0
    $duration = if ($null -eq $request.duration_ms) { 120000 } else { [Math]::Min(120000,[Math]::Max(1000,[int]$request.duration_ms)) }
    $observationTimer = [Diagnostics.Stopwatch]::StartNew()
    while ($observationTimer.ElapsedMilliseconds -lt $duration) {
        Start-Sleep -Milliseconds 150
        if ($null -eq (Get-Process -Id $request.owner -ErrorAction SilentlyContinue)) { Stop-Observation 'owner-ended' }
        $currentElement = [System.Windows.Automation.AutomationElement]::FocusedElement
        if ($null -ne $currentElement -and $currentElement.Current.ProcessId -eq $request.pid -and $currentElement.Current.IsPassword) {
            Stop-Observation 'password-focus'
        }
        $observedElement = $null
        $currentIdentity = $null
        if ($null -ne $currentElement -and $currentElement.Current.ProcessId -eq $request.pid) {
            $currentIdentity = Get-ElementIdentity $currentElement
            if (Test-SameEditable $identity $currentIdentity) { $observedElement = $currentElement }
        }
        if ($null -eq $observedElement) {
            try {
                if ($element.Current.ProcessId -eq $request.pid -and -not $element.Current.IsPassword) {
                    $originalIdentity = Get-ElementIdentity $element
                    if (Test-SameEditable $identity $originalIdentity) {
                        $observedElement = $element
                        $currentIdentity = $originalIdentity
                    }
                }
            } catch { $observedElement = $null }
        }
        if ($null -eq $observedElement) {
            $focusMisses++
            if ($focusMisses -ge 40) { Stop-Observation 'unavailable-editable' }
            continue
        }
        $focusMisses = 0
        $currentPatterns = Get-FieldPatterns $observedElement
        if ($null -eq $currentPatterns) { Stop-Observation 'changed-pattern' }
        $current = Read-FieldText $currentPatterns
        if ($current.Length -gt $MaxObservedText) { Stop-Observation 'field-too-large' }
        $changed = Get-EditedDictatedText $baseline $span $current
        if ($null -eq $changed) {
            $anchorMisses++
            if ($anchorMisses -ge 40) { Stop-Observation 'changed-anchors' }
            continue
        }
        $anchorMisses = 0
        if ($changed -ceq $dictated) { $last = ''; $stable = 0; continue }
        if ($env:VOZBIT_LEARNING_TEST -eq '1' -and $stable -eq 0) { [Console]::Error.WriteLine('change-seen') }
        if ($changed -ceq $last) { $stable++ } else { $last = $changed; $stable = 0 }
        # About 800 ms avoids learning half-typed words while keeping the
        # correction flow immediate for normal editing.
        if ($stable -lt 5) { continue }
        $written = Write-Candidates $dictated $changed
        if ($env:VOZBIT_LEARNING_TEST -eq '1') { [Console]::Error.WriteLine("candidates=$written") }
        $dictated = $changed
        $last = ''
        $stable = 0
        $identity = $currentIdentity
        $element = $observedElement
    }
} catch {
    if ($env:VOZBIT_LEARNING_TEST -eq '1') { [Console]::Error.WriteLine("exception: $($_.Exception.Message)") }
    Stop-Observation 'observer-error'
}
