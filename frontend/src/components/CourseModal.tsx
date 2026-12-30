import { useState, type FormEvent } from 'react';
import { X } from 'lucide-react';
import { api } from '../api';
import { useI18n } from '../i18n';
import type { CourseSummary } from '../types';

const COVER_COLORS = [
  '#c98a3a',
  '#1b5e85',
  '#1f7a5c',
  '#8c4a27',
  '#2d5b88',
  '#6c4f8f',
  '#a63f3f',
  '#2a6f7f',
];

interface Props {
  course?: CourseSummary | null;
  onClose: () => void;
  onSaved: (courseId?: number) => void;
}

export function CourseModal({ course, onClose, onSaved }: Props) {
  const { t } = useI18n();
  const [title, setTitle] = useState(course?.title ?? '');
  const [description, setDescription] = useState(course?.description ?? '');
  const [category, setCategory] = useState(course?.category ?? 'Développement');
  const [level, setLevel] = useState(course?.level ?? 'Intermédiaire');
  const [coverColor, setCoverColor] = useState(course?.cover_color ?? COVER_COLORS[0]);
  const [isPrivate, setIsPrivate] = useState(course?.is_private ?? false);
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError('');
    setSaving(true);
    try {
      const payload = {
        title,
        description,
        category,
        level,
        cover_color: coverColor,
        is_private: isPrivate,
      };
      if (course) {
        await api.updateCourse(course.id, payload);
        onSaved(course.id);
      } else {
        const res = await api.createCourse(payload);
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
          <h2>{course ? t('editCourseTitle') : t('newCourseTitle')}</h2>
          <button type="button" className="btn btn-ghost btn-icon" onClick={onClose} aria-label={t('close')}>
            <X size={18} />
          </button>
        </div>

        {error && <div className="alert-error">{error}</div>}

        <form onSubmit={handleSubmit}>
          <div className="form-group">
            <label htmlFor="course-title">{t('courseTitleLabel')}</label>
            <input
              id="course-title"
              className="form-control"
              type="text"
              placeholder={t('courseTitlePlaceholder')}
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              required
            />
          </div>

          <div className="form-group">
            <label htmlFor="course-desc">{t('descriptionLabel')}</label>
            <textarea
              id="course-desc"
              className="form-control"
              placeholder={t('courseDescPlaceholder')}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </div>

          <div className="form-row">
            <div className="form-group">
              <label htmlFor="course-cat">{t('categoryLabel')}</label>
              <input
                id="course-cat"
                className="form-control"
                type="text"
                placeholder={t('categoryPlaceholder')}
                value={category}
                onChange={(e) => setCategory(e.target.value)}
              />
            </div>

            <div className="form-group">
              <label htmlFor="course-level">{t('levelLabel')}</label>
              <select
                id="course-level"
                className="form-control"
                value={level}
                onChange={(e) => setLevel(e.target.value)}
              >
                <option value="Débutant">{t('levelBeginner')}</option>
                <option value="Intermédiaire">{t('levelIntermediate')}</option>
                <option value="Avancé">{t('levelAdvanced')}</option>
                <option value="Tous niveaux">{t('levelAll')}</option>
              </select>
            </div>
          </div>

          <div className="form-group">
            <label>{t('coverColorLabel')}</label>
            <div className="color-swatches">
              {COVER_COLORS.map((c) => (
                <button
                  key={c}
                  type="button"
                  className={`swatch ${coverColor === c ? 'active' : ''}`}
                  style={{ backgroundColor: c }}
                  onClick={() => setCoverColor(c)}
                  aria-label={c}
                />
              ))}
            </div>
          </div>

          <div className="form-group" style={{ marginTop: '0.5rem' }}>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={isPrivate}
                onChange={(e) => setIsPrivate(e.target.checked)}
              />
              <span>{t('coursePrivateCheckbox')}</span>
            </label>
          </div>

          <div className="modal-footer">
            <button type="button" className="btn btn-secondary" onClick={onClose}>
              {t('cancel')}
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              {saving ? t('saving') : course ? t('update') : t('createCourseBtn')}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
