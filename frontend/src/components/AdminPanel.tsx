import { useCallback, useEffect, useState, type FormEvent } from 'react';
import {
  Activity,
  ArrowLeft,
  BookOpen,
  CheckCircle2,
  Cloud,
  ExternalLink,
  Globe,
  HardDrive,
  Lock,
  RefreshCw,
  Search,
  Settings,
  Shield,
  Trash2,
  Unlink,
  UserPlus,
  Users,
  X,
} from 'lucide-react';
import { adminGdriveStartUrl, api, formatDateFr, formatDateTimeFr } from '../api';
import { useI18n, type TranslationKey } from '../i18n';
import type {
  ActivityLogItem,
  AdminSettings,
  AdminUserSummary,
  CourseSummary,
  User,
} from '../types';

const ACTION_META: Record<string, { key: TranslationKey; cls: string }> = {
  login: { key: 'act_login', cls: 'tag-info' },
  login_sso: { key: 'act_login_sso', cls: 'tag-info' },
  register: { key: 'act_register', cls: 'tag-success' },
  create_user: { key: 'act_create_user', cls: 'tag-success' },
  view_course: { key: 'act_view_course', cls: 'tag-neutral' },
  view_session: { key: 'act_view_session', cls: 'tag-neutral' },
  view_material: { key: 'act_view_material', cls: 'tag-info' },
  download_material: { key: 'act_download_material', cls: 'tag-success' },
  download_note: { key: 'act_download_note', cls: 'tag-success' },
  upload_material: { key: 'act_upload_material', cls: '' },
  upload_note: { key: 'act_upload_note', cls: '' },
  create_note: { key: 'act_create_note', cls: '' },
  create_course: { key: 'act_create_course', cls: 'tag-success' },
  update_course: { key: 'act_update_course', cls: 'tag-neutral' },
  delete_course: { key: 'act_delete_course', cls: 'tag-private' },
  create_session: { key: 'act_create_session', cls: '' },
  delete_session: { key: 'act_delete_session', cls: 'tag-private' },
  delete_material: { key: 'act_delete_material', cls: 'tag-private' },
  delete_note: { key: 'act_delete_note', cls: 'tag-private' },
  toggle_privacy: { key: 'act_toggle_privacy', cls: 'tag-neutral' },
  update_user_role: { key: 'act_update_user_role', cls: 'tag-info' },
  delete_user: { key: 'act_delete_user', cls: 'tag-private' },
  update_settings: { key: 'act_update_settings', cls: 'tag-info' },
};

interface Props {
  currentUser: User;
  onBack: () => void;
  onOpenCourse: (courseId: number) => void;
}

export function AdminPanel({ currentUser, onBack, onOpenCourse }: Props) {
  const { t, locale } = useI18n();
  const [tab, setTab] = useState<'logs' | 'users' | 'courses' | 'settings'>(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get('admin_tab') === 'settings' ? 'settings' : 'logs';
  });
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [loading, setLoading] = useState(false);

  const [logs, setLogs] = useState<ActivityLogItem[]>([]);
  const [actionFilter, setActionFilter] = useState('all');
  const [logSearch, setLogSearch] = useState('');

  const [users, setUsers] = useState<AdminUserSummary[]>([]);
  const [courses, setCourses] = useState<CourseSummary[]>([]);

  // Create user modal state
  const [showCreateUser, setShowCreateUser] = useState(false);
  const [newUserName, setNewUserName] = useState('');
  const [newUserEmail, setNewUserEmail] = useState('');
  const [newUserPassword, setNewUserPassword] = useState('');
  const [newUserRole, setNewUserRole] = useState('member');
  const [creatingUser, setCreatingUser] = useState(false);

  const [settings, setSettings] = useState<AdminSettings | null>(null);
  const [storageMode, setStorageMode] = useState<'local' | 'gdrive'>('local');
  const [gdClientId, setGdClientId] = useState('');
  const [gdClientSecret, setGdClientSecret] = useState('');
  const [gdFolderId, setGdFolderId] = useState('');
  const [savingSettings, setSavingSettings] = useState(false);

  const loadLogs = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await api.adminLogs(actionFilter, logSearch, 300);
      setLogs(res.logs);
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setLoading(false);
    }
  }, [actionFilter, logSearch, t]);

  const loadUsers = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await api.adminUsers();
      setUsers(res.users);
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setLoading(false);
    }
  }, [t]);

  const loadCourses = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await api.adminCourses();
      setCourses(res.courses);
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setLoading(false);
    }
  }, [t]);

  const loadSettings = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await api.adminGetSettings();
      setSettings(res);
      setStorageMode(res.storage.mode === 'gdrive' ? 'gdrive' : 'local');
      setGdClientId(res.storage.gdrive.client_id || '');
      setGdFolderId(res.storage.gdrive.folder_id || '');
      setGdClientSecret('');
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const gd = params.get('gdrive');
    const gdErr = params.get('gdrive_error');
    if (gd === 'connected') {
      setNotice(t('gdriveConnectedNotice'));
      params.delete('gdrive');
      params.delete('admin_tab');
      const next = params.toString();
      window.history.replaceState({}, '', `${window.location.pathname}${next ? `?${next}` : ''}`);
    } else if (gdErr) {
      setError(`${t('gdriveErrorPrefix')} ${gdErr}`);
      params.delete('gdrive_error');
      params.delete('admin_tab');
      const next = params.toString();
      window.history.replaceState({}, '', `${window.location.pathname}${next ? `?${next}` : ''}`);
    }
  }, [t]);

  useEffect(() => {
    if (tab === 'logs') loadLogs();
    else if (tab === 'users') loadUsers();
    else if (tab === 'courses') loadCourses();
    else loadSettings();
  }, [tab, loadLogs, loadUsers, loadCourses, loadSettings]);

  async function handleRoleChange(u: AdminUserSummary, role: string) {
    try {
      await api.adminUpdateUserRole(u.id, role);
      await loadUsers();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('updateFailed'));
    }
  }

  async function handleDeleteUser(u: AdminUserSummary) {
    if (!window.confirm(t('confirmDeleteUser', { name: u.display_name, email: u.email }))) return;
    try {
      await api.adminDeleteUser(u.id);
      await loadUsers();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('deleteFailed'));
    }
  }

  async function handleToggleCoursePrivacy(c: CourseSummary) {
    try {
      await api.toggleCoursePrivacy(c.id, !c.is_private);
      await loadCourses();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('updateFailed'));
    }
  }

  async function handleDeleteCourse(c: CourseSummary) {
    if (!window.confirm(t('confirmDeleteCourse', { title: c.title }))) return;
    try {
      await api.deleteCourse(c.id);
      await loadCourses();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('deleteFailed'));
    }
  }

  async function handleToggleLocalAuth(nextEnabled: boolean) {
    setError('');
    setNotice('');
    setSavingSettings(true);
    try {
      await api.adminUpdateAuthSettings(nextEnabled);
      setNotice(nextEnabled ? t('localAuthEnabledNotice') : t('localAuthDisabledNotice'));
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('updateFailed'));
    } finally {
      setSavingSettings(false);
    }
  }

  async function handleSaveStorage(e: FormEvent) {
    e.preventDefault();
    setError('');
    setNotice('');
    setSavingSettings(true);
    try {
      await api.adminUpdateStorageSettings({
        mode: storageMode,
        client_id: gdClientId,
        client_secret: gdClientSecret || undefined,
        folder_id: gdFolderId,
      });
      setNotice(t('storageSavedNotice'));
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('saveError'));
    } finally {
      setSavingSettings(false);
    }
  }

  async function handleTestGdrive() {
    setError('');
    setNotice('');
    setSavingSettings(true);
    try {
      const res = await api.adminGdriveTest();
      setNotice(`${t('gdriveTestOk')} (${res.connected_email || 'OK'}, ${res.folder_id}).`);
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('gdriveTestFail'));
    } finally {
      setSavingSettings(false);
    }
  }

  async function handleDisconnectGdrive() {
    if (!window.confirm(t('confirmDisconnectGdrive'))) return;
    setError('');
    setNotice('');
    setSavingSettings(true);
    try {
      await api.adminGdriveDisconnect();
      setNotice(t('gdriveDisconnectedNotice'));
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('updateFailed'));
    } finally {
      setSavingSettings(false);
    }
  }

  return (
    <div>
      <button
        type="button"
        className="btn btn-ghost btn-sm"
        onClick={onBack}
        style={{ marginBottom: '0.85rem' }}
      >
        <ArrowLeft size={16} /> {t('backToCatalog')}
      </button>

      <div className="page-header" style={{ marginBottom: '1.25rem' }}>
        <div>
          <h1 style={{ display: 'flex', alignItems: 'center', gap: '0.55rem' }}>
            <Shield size={26} style={{ color: 'var(--accent)' }} />
            {t('adminTitle')}
          </h1>
          <p>{t('adminDesc')}</p>
        </div>
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          onClick={() =>
            tab === 'logs'
              ? loadLogs()
              : tab === 'users'
                ? loadUsers()
                : tab === 'courses'
                  ? loadCourses()
                  : loadSettings()
          }
          disabled={loading}
        >
          <RefreshCw size={15} /> {t('refresh')}
        </button>
      </div>

      {error && <div className="alert-error">{error}</div>}
      {notice && <div className="alert-success">{notice}</div>}

      <div className="panel">
        <div className="tabs">
          <button
            type="button"
            className={`tab-btn ${tab === 'logs' ? 'active' : ''}`}
            onClick={() => setTab('logs')}
          >
            <Activity size={16} /> {t('adminTabLogs')} ({logs.length})
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === 'users' ? 'active' : ''}`}
            onClick={() => setTab('users')}
          >
            <Users size={16} /> {t('adminTabUsers')} ({users.length})
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === 'courses' ? 'active' : ''}`}
            onClick={() => setTab('courses')}
          >
            <BookOpen size={16} /> {t('adminTabCourses')} ({courses.length})
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === 'settings' ? 'active' : ''}`}
            onClick={() => setTab('settings')}
          >
            <Settings size={16} /> {t('adminTabSettings')}
          </button>
        </div>

        {/* ================= LOGS TAB ================= */}
        {tab === 'logs' && (
          <div>
            <div className="toolbar" style={{ marginBottom: '1rem' }}>
              <div className="search-box">
                <Search size={16} />
                <input
                  type="text"
                  placeholder={t('filterLogsPlaceholder')}
                  value={logSearch}
                  onChange={(e) => setLogSearch(e.target.value)}
                />
              </div>

              <select
                className="theme-select"
                value={actionFilter}
                onChange={(e) => setActionFilter(e.target.value)}
                aria-label={t('allActions')}
              >
                <option value="all">{t('allActions')}</option>
                <option value="login_sso">{t('act_login_sso')}</option>
                <option value="login">{t('act_login')}</option>
                <option value="register">{t('act_register')}</option>
                <option value="view_course">{t('act_view_course')}</option>
                <option value="view_session">{t('act_view_session')}</option>
                <option value="view_material">{t('act_view_material')}</option>
                <option value="download_material">{t('act_download_material')}</option>
                <option value="download_note">{t('act_download_note')}</option>
                <option value="upload_material">{t('act_upload_material')}</option>
                <option value="upload_note">{t('act_upload_note')}</option>
                <option value="create_note">{t('act_create_note')}</option>
                <option value="create_course">{t('act_create_course')}</option>
                <option value="toggle_privacy">{t('act_toggle_privacy')}</option>
                <option value="update_user_role">{t('act_update_user_role')}</option>
                <option value="update_settings">{t('act_update_settings')}</option>
              </select>
            </div>

            <div className="table-wrap">
              <table className="admin-table">
                <thead>
                  <tr>
                    <th>{t('colDateTime')}</th>
                    <th>{t('colUser')}</th>
                    <th>{t('colAction')}</th>
                    <th>{t('colTarget')}</th>
                    <th>{t('colDetails')}</th>
                    <th>{t('colIp')}</th>
                  </tr>
                </thead>
                <tbody>
                  {logs.length === 0 ? (
                    <tr>
                      <td colSpan={6} style={{ textAlign: 'center', color: 'var(--text-muted)', padding: '2rem' }}>
                        {loading ? t('loading') : t('noLogs')}
                      </td>
                    </tr>
                  ) : (
                    logs.map((l) => {
                      const meta = ACTION_META[l.action];
                      const label = meta ? t(meta.key) : l.action;
                      const cls = meta ? meta.cls : 'tag-neutral';
                      return (
                        <tr key={l.id}>
                          <td className="mono" style={{ whiteSpace: 'nowrap', fontSize: '0.78rem' }}>
                            {formatDateTimeFr(l.created_at, locale)}
                          </td>
                          <td>
                            <div style={{ fontWeight: 600 }}>{l.user_name}</div>
                            <div style={{ fontSize: '0.74rem', color: 'var(--text-muted)' }}>
                              {l.user_email}
                            </div>
                          </td>
                          <td>
                            <span className={`tag ${cls}`} style={{ whiteSpace: 'nowrap' }}>
                              {label}
                            </span>
                          </td>
                          <td style={{ fontWeight: 500 }}>{l.target_title || '—'}</td>
                          <td style={{ color: 'var(--text-secondary)', fontSize: '0.8rem' }}>
                            {l.details || '—'}
                          </td>
                          <td className="mono" style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                            {l.ip_address || '—'}
                          </td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            </div>
          </div>
        )}

        {/* ================= USERS TAB ================= */}
        {tab === 'users' && (
          <div>
            <div style={{ display: 'flex', justifyContent: 'flex-end', marginBottom: '0.9rem' }}>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => {
                  setNewUserName('');
                  setNewUserEmail('');
                  setNewUserPassword('');
                  setNewUserRole('member');
                  setError('');
                  setShowCreateUser(true);
                }}
              >
                <UserPlus size={15} /> {t('createUserBtn')}
              </button>
            </div>
            <div className="table-wrap">
              <table className="admin-table">
                <thead>
                  <tr>
                    <th>{t('colUser')}</th>
                    <th>{t('colRole')}</th>
                    <th>{t('colCourses')}</th>
                    <th>{t('colUploads')}</th>
                    <th>{t('colNotes')}</th>
                    <th>{t('colLastLogin')}</th>
                    <th>{t('colActions')}</th>
                  </tr>
                </thead>
                <tbody>
                  {users.map((u) => (
                    <tr key={u.id}>
                      <td>
                        <div style={{ fontWeight: 600 }}>{u.display_name}</div>
                        <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                          {u.email}
                        </div>
                      </td>
                      <td>
                        <select
                          className="theme-select"
                          value={u.role}
                          onChange={(e) => handleRoleChange(u, e.target.value)}
                          aria-label={u.display_name}
                        >
                          <option value="member">{t('roleMember')}</option>
                          <option value="admin">{t('roleAdmin')}</option>
                          <option value="super-admin">{t('roleSuperAdmin')}</option>
                        </select>
                      </td>
                      <td className="mono">{u.course_count}</td>
                      <td className="mono">{u.material_count}</td>
                      <td className="mono">{u.note_count}</td>
                      <td className="mono" style={{ fontSize: '0.78rem', whiteSpace: 'nowrap' }}>
                        {u.last_login_at ? formatDateTimeFr(u.last_login_at, locale) : '—'}
                      </td>
                      <td>
                        {u.id !== currentUser.id && (
                          <button
                            type="button"
                            className="btn btn-danger btn-sm"
                            onClick={() => handleDeleteUser(u)}
                            title={t('delete')}
                          >
                            <Trash2 size={14} />
                          </button>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            {showCreateUser && (
              <div className="modal-backdrop" onClick={() => setShowCreateUser(false)}>
                <div className="modal" onClick={(e) => e.stopPropagation()}>
                  <div className="modal-header">
                    <h2>{t('createUserTitle')}</h2>
                    <button
                      type="button"
                      className="btn btn-ghost btn-icon"
                      onClick={() => setShowCreateUser(false)}
                      aria-label={t('close')}
                    >
                      <X size={18} />
                    </button>
                  </div>

                  <form
                    onSubmit={async (e) => {
                      e.preventDefault();
                      setCreatingUser(true);
                      setError('');
                      setNotice('');
                      try {
                        await api.adminCreateUser({
                          display_name: newUserName,
                          email: newUserEmail,
                          password: newUserPassword,
                          role: newUserRole,
                        });
                        setShowCreateUser(false);
                        setNotice(t('userCreatedNotice'));
                        await loadUsers();
                      } catch (err) {
                        setError(err instanceof Error ? err.message : t('saveError'));
                      } finally {
                        setCreatingUser(false);
                      }
                    }}
                  >
                    <div className="form-group">
                      <label htmlFor="admin-new-name">{t('fullName')}</label>
                      <input
                        id="admin-new-name"
                        className="form-control"
                        type="text"
                        placeholder={t('fullNamePlaceholder')}
                        value={newUserName}
                        onChange={(e) => setNewUserName(e.target.value)}
                        required
                      />
                    </div>
                    <div className="form-group">
                      <label htmlFor="admin-new-email">{t('email')}</label>
                      <input
                        id="admin-new-email"
                        className="form-control"
                        type="email"
                        dir="ltr"
                        placeholder={t('emailPlaceholder')}
                        value={newUserEmail}
                        onChange={(e) => setNewUserEmail(e.target.value)}
                        required
                      />
                    </div>
                    <div className="form-row">
                      <div className="form-group">
                        <label htmlFor="admin-new-pass">{t('password')}</label>
                        <input
                          id="admin-new-pass"
                          className="form-control"
                          type="password"
                          dir="ltr"
                          placeholder={t('passwordMinHint')}
                          value={newUserPassword}
                          onChange={(e) => setNewUserPassword(e.target.value)}
                          required
                          minLength={6}
                        />
                      </div>
                      <div className="form-group">
                        <label htmlFor="admin-new-role">{t('colRole')}</label>
                        <select
                          id="admin-new-role"
                          className="form-control"
                          value={newUserRole}
                          onChange={(e) => setNewUserRole(e.target.value)}
                        >
                          <option value="member">{t('roleMember')}</option>
                          <option value="admin">{t('roleAdmin')}</option>
                          <option value="super-admin">{t('roleSuperAdmin')}</option>
                        </select>
                      </div>
                    </div>
                    <div className="modal-footer">
                      <button
                        type="button"
                        className="btn btn-secondary"
                        onClick={() => setShowCreateUser(false)}
                      >
                        {t('cancel')}
                      </button>
                      <button type="submit" className="btn btn-primary" disabled={creatingUser}>
                        {creatingUser ? t('saving') : t('createUserBtn')}
                      </button>
                    </div>
                  </form>
                </div>
              </div>
            )}
          </div>
        )}

        {/* ================= COURSES TAB ================= */}
        {tab === 'courses' && (
          <div className="table-wrap">
            <table className="admin-table">
              <thead>
                <tr>
                  <th>{t('colCourses')}</th>
                  <th>{t('colAuthor')}</th>
                  <th>{t('colVisibility')}</th>
                  <th>{t('colSessions')}</th>
                  <th>{t('colVideosDocs')}</th>
                  <th>{t('colNotes')}</th>
                  <th>{t('colActions')}</th>
                </tr>
              </thead>
              <tbody>
                {courses.map((c) => (
                  <tr key={c.id}>
                    <td>
                      <div style={{ fontWeight: 600 }}>{c.title}</div>
                      <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                        {c.category} • {formatDateFr(c.updated_at, locale)}
                      </div>
                    </td>
                    <td>{c.author_name}</td>
                    <td>
                      <button
                        type="button"
                        className={`btn btn-sm ${c.is_private ? 'btn-danger' : 'btn-secondary'}`}
                        onClick={() => handleToggleCoursePrivacy(c)}
                      >
                        {c.is_private ? (
                          <>
                            <Lock size={13} /> {t('privateLabel')}
                          </>
                        ) : (
                          <>
                            <Globe size={13} /> {t('publicLabel')}
                          </>
                        )}
                      </button>
                    </td>
                    <td className="mono">{c.session_count}</td>
                    <td className="mono">
                      {c.video_count} / {c.document_count}
                    </td>
                    <td className="mono">{c.note_count}</td>
                    <td>
                      <div style={{ display: 'flex', gap: '0.4rem' }}>
                        <button
                          type="button"
                          className="btn btn-secondary btn-sm"
                          onClick={() => onOpenCourse(c.id)}
                          title={t('open')}
                        >
                          <ExternalLink size={14} />
                        </button>
                        <button
                          type="button"
                          className="btn btn-danger btn-sm"
                          onClick={() => handleDeleteCourse(c)}
                          title={t('delete')}
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {/* ================= SETTINGS & GOOGLE DRIVE TAB ================= */}
        {tab === 'settings' && settings && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: '1.5rem' }}>
            {/* Auth Section */}
            <div className="note-card">
              <div className="note-header">
                <div>
                  <h3 style={{ fontSize: '1.05rem', marginBottom: '0.25rem' }}>
                    {t('localAuthTitle')}
                  </h3>
                  <p style={{ fontSize: '0.85rem', color: 'var(--text-secondary)' }}>
                    {t('localAuthDesc')}
                  </p>
                </div>
                <button
                  type="button"
                  className={`btn btn-sm ${settings.auth.local_auth_enabled ? 'btn-danger' : 'btn-primary'}`}
                  disabled={savingSettings}
                  onClick={() => handleToggleLocalAuth(!settings.auth.local_auth_enabled)}
                >
                  {settings.auth.local_auth_enabled
                    ? t('disableLocalAuth')
                    : t('enableLocalAuth')}
                </button>
              </div>
              <div style={{ display: 'flex', gap: '0.6rem', flexWrap: 'wrap' }}>
                <span className={`tag ${settings.auth.local_auth_enabled ? 'tag-success' : 'tag-private'}`}>
                  {t('localAuthStatus')}{' '}
                  {settings.auth.local_auth_enabled ? t('enabled') : t('disabled')}
                </span>
                <span className={`tag ${settings.auth.sso_enabled ? 'tag-info' : 'tag-neutral'}`}>
                  {t('ssoStatus')}{' '}
                  {settings.auth.sso_enabled ? t('configured') : t('notConfigured')}
                </span>
              </div>
            </div>

            {/* Storage Section */}
            <form onSubmit={handleSaveStorage} className="note-card">
              <div className="note-header">
                <div>
                  <h3 style={{ fontSize: '1.05rem', marginBottom: '0.25rem' }}>
                    {t('storageTitle')}
                  </h3>
                  <p style={{ fontSize: '0.85rem', color: 'var(--text-secondary)' }}>
                    {t('storageDesc')}
                  </p>
                </div>
                {settings.storage.gdrive.connected && (
                  <span className="tag tag-success">
                    <CheckCircle2 size={13} /> {t('driveConnectedBadge')}
                  </span>
                )}
              </div>

              <div style={{ display: 'flex', gap: '0.65rem', flexWrap: 'wrap', marginBottom: '0.5rem' }}>
                <button
                  type="button"
                  className={`btn btn-sm ${storageMode === 'local' ? 'btn-primary' : 'btn-secondary'}`}
                  onClick={() => setStorageMode('local')}
                >
                  <HardDrive size={15} /> {t('storageLocalBtn')}
                </button>
                <button
                  type="button"
                  className={`btn btn-sm ${storageMode === 'gdrive' ? 'btn-primary' : 'btn-secondary'}`}
                  onClick={() => setStorageMode('gdrive')}
                >
                  <Cloud size={15} /> {t('storageGdriveBtn')}
                </button>
              </div>

              <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                <label>{t('gdriveRedirectUriLabel')}</label>
                <input
                  className="form-control mono"
                  type="text"
                  readOnly
                  dir="ltr"
                  value={settings.storage.gdrive.redirect_uri}
                  onFocus={(e) => e.target.select()}
                  style={{ fontSize: '0.82rem' }}
                />
              </div>

              <div className="form-row">
                <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                  <label htmlFor="gd-client-id">{t('gdriveClientIdLabel')}</label>
                  <input
                    id="gd-client-id"
                    className="form-control mono"
                    type="text"
                    dir="ltr"
                    placeholder="xxxx.apps.googleusercontent.com"
                    value={gdClientId}
                    onChange={(e) => setGdClientId(e.target.value)}
                  />
                </div>
                <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                  <label htmlFor="gd-client-secret">
                    {t('gdriveClientSecretLabel')}{' '}
                    {settings.storage.gdrive.has_client_secret && (
                      <span style={{ color: 'var(--success)', fontWeight: 500 }}>
                        {t('alreadySaved')}
                      </span>
                    )}
                  </label>
                  <input
                    id="gd-client-secret"
                    className="form-control mono"
                    type="password"
                    dir="ltr"
                    placeholder={
                      settings.storage.gdrive.has_client_secret
                        ? t('keepExisting')
                        : 'GOCSPX-...'
                    }
                    value={gdClientSecret}
                    onChange={(e) => setGdClientSecret(e.target.value)}
                  />
                </div>
              </div>

              <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                <label htmlFor="gd-folder-id">{t('gdriveFolderIdLabel')}</label>
                <input
                  id="gd-folder-id"
                  className="form-control mono"
                  type="text"
                  dir="ltr"
                  placeholder="1A2B3C4D5E..."
                  value={gdFolderId}
                  onChange={(e) => setGdFolderId(e.target.value)}
                />
              </div>

              {settings.storage.gdrive.connected && (
                <p style={{ fontSize: '0.82rem', color: 'var(--text-secondary)', marginBottom: '0.5rem' }}>
                  {t('connectedAccount')}{' '}
                  <strong>{settings.storage.gdrive.connected_email || 'Google Drive'}</strong>
                </p>
              )}

              <div style={{ display: 'flex', gap: '0.6rem', flexWrap: 'wrap', marginTop: '0.35rem' }}>
                <button type="submit" className="btn btn-primary btn-sm" disabled={savingSettings}>
                  {t('save')}
                </button>
                <a
                  href={adminGdriveStartUrl()}
                  className="btn btn-secondary btn-sm"
                  onClick={(e) => {
                    if (!gdClientId.trim()) {
                      e.preventDefault();
                      setError(t('gdriveNeedCreds'));
                    }
                  }}
                >
                  <Cloud size={15} /> {t('connectGdriveBtn')}
                </a>
                {settings.storage.gdrive.connected && (
                  <>
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={savingSettings}
                      onClick={handleTestGdrive}
                    >
                      {t('testConnectionBtn')}
                    </button>
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      disabled={savingSettings}
                      onClick={handleDisconnectGdrive}
                    >
                      <Unlink size={14} /> {t('disconnectBtn')}
                    </button>
                  </>
                )}
              </div>
            </form>
          </div>
        )}
      </div>
    </div>
  );
}
