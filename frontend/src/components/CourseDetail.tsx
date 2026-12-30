import { useCallback, useEffect, useState } from 'react';
import {
  ArrowLeft,
  ArrowUpDown,
  Calendar,
  CalendarDays,
  Clock,
  Edit3,
  FileText,
  Film,
  Globe,
  List,
  Lock,
  Plus,
  StickyNote,
  Trash2,
} from 'lucide-react';
import { api, formatDateFr } from '../api';
import { useI18n } from '../i18n';
import type { CourseSummary, SessionItem, User } from '../types';
import { CourseModal } from './CourseModal';
import { SessionModal } from './SessionModal';
import { SessionsAgenda } from './SessionsAgenda';

interface Props {
  courseId: number;
  currentUser: User;
  onBack: () => void;
  onDeleted: () => void;
  onOpenSession: (sessionId: number) => void;
}

export function CourseDetail({
  courseId,
  currentUser,
  onBack,
  onDeleted,
  onOpenSession,
}: Props) {
  const { t, locale } = useI18n();
  const [course, setCourse] = useState<CourseSummary | null>(null);
  const [sessions, setSessions] = useState<SessionItem[]>([]);
  const [sortAsc, setSortAsc] = useState(true);
  const [displayMode, setDisplayMode] = useState<'list' | 'agenda'>('list');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');

  const [showEditCourse, setShowEditCourse] = useState(false);
  const [sessionModal, setSessionModal] = useState<{ open: boolean; editing: SessionItem | null }>({
    open: false,
    editing: null,
  });

  const isSuperAdmin = currentUser.role === 'super-admin';

  const loadCourse = useCallback(async () => {
    try {
      setError('');
      const res = await api.getCourse(courseId);
      setCourse(res.course);
      setSessions(res.sessions);
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setLoading(false);
    }
  }, [courseId, t]);

  useEffect(() => {
    loadCourse();
  }, [loadCourse]);

  const sortedSessions = [...sessions].sort((a, b) => {
    const cmp = a.session_date.localeCompare(b.session_date) || a.id - b.id;
    return sortAsc ? cmp : -cmp;
  });

  const canManageCourse =
    !!course && (course.author_id === currentUser.id || isSuperAdmin);

  async function handleToggleCoursePrivacy() {
    if (!course) return;
    try {
      await api.toggleCoursePrivacy(course.id, !course.is_private);
      await loadCourse();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('updateFailed'));
    }
  }

  async function handleDeleteCourse() {
    if (!course || !window.confirm(t('confirmDeleteCourse', { title: course.title }))) {
      return;
    }
    try {
      await api.deleteCourse(course.id);
      onDeleted();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('deleteFailed'));
    }
  }

  if (loading) {
    return <div className="empty-state">{t('loadingCourse')}</div>;
  }

  if (!course) {
    return (
      <div className="empty-state">
        <h3>{error || t('courseNotFound')}</h3>
        <button type="button" className="btn btn-secondary" onClick={onBack}>
          <ArrowLeft size={16} /> {t('backToCourses')}
        </button>
      </div>
    );
  }

  return (
    <div>
      <button
        type="button"
        className="btn btn-ghost btn-sm"
        onClick={onBack}
        style={{ marginBottom: '0.85rem' }}
      >
        <ArrowLeft size={16} /> {t('allCoursesBack')}
      </button>

      {error && <div className="alert-error">{error}</div>}

      {/* Course Hero */}
      <div className="detail-hero" style={{ borderTop: `4px solid ${course.cover_color}` }}>
        <div className="detail-hero-top">
          <div style={{ flex: '1 1 320px' }}>
            <div className="detail-meta-row">
              <span className="tag">{course.category}</span>
              <span className="tag tag-neutral">{course.level}</span>
              {course.is_private ? (
                <span className="tag tag-private">
                  <Lock size={11} /> {t('privateLabel')}
                </span>
              ) : (
                <span className="tag tag-success">
                  <Globe size={11} /> {t('publicLabel')}
                </span>
              )}
              <span style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                {t('by')} <strong>{course.author_name}</strong>
              </span>
            </div>
            <h1 style={{ fontSize: 'clamp(1.45rem, 2.5vw, 1.95rem)', marginBottom: '0.45rem' }}>
              {course.title}
            </h1>
            {course.description && (
              <p style={{ color: 'var(--text-secondary)', maxWidth: 780, fontSize: '0.94rem' }}>
                {course.description}
              </p>
            )}
            <div
              style={{
                display: 'flex',
                gap: '1.1rem',
                flexWrap: 'wrap',
                marginTop: '1rem',
                fontSize: '0.82rem',
                color: 'var(--text-muted)',
              }}
            >
              <span className="stat-item">
                <Calendar size={14} /> {course.session_count}{' '}
                {course.session_count > 1 ? t('sessionPlural') : t('sessionSingular')}
              </span>
              <span className="stat-item">
                <Film size={14} /> {course.video_count}{' '}
                {course.video_count > 1 ? t('videoPlural') : t('videoSingular')}
              </span>
              <span className="stat-item">
                <FileText size={14} /> {course.document_count}{' '}
                {course.document_count > 1 ? t('docPlural') : t('docSingular')}
              </span>
              <span className="stat-item">
                <StickyNote size={14} /> {course.note_count}{' '}
                {course.note_count > 1 ? t('notePlural') : t('noteSingular')}
              </span>
            </div>
          </div>

          <div style={{ display: 'flex', gap: '0.5rem', flexWrap: 'wrap' }}>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={() => setSessionModal({ open: true, editing: null })}
            >
              <Plus size={16} /> {t('newSession')}
            </button>
            {canManageCourse && (
              <>
                <button
                  type="button"
                  className={`btn btn-sm ${course.is_private ? 'btn-danger' : 'btn-secondary'}`}
                  onClick={handleToggleCoursePrivacy}
                  title={t('privacyToggleTitle')}
                >
                  {course.is_private ? (
                    <>
                      <Lock size={14} /> {t('privateLabel')}
                    </>
                  ) : (
                    <>
                      <Globe size={14} /> {t('publicLabel')}
                    </>
                  )}
                </button>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setShowEditCourse(true)}
                >
                  <Edit3 size={15} /> {t('edit')}
                </button>
                <button
                  type="button"
                  className="btn btn-danger btn-sm"
                  onClick={handleDeleteCourse}
                  aria-label={t('delete')}
                >
                  <Trash2 size={15} />
                </button>
              </>
            )}
          </div>
        </div>
      </div>

      {/* Dedicated Sessions Page (List / Agenda Toggle) */}
      <section className="panel">
        <div className="panel-header" style={{ flexWrap: 'wrap', gap: '0.75rem' }}>
          <h2>
            {t('sessionsByDate')} ({sessions.length})
          </h2>

          <div style={{ display: 'flex', alignItems: 'center', gap: '0.55rem', flexWrap: 'wrap' }}>
            <div className="view-toggle">
              <button
                type="button"
                className={`btn btn-sm ${displayMode === 'list' ? 'btn-primary' : 'btn-ghost'}`}
                onClick={() => setDisplayMode('list')}
              >
                <List size={14} /> {t('viewList')}
              </button>
              <button
                type="button"
                className={`btn btn-sm ${displayMode === 'agenda' ? 'btn-primary' : 'btn-ghost'}`}
                onClick={() => setDisplayMode('agenda')}
              >
                <CalendarDays size={14} /> {t('viewAgenda')}
              </button>
            </div>

            {displayMode === 'list' && (
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => setSortAsc((v) => !v)}
                title={t('sortTooltip')}
              >
                <ArrowUpDown size={14} /> {sortAsc ? t('sortOldest') : t('sortNewest')}
              </button>
            )}
          </div>
        </div>

        {sessions.length === 0 ? (
          <div className="empty-state">
            <Calendar size={34} />
            <p style={{ fontSize: '0.9rem' }}>{t('noSessions')}</p>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={() => setSessionModal({ open: true, editing: null })}
            >
              <Plus size={15} /> {t('addFirstSession')}
            </button>
          </div>
        ) : displayMode === 'agenda' ? (
          <SessionsAgenda sessions={sortedSessions} onSelectSession={onOpenSession} />
        ) : (
          <div className="sessions-grid">
            {sortedSessions.map((s) => (
              <button
                key={s.id}
                type="button"
                className="session-card"
                onClick={() => onOpenSession(s.id)}
              >
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    width: '100%',
                    gap: '0.5rem',
                  }}
                >
                  <span className="session-date">
                    <Calendar size={12} /> {formatDateFr(s.session_date, locale)}
                  </span>
                  {s.duration_minutes ? (
                    <span className="tag tag-neutral mono" style={{ fontSize: '0.72rem' }}>
                      <Clock size={11} /> {s.duration_minutes} {t('minUnit')}
                    </span>
                  ) : null}
                </div>
                <div className="session-item-title" style={{ fontSize: '1.02rem' }}>
                  {s.title}
                </div>
                {s.summary && (
                  <p className="course-desc" style={{ fontSize: '0.84rem' }}>
                    {s.summary}
                  </p>
                )}
                <div
                  className="session-item-counts"
                  style={{
                    marginTop: 'auto',
                    paddingTop: '0.5rem',
                    borderTop: '1px solid var(--border-subtle)',
                    width: '100%',
                  }}
                >
                  <span className="stat-item">
                    <Film size={12} /> {s.video_count}
                  </span>
                  <span className="stat-item">
                    <FileText size={12} /> {s.document_count}
                  </span>
                  <span className="stat-item">
                    <StickyNote size={12} /> {s.note_count}
                  </span>
                  <span style={{ marginInlineStart: 'auto', color: 'var(--accent)', fontWeight: 600 }}>
                    {t('openSession')} →
                  </span>
                </div>
              </button>
            ))}
          </div>
        )}
      </section>

      {showEditCourse && (
        <CourseModal
          course={course}
          onClose={() => setShowEditCourse(false)}
          onSaved={() => {
            setShowEditCourse(false);
            loadCourse();
          }}
        />
      )}

      {sessionModal.open && (
        <SessionModal
          courseId={course.id}
          session={sessionModal.editing}
          onClose={() => setSessionModal({ open: false, editing: null })}
          onSaved={(sid) => {
            setSessionModal({ open: false, editing: null });
            if (sid) {
              onOpenSession(sid);
            } else {
              loadCourse();
            }
          }}
        />
      )}
    </div>
  );
}
