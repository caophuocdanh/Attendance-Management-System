import React, { createContext, useContext, useEffect, useState } from 'react';

export type ThemeMode = 'light' | 'dark';
export type ThemeColor = 'blue' | 'red' | 'green' | 'purple' | 'orange';

export const THEME_COLORS: { id: ThemeColor; label: string; hex: string }[] = [
  { id: 'blue', label: 'Xanh dương', hex: '#2563eb' },
  { id: 'red', label: 'Đỏ', hex: '#dc2626' },
  { id: 'green', label: 'Xanh lá', hex: '#16a34a' },
  { id: 'purple', label: 'Tím', hex: '#7c3aed' },
  { id: 'orange', label: 'Cam', hex: '#ea580c' },
];

interface ThemeContextValue {
  mode: ThemeMode;
  color: ThemeColor;
  toggleMode: () => void;
  setMode: (mode: ThemeMode) => void;
  setColor: (color: ThemeColor) => void;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

export const ThemeProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [mode, setMode] = useState<ThemeMode>(() => {
    return (localStorage.getItem('cc_theme_mode') as ThemeMode) || 'light';
  });
  const [color, setColor] = useState<ThemeColor>(() => {
    return (localStorage.getItem('cc_theme_color') as ThemeColor) || 'blue';
  });

  useEffect(() => {
    const root = document.documentElement;
    if (mode === 'dark') {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
    localStorage.setItem('cc_theme_mode', mode);
  }, [mode]);

  useEffect(() => {
    document.documentElement.setAttribute('data-accent', color);
    localStorage.setItem('cc_theme_color', color);
  }, [color]);

  const toggleMode = () => setMode((prev) => (prev === 'light' ? 'dark' : 'light'));

  return (
    <ThemeContext.Provider value={{ mode, color, toggleMode, setMode, setColor }}>
      {children}
    </ThemeContext.Provider>
  );
};

export function useTheme() {
  const ctx = useContext(ThemeContext);
  if (!ctx) throw new Error('useTheme phải nằm trong ThemeProvider');
  return ctx;
}
