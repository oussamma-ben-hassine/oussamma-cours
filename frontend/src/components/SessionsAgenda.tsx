import { useMemo, useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useI18n } from '../i18n';
import type { SessionItem } from '../types';

interface Props {
  sessions: SessionItem[];
  onSelectSession: (sessionId: number) => void;
}

export function SessionsAgenda({ sessions, onSelectSession }: Props) {
  const { t, locale } = useI18n();
  const [cursor, setCursor] = useState<Date>(() => {
    if (sessions.length > 0) {
      const first = new Date(`${sessions[0].session_date}T12:00:00`);
      if (!Number.isNaN(first.getTime())) {
        return new Date(first.getFullYear(), first.getMonth(), 1);
      }
    }
    const now = new Date();
    return new Date(now.getFullYear(), now.getMonth(), 1);
  });

  const year = cursor.getFullYear();
  const month = cursor.getMonth();
  const todayIso = new Date().toISOString().slice(0, 10);

  const monthTitle = useMemo(
    () =>
      cursor.toLocaleDateString(locale, {
        month: 'long',
        year: 'numeric',
      }),
    [cursor, locale],
  );

  // Localized weekday labels starting on Monday
  const weekdays = useMemo(() => {
    const base = new Date(2024, 0, 1); // Monday Jan 1, 2024
    return Array.from({ length: 7 }, (_, i) => {
      const d = new Date(base);
      d.setDate(base.getDate() + i);
      return d.toLocaleDateString(locale, { weekday: 'short' });
    });
  }, [locale]);

  const byDate = useMemo(() => {
    const map = new Map<string, SessionItem[]>();
    for (const s of sessions) {
      const key = s.session_date.slice(0, 10);
      const list = map.get(key) ?? [];
      list.push(s);
      map.set(key, list);
    }
    return map;
  }, [sessions]);

  const cells = useMemo(() => {
    const firstOfMonth = new Date(year, month, 1);
    // Convert Sunday=0..Saturday=6 into Monday=0..Sunday=6
    const startOffset = (firstOfMonth.getDay() + 6) % 7;
    const gridStart = new Date(year, month, 1 - startOffset);
    return Array.from({ length: 42 }, (_, i) => {
      const d = new Date(gridStart);
      d.setDate(gridStart.getDate() + i);
      const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
      return {
        date: d,
        iso,
        inMonth: d.getMonth() === month,
        isToday: iso === todayIso,
        items: byDate.get(iso) ?? [],
      };
    });
  }, [year, month, todayIso, byDate]);

  return (
    <div>
      <div className="agenda-header">
        <div className="agenda-title">{monthTitle}</div>
        <div style={{ display: 'flex', alignItems: 'center', gap: '0.4rem' }}>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={() => {
              const now = new Date();
              setCursor(new Date(now.getFullYear(), now.getMonth(), 1));
            }}
          >
            {t('today')}
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-icon"
            onClick={() => setCursor(new Date(year, month - 1, 1))}
            title={t('prevMonth')}
            aria-label={t('prevMonth')}
          >
            <ChevronLeft size={16} />
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-icon"
            onClick={() => setCursor(new Date(year, month + 1, 1))}
            title={t('nextMonth')}
            aria-label={t('nextMonth')}
          >
            <ChevronRight size={16} />
          </button>
        </div>
      </div>

      <div className="agenda-grid">
        {weekdays.map((wd) => (
          <div key={wd} className="agenda-weekday">
            {wd}
          </div>
        ))}
        {cells.map((cell) => (
          <div
            key={cell.iso}
            className={`agenda-cell ${cell.inMonth ? '' : 'outside'} ${cell.isToday ? 'today' : ''}`}
          >
            <span className="agenda-day-num">{cell.date.getDate()}</span>
            {cell.items.map((s) => (
              <button
                key={s.id}
                type="button"
                className="agenda-event"
                title={s.title}
                onClick={() => onSelectSession(s.id)}
              >
                {s.title}
              </button>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
