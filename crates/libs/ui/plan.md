# Build list rows before placement

Try lists alone on a separate branch. Build rows for the last known scroll position before
placement. Request another build only if placement needs different rows. Leave `responsive`
and public `Layout` unchanged.

Count passes on ordinary frames and run the [review checks](design.md#how-to-judge-a-change).
Stop if common frames need more than one extra pass or scrolling is measurably slower.
Record a failed experiment in `design.md` and keep the current design.

If lists pass, agree on how `Layout` builders get their size before moving `responsive`.
Keep the result only if total source shrinks and it removes `current`, `current_children`,
the component and ids in `Realize` and the distinction between rebuilds and answers to edits.

## Scroll baseline

Release at 144 DPI, ranges of three run medians. The headless harness includes invariant
checks. The `ui-compare` table measures ten wheel inputs per run to DWM presentation, not
physical display. Reestablish the baseline when conditions change.

| Workload | Before separating placement |
| --- | --- |
| Scroll 100,000 rows | 723-763 us |
| Scroll 100,000 editable rows | 1085-1097 us |
| Table wheel response, 10,000 rows | 11.8-19.4 ms |
