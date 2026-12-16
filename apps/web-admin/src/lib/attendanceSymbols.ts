export interface AttendanceSymbolMeta {
  code: string;
  label: string;
  badgeClass: string;
  cellClass: string;
}

export const ATTENDANCE_SYMBOL_LEGEND: AttendanceSymbolMeta[] = [
  {
    code: 'X',
    label: 'Đủ công',
    badgeClass: 'text-emerald-600 dark:text-emerald-400 border-emerald-300/70 dark:border-emerald-700/70 bg-transparent',
    cellClass: 'text-emerald-600 dark:text-emerald-400 font-bold',
  },
  {
    code: 'X+OT',
    label: 'Có tăng ca',
    badgeClass: 'text-sky-600 dark:text-sky-400 border-sky-300/70 dark:border-sky-700/70 bg-transparent',
    cellClass: 'text-sky-600 dark:text-sky-400 font-bold',
  },
  {
    code: 'M',
    label: 'Đi muộn/Về sớm',
    badgeClass: 'text-amber-600 dark:text-amber-400 border-amber-300/70 dark:border-amber-700/70 bg-transparent',
    cellClass: 'text-amber-600 dark:text-amber-400 font-bold',
  },
  {
    code: '1C',
    label: 'Thiếu giờ ra (0.5)',
    badgeClass: 'text-orange-600 dark:text-orange-400 border-orange-300/70 dark:border-orange-700/70 bg-transparent',
    cellClass: 'text-orange-600 dark:text-orange-400 font-bold',
  },
  {
    code: 'P',
    label: 'Nghỉ phép',
    badgeClass: 'text-violet-600 dark:text-violet-400 border-violet-300/70 dark:border-violet-700/70 bg-transparent',
    cellClass: 'text-violet-600 dark:text-violet-400 font-bold',
  },
  {
    code: 'L',
    label: 'Lễ',
    badgeClass: 'text-pink-600 dark:text-pink-400 border-pink-300/70 dark:border-pink-700/70 bg-transparent',
    cellClass: 'text-pink-600 dark:text-pink-400 font-bold',
  },
  {
    code: 'V',
    label: 'Vắng',
    badgeClass: 'text-rose-600 dark:text-rose-400 border-rose-300/70 dark:border-rose-700/70 bg-transparent',
    cellClass: 'text-rose-600 dark:text-rose-400 font-bold',
  },
];

const EXTRA_SYMBOL_CLASSES: Record<string, { badgeClass: string; cellClass: string }> = {
  'L+': {
    badgeClass: 'text-pink-600 dark:text-pink-400 border-pink-300/70 dark:border-pink-700/70 bg-transparent',
    cellClass: 'text-pink-600 dark:text-pink-400 font-bold',
  },
  'X/2': {
    badgeClass: 'text-teal-600 dark:text-teal-400 border-teal-300/70 dark:border-teal-700/70 bg-transparent',
    cellClass: 'text-teal-600 dark:text-teal-400 font-bold',
  },
};

export function getAttendanceSymbolBadgeClass(symbol?: string | null): string {
  const key = (symbol || '').trim().toUpperCase();
  const found = ATTENDANCE_SYMBOL_LEGEND.find((item) => item.code === key);
  if (found) return found.badgeClass;
  if (EXTRA_SYMBOL_CLASSES[key]) return EXTRA_SYMBOL_CLASSES[key].badgeClass;
  return 'text-slate-700 dark:text-slate-300 border-slate-300/70 dark:border-slate-700 bg-transparent';
}

export function getAttendanceSymbolCellClass(symbol?: string | null): string {
  const key = (symbol || '').trim().toUpperCase();
  if (!key) return 'text-slate-300 dark:text-slate-600';
  const found = ATTENDANCE_SYMBOL_LEGEND.find((item) => item.code === key);
  if (found) return found.cellClass;
  if (EXTRA_SYMBOL_CLASSES[key]) return EXTRA_SYMBOL_CLASSES[key].cellClass;
  return 'text-slate-700 dark:text-slate-200 font-semibold';
}
