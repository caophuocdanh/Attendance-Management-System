import React from 'react';
import { ArrowDown, ArrowUp, ArrowUpDown } from 'lucide-react';
import { SortState } from '../lib/useTableSort';

interface SortableThProps {
  label: string;
  sortKey: string;
  sortState: SortState | null;
  onSort: (key: string) => void;
  align?: 'left' | 'right' | 'center';
  className?: string;
}

export const SortableTh: React.FC<SortableThProps> = ({
  label,
  sortKey,
  sortState,
  onSort,
  align = 'left',
  className = 'p-3',
}) => {
  const active = sortState?.key === sortKey ? sortState.direction : null;
  const justifyClass =
    align === 'right' ? 'justify-end' : align === 'center' ? 'justify-center' : 'justify-start';
  const textAlignClass =
    align === 'right' ? 'text-right' : align === 'center' ? 'text-center' : 'text-left';

  return (
    <th
      onClick={() => onSort(sortKey)}
      title="Nhấn để sắp xếp"
      className={`${className} ${textAlignClass} cursor-pointer select-none hover:text-slate-800 dark:hover:text-slate-100 transition-colors`}
    >
      <span className={`inline-flex items-center gap-1 ${justifyClass}`}>
        <span>{label}</span>
        {active === 'asc' ? (
          <ArrowUp className="h-3 w-3 text-accent shrink-0" />
        ) : active === 'desc' ? (
          <ArrowDown className="h-3 w-3 text-accent shrink-0" />
        ) : (
          <ArrowUpDown className="h-3 w-3 opacity-35 shrink-0" />
        )}
      </span>
    </th>
  );
};
