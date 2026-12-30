import { useCallback, useEffect, useState } from 'react';
import {
  BookOpen,
  Calendar,
  FileText,
  Film,
  GraduationCap,
  Lock,
  LogOut,
  Plus,
  Search,
  Shield,
  StickyNote,
} from 'lucide-react';
import { api, formatDateFr, getToken, setToken } from './api';
import { AdminPanel } from './components/AdminPanel';
import { AuthView } from './components/AuthView';
import { CourseDetail } from './components/CourseDetail';
import { CourseModal } from './components/CourseModal';
import { SessionPage } from './components/SessionPage';
import { LanguageSelect, useI18n } from './i18n';
import type { CourseSummary, User } from './types';

const THEMES = [
  { id: 'obsidian-brass', label: 'Obsidian Brass' },
  { id: 'mediterranean-day', label: 'Mediterranean Day' },
  { id: 'terminal-emerald', label: 'Terminal Emerald' },
  { id: 'sand-espresso', label: 'Sand Espresso' },
  { id: 'wavex-dark', label: 'WaveX Dark' },
  { id: 'wavex-light', label: 'WaveX Light' },
];

export default function App() {
  const { t, locale } = useI18n();
  const [theme, setTheme] = useState<string>(
    () => localStorage.getItem('oussamma_cours_theme') || 'obsidian-brass',
  );
  const [allowRegistration, setAllowRegistration] = useState(true);
  const [localAuthEnabled, setLocalAuthEnabled] = useState(true);
  const [ssoEnabled, setSsoEnabled] = useState(false);
  const [ssoError, setSsoError] = useState('');
  const [maxUploadMb, setMaxUploadMb] = useState(1024);

  const [user, setUser] = useState<User | null>(null);
  const [bootLoading, setBootLoading] = useState(true);

  const [courses, setCourses] = useState<CourseSummary[]>([]);
  const [categories, setCategories] = useState<string[]>([]);
  const [search, setSearch] = useState('');
  const [selectedCategory, setSelectedCategory] = useState('Toutes');
  const [loadingCourses, setLoadingCourses] = useState(false);

  const [view, setView] = useState<'catalog' | 'course' | 'session' | 'admin'>('catalog');
  const [activeCourseId, setActiveCourseId] = useState<number | null>(null);
  const [activeSessionId, setActiveSessionId] = useState<number | null>(null);
  const [showCreateCourse, setShowCreateCourse] = useState(false);

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
  }, [theme]);

  useEffect(() => {
    (async () => {
      const params = new URLSearchParams(window.location.search);
      const ssoToken = params.get('sso_token');
      const ssoErr = params.get('sso_error');
      const adminTab = params.get('admin_tab');
      if (ssoToken) {
        setToken(ssoToken);
        params.delete('sso_token');
        const nextQs = params.toString();
        window.history.replaceState({}, '', `${window.location.pathname}${nextQs ? `?${nextQs}` : ''}`);
      } else if (ssoErr) {
        setSsoError(`SSO (${ssoErr})`);
        params.delete('sso_error');
        const nextQs = params.toString();
        window.history.replaceState({}, '', `${window.location.pathname}${nextQs ? `?${nextQs}` : ''}`);
      }

      try {
        const boot = await api.bootstrap();
        setAllowRegistration(boot.allow_registration);
        setLocalAuthEnabled(boot.local_auth_enabled !== false);
        setSsoEnabled(!!boot.sso_enabled);
        setMaxUploadMb(boot.max_upload_mb);
        if (!localStorage.getItem('oussamma_cours_theme') && boot.design?.theme) {
          setTheme(boot.design.theme);
        }
      } catch {
        // Fallback to local theme
      }

      if (getToken()) {
        try {
          const me = await api.me();
          setUser(me.user);
          if (adminTab === 'settings' && me.user.role === 'super-admin') {
            setView('admin');
          }
        } catch {
          setToken(null);
        }
      }
      setBootLoading(false);
    })();
  }, []);

  const loadCourses = useCallback(async () => {
    if (!user) return;
    setLoadingCourses(true);
    try {
      const res = await api.listCourses(search, selectedCategory);
      setCourses(res.courses);
      setCategories(res.categories);
    } catch {
      // ignore transient errors
    } finally {
      setLoadingCourses(false);
    }
  }, [user, search, selectedCategory]);

  useEffect(() => {
    if (user && view === 'catalog') {
      const timer = setTimeout(loadCourses, 150);
      return () => clearTimeout(timer);
    }
  }, [user, view, loadCourses]);

  function handleThemeChange(next: string) {
    setTheme(next);
    localStorage.setItem('oussamma_cours_theme', next);
  }

  function handleLogout() {
    setToken(null);
    setUser(null);
    setActiveCourseId(null);
    setView('catalog');
  }

  if (bootLoading) {
    return <div className="auth-page">{t('loadingApp')}</div>;
  }

  if (!user) {
    return (
      <AuthView
        allowRegistration={allowRegistration}
        localAuthEnabled={localAuthEnabled}
        ssoEnabled={ssoEnabled}
        ssoError={ssoError ? `${t('ssoErrorPrefix')} : ${ssoError}` : ''}
        onAuth={(u) => {
          setSsoError('');
          setUser(u);
          setActiveCourseId(null);
          setView('catalog');
        }}
      />
    );
  }

  const isSuperAdmin = user.role === 'super-admin';
  const canCreateCourse = user.role === 'admin' || isSuperAdmin;
  const roleLabel =
    user.role === 'super-admin'
      ? t('roleSuperAdmin')
      : user.role === 'admin'
        ? t('roleAdmin')
        : t('roleMember');

  return (
    <div>
      {/* Sticky Header */}
      <header className="topbar">
        <div className="topbar-inner">
          <button
            type="button"
            className="brand"
            onClick={() => {
              setActiveCourseId(null);
              setView('catalog');
            }}
          >
            <div className="brand-mark">
              <GraduationCap size={20} />
            </div>
            <div>
              <span className="brand-title">{t('appName')}</span>
              <span className="brand-sub">{t('brandSub')}</span>
            </div>
          </button>

          <div className="topbar-actions">
            {isSuperAdmin && (
              <button
                type="button"
                className={`btn btn-sm ${view === 'admin' ? 'btn-primary' : 'btn-secondary'}`}
                onClick={() => setView(view === 'admin' ? 'catalog' : 'admin')}
              >
                <Shield size={15} /> {t('adminBtn')}
              </button>
            )}

            <LanguageSelect />

            <select
              className="theme-select"
              value={theme}
              onChange={(e) => handleThemeChange(e.target.value)}
              aria-label={t('chooseTheme')}
            >
              {THEMES.map((th) => (
                <option key={th.id} value={th.id}>
                  {th.label}
                </option>
              ))}
            </select>

            <div className="user-pill" title={`${t('colRole')} : ${roleLabel}`}>
              <span className="user-avatar">
                {user.display_name.slice(0, 1).toUpperCase()}
              </span>
              <span>{user.display_name}</span>
              <span
                className={`tag ${isSuperAdmin ? 'tag-private' : user.role === 'admin' ? 'tag-info' : 'tag-neutral'}`}
                style={{ padding: '0.1rem 0.45rem', fontSize: '0.68rem' }}
              >
                {roleLabel}
              </span>
            </div>

            <button
              type="button"
              className="btn btn-ghost btn-icon"
              onClick={handleLogout}
              title={t('logout')}
              aria-label={t('logout')}
            >
              <LogOut size={18} />
            </button>
          </div>
        </div>
      </header>

      {/* Main Content */}
      <main className="container">
        {view === 'admin' && isSuperAdmin ? (
          <AdminPanel
            currentUser={user}
            onBack={() => setView('catalog')}
            onOpenCourse={(cid) => {
              setActiveCourseId(cid);
              setActiveSessionId(null);
              setView('course');
            }}
          />
        ) : view === 'session' && activeCourseId !== null && activeSessionId !== null ? (
          <SessionPage
            courseId={activeCourseId}
            sessionId={activeSessionId}
            currentUser={user}
            maxUploadMb={maxUploadMb}
            onBackToSessions={() => {
              setActiveSessionId(null);
              setView('course');
            }}
            onDeleted={() => {
              setActiveSessionId(null);
              setView('course');
            }}
          />
        ) : view === 'course' && activeCourseId !== null ? (
          <CourseDetail
            courseId={activeCourseId}
            currentUser={user}
            onBack={() => {
              setActiveCourseId(null);
              setActiveSessionId(null);
              setView('catalog');
            }}
            onDeleted={() => {
              setActiveCourseId(null);
              setActiveSessionId(null);
              setView('catalog');
              loadCourses();
            }}
            onOpenSession={(sid) => {
              setActiveSessionId(sid);
              setView('session');
            }}
          />
        ) : (
          <>
            <div className="page-header">
              <div>
                <h1>{t('catalogTitle')}</h1>
                <p>{t('catalogDesc')}</p>
              </div>
              {canCreateCourse && (
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => setShowCreateCourse(true)}
                >
                  <Plus size={18} /> {t('newCourse')}
                </button>
              )}
            </div>

            <div className="toolbar">
              <div className="search-box">
                <Search size={17} />
                <input
                  id="search-courses"
                  type="text"
                  placeholder={t('searchCoursesPlaceholder')}
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </div>

              <div className="filter-pills">
                {['Toutes', ...categories].map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    className={`pill-btn ${selectedCategory === cat ? 'active' : ''}`}
                    onClick={() => setSelectedCategory(cat)}
                  >
                    {cat === 'Toutes' ? t('allCategories') : cat}
                  </button>
                ))}
              </div>
            </div>

            {loadingCourses && courses.length === 0 ? (
              <div className="empty-state">{t('loadingCourses')}</div>
            ) : courses.length === 0 ? (
              <div className="panel empty-state">
                <BookOpen size={38} />
                <h3>{t('noCoursesFound')}</h3>
                <p style={{ maxWidth: 420, fontSize: '0.9rem' }}>
                  {search || selectedCategory !== 'Toutes'
                    ? t('noCoursesSearchHint')
                    : canCreateCourse
                      ? t('noCoursesAdminHint')
                      : t('noCoursesMemberHint')}
                </p>
                {canCreateCourse && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() => setShowCreateCourse(true)}
                  >
                    <Plus size={16} /> {t('createCourseBtn')}
                  </button>
                )}
              </div>
            ) : (
              <div className="course-grid">
                {courses.map((c) => (
                  <article
                    key={c.id}
                    className="course-card"
                    onClick={() => {
                      setActiveCourseId(c.id);
                      setView('course');
                    }}
                  >
                    <div
                      className="course-cover"
                      style={{ backgroundColor: c.cover_color || '#c98a3a' }}
                    >
                      <span className="badge-glass">{c.category}</span>
                      <div style={{ display: 'flex', gap: '0.35rem', alignItems: 'center' }}>
                        {c.is_private && (
                          <span className="badge-glass" style={{ background: 'rgba(220,38,38,0.82)' }}>
                            <Lock size={11} /> {t('privateLabel')}
                          </span>
                        )}
                        <span className="badge-glass">{c.level}</span>
                      </div>
                    </div>

                    <div className="course-body">
                      <h3>{c.title}</h3>
                      <p className="course-desc">
                        {c.description || t('noDescription')}
                      </p>

                      <div className="course-stats">
                        <span className="stat-item">
                          <Calendar size={13} /> {c.session_count}{' '}
                          {c.session_count > 1 ? t('sessionPlural') : t('sessionSingular')}
                        </span>
                        <span className="stat-item">
                          <Film size={13} /> {c.video_count}
                        </span>
                        <span className="stat-item">
                          <FileText size={13} /> {c.document_count}
                        </span>
                        <span className="stat-item">
                          <StickyNote size={13} /> {c.note_count}
                        </span>
                      </div>

                      <div className="course-footer">
                        <span>
                          {t('by')} {c.author_name}
                        </span>
                        {c.latest_session_date && (
                          <span className="mono">{formatDateFr(c.latest_session_date, locale)}</span>
                        )}
                      </div>
                    </div>
                  </article>
                ))}
              </div>
            )}
          </>
        )}
      </main>

      {showCreateCourse && (
        <CourseModal
          onClose={() => setShowCreateCourse(false)}
          onSaved={(newId) => {
            setShowCreateCourse(false);
            if (newId) {
              setActiveCourseId(newId);
              setView('course');
            } else {
              loadCourses();
            }
          }}
        />
      )}
    </div>
  );
}
