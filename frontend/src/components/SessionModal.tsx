import { useState, type FormEvent } from 'react';
import { X } from 'lucide-react';
import { api } from '../api';
import { useI18n } from '../i18n';
import type { SessionItem } from '../types';

interface Props {
  courseId: number;
  session?: SessionItem | null;
  onClose: () => void;
  onSaved: (sessionId?: number) => void;
}

export function SessionModal({ courseId, session, onClose, onSaved }: Props) {
  const { t } = useI18n();
  const today = new Date().toISOString().slice(0, 10);
  const [title, setTitle] = useState(session?.title ?? '');
  const [sessionDate, setSessionDate] = useState(session?.session_date ?? today);
  const [duration, setDuration] = useState(
    session?.duration_minutes ? String(session.duration_minutes) : '',
  );
  const [summary, setSummary] = useState(session?.summary ?? '');
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError('');
    setSaving(true);
    try {
      const payload = {
        title,
        session_date: sessionDate,
        summary,
        duration_minutes: duration.trim() ? Number(duration) : null,
      };
      if (session) {
        await api.updateSession(session.id, payload);
        onSaved(session.id);
      } else {
        const res = await api.createSession(courseId, payload);
        onSaved(res.id);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>{session ? t('editSessionTitle') : t('newSessionTitle')}</h2>
          <button type="button" className="btn btn-ghost btn-icon" onClick={onClose} aria-label={t('close')}>
            <X size={18} />
          </button>
        </div>

        {error && <div className="alert-error">{error}</div>}

        <form onSubmit={handleSubmit}>
          <div className="form-group">
            <label htmlFor="session-title">{t('sessionTitleLabel')}</label>
            <input
              id="session-title"
              className="form-control"
              type="text"
              placeholder={t('sessionTitlePlaceholder')}
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              required
            />
          </div>

          <div className="form-row">
            <div className="form-group">
              <label htmlFor="session-date">{t('sessionDateLabel')}</label>
              <input
                id="session-date"
                className="form-control mono"
                type="date"
                value={sessionDate}
                onChange={(e) => setSessionDate(e.target.value)}
                required
              />
            </div>

            <div className="form-group">
              <label htmlFor="session-duration">{t('sessionDurationLabel')}</label>
              <input
                id="session-duration"
                className="form-control mono"
                type="number"
                min={1}
                placeholder={t('sessionDurationPlaceholder')}
                value={duration}
                onChange={(e) => setDuration(e.target.value)}
              />
            </div>
          </div>

          <div className="form-group">
            <label htmlFor="session-summary">{t('sessionSummaryLabel')}</label>
            <textarea
              id="session-summary"
              className="form-control"
              placeholder={t('sessionSummaryPlaceholder')}
              value={summary}
              onChange={(e) => setSummary(e.target.value)}
            />
          </div>

          <div className="modal-footer">
            <button type="button" className="btn btn-secondary" onClick={onClose}>
              {t('cancel')}
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              {saving ? t('saving') : session ? t('update') : t('addSession')}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
