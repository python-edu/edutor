# Edutor — field measurements

This document is a realistic editing fixture. It is safe to modify.Use repeated word motions on the lines above. Test both directions. For backward find, start near the end. For forward find, start near the beginning. Open it together with editor-test.py to exercise independent buffers.

## Words and punctuation

alpha beta gamma delta epsilon
alpha  beta   gamma    delta
measurement_value measurementValue measurement-value
station-01 station_02 station03 station_10
abc.def, ghi: jkl; mno! pqr? stu/vwx.
"a quoted phrase" and 'another quoted phrase'
[one, two, three] {north: 12, east: 34} (x + y)

Use repeated word motions on the lines above. Test both directions.
For backward find, start near the end. For forward find, start near the beginning.
aXX-bXX-cXX-dXX
aéé-x-ąą-y

## Unicode

Zażółć gęślą jaźń.
Łódź, Kraków, Wrocław, Gdańsk.
Latitude 50.0647° N; longitude 19.9450° E.
Combining character: é; composed character: é.
Symbols: ± × ÷ ≤ ≥ → ← ∆ µ Ω.
Japanese: 日本語; emoji: 🌍 🛰️ 🇵🇱

## Measurement table

| Station | Elevation (m) | Reference (m) | Difference (m) |
| --- | ---: | ---: | ---: |
| ST01 | 244.12 | 244.00 | 0.12 |
| ST02 | 248.50 | 248.80 | -0.30 |
| ST03 | 252.89 | 252.75 | 0.14 |
| ST04 | 256.15 | 256.10 | 0.05 |

## Lists

1. Read measurements.
2. Check missing values.
3. Calculate differences.
4. Save the report.

- Field observations
  - Weather: cloudy
  - Instrument: GNSS receiver
  - Surface: grass
- Processing
  - Filter invalid values.
  - Calculate summary statistics.

## Code block

```python
measurements = [12.5, 15.75, 17.25]
average = sum(measurements) / len(measurements)
print(average)
```

## Boundary tests

No trailing whitespace.
One trailing space follows this period. 
Two trailing spaces follow this period.  
    Indentation: four spaces.
	A literal tab at the beginning of this line.

This deliberately long line describes how independent document buffers preserve their own cursor, selection, undo history, and modified state when the active document changes, even when lines extend beyond the visible terminal width.

Short.
A longer line for vertical navigation.
Tiny.
Another longer line for vertical navigation.


## Last section

Test absolute and relative line jumps between sections.
Test selecting several consecutive lines, deleting them, and undoing.
Test Save As under a different name, leaving the original file intact.
The final line ends with a period.
