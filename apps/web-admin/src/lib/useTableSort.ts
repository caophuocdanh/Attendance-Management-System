import { useMemo, useState } from 'react';

export type SortDirection = 'asc' | 'desc';

export interface SortState {
  key: string;
  direction: SortDirection;
}

export type SortValue = string | number | boolean | null | undefined;

function isEmptySortValue(v: SortValue): boolean {
  return v === null || v === undefined || v === '';
}

function compareSortValues(a: SortValue, b: SortValue, direction: SortDirection): number {
  const aEmpty = isEmptySortValue(a);
  const bEmpty = isEmptySortValue(b);
  if (aEmpty && bEmpty) return 0;
  if (aEmpty) return 1; // Always push empty values to the bottom
  if (bEmpty) return -1;

  let cmp = 0;
  if (typeof a === 'number' && typeof b === 'number') {
    if (Number.isNaN(a) && Number.isNaN(b)) cmp = 0;
    else if (Number.isNaN(a)) return 1;
    else if (Number.isNaN(b)) return -1;
    else cmp = a - b;
  } else if (typeof a === 'boolean' && typeof b === 'boolean') {
    cmp = a === b ? 0 : a ? 1 : -1;
  } else {
    cmp = String(a).localeCompare(String(b), 'vi', { numeric: true, sensitivity: 'base' });
  }

  return direction === 'desc' ? -cmp : cmp;
}

export function useTableSort<T>(
  rows: T[],
  accessors: Record<string, (row: T) => SortValue>,
  initialSort: SortState | null = null,
) {
  const [sortState, setSortState] = useState<SortState | null>(initialSort);

  const toggleSort = (key: string) => {
    setSortState((prev) => {
      if (!prev || prev.key !== key) return { key, direction: 'asc' };
      if (prev.direction === 'asc') return { key, direction: 'desc' };
      return null;
    });
  };

  const sortedRows = useMemo(() => {
    if (!sortState) return rows;
    const getter = accessors[sortState.key];
    if (!getter) return rows;
    return [...rows].sort((ra, rb) =>
      compareSortValues(getter(ra), getter(rb), sortState.direction),
    );
  }, [rows, sortState, accessors]);

  return { sortedRows, sortState, toggleSort };
}
