import { describe, expect, it } from 'vitest';
import { formatDateTimeVN, formatTimeVN, parseServerDate } from '../lib/dateTime';

describe('dateTime UTC -> Local formatter', () => {
  it('parses nanosecond RFC3339 UTC and SQLite UTC strings consistently', () => {
    const d1 = parseServerDate('2026-12-09T06:30:10.352543900+00:00');
    const d2 = parseServerDate('2026-12-09 06:30:10');
    expect(d1).not.toBeNull();
    expect(d2).not.toBeNull();
    expect(Math.floor(d1!.getTime() / 1000)).toBe(Math.floor(d2!.getTime() / 1000));
    expect(formatDateTimeVN('2026-12-09T06:30:10.352543900+00:00')).toBe(
      formatDateTimeVN('2026-12-09 06:30:10')
    );
    expect(formatTimeVN('2026-12-09T06:30:10.352543900+00:00')).toBe(
      formatTimeVN('2026-12-09 06:30:10')
    );
  });
});
