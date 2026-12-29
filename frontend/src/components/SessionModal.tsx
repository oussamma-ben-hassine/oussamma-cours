import { useState, type FormEvent } from 'react';
import { X } from 'lucide-react';
import { api } from '../api';
import type { SessionItem } from '../types';

interface Props {
  courseId: number;
  session?: SessionItem | null;
  onClose: () => void;
  onSaved: (sessionId?: number) => void;
}

export function SessionModal({ courseId, session, onClose, onSaved }: Props) {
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
      setError(err instanceof Error ? err.message : 'Erreur lors de la sauvegarde.');
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>{session ? 'Modifier la séance' : 'Nouvelle séance'}</h2>
          <button type="button" className="btn btn-ghost btn-icon" onClick={onClose} aria-label="Fermer">
            <X size={18} />
          </button>
        </div>

        {error && <div className="alert-error">{error}</div>}

        <form onSubmit={handleSubmit}>
          <div className="form-group">
            <label htmlFor="session-title">Titre de la séance *</label>
            <input
              id="session-title"
              className="form-control"
              type="text"
              placeholder="Ex. Séance 3 — API REST & Sécurité"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              required
            />
          </div>

          <div className="form-row">
            <div className="form-group">
              <label htmlFor="session-date">Date de la séance *</label>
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
              <label htmlFor="session-duration">Durée (minutes)</label>
              <input
                id="session-duration"
                className="form-control mono"
                type="number"
                min={1}
                placeholder="Ex. 90"
                value={duration}
                onChange={(e) => setDuration(e.target.value)}
              />
            </div>
          </div>

          <div className="form-group">
            <label htmlFor="session-summary">Résumé / Objectifs</label>
            <textarea
              id="session-summary"
              className="form-control"
              placeholder="Sujets abordés durant cette séance..."
              value={summary}
              onChange={(e) => setSummary(e.target.value)}
            />
          </div>

          <div className="modal-footer">
            <button type="button" className="btn btn-secondary" onClick={onClose}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              {saving ? 'Enregistrement...' : session ? 'Mettre à jour' : 'Ajouter la séance'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
