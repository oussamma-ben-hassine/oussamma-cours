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
  Users,
} from 'lucide-react';
import { adminGdriveStartUrl, api, formatDateFr, formatDateTimeFr } from '../api';
import type {
  ActivityLogItem,
  AdminSettings,
  AdminUserSummary,
  CourseSummary,
  User,
} from '../types';

const ACTION_LABELS: Record<string, { label: string; cls: string }> = {
  login: { label: 'Connexion', cls: 'tag-info' },
  login_sso: { label: 'Connexion SSO', cls: 'tag-info' },
  register: { label: 'Inscription', cls: 'tag-success' },
  view_course: { label: 'Vu cours', cls: 'tag-neutral' },
  view_session: { label: 'Vu séance', cls: 'tag-neutral' },
  view_material: { label: 'Visionnage', cls: 'tag-info' },
  download_material: { label: 'Téléchargement', cls: 'tag-success' },
  download_note: { label: 'Téléch. note', cls: 'tag-success' },
  upload_material: { label: 'Upload fichier', cls: '' },
  upload_note: { label: 'Upload note', cls: '' },
  create_note: { label: 'Nouvelle note', cls: '' },
  create_course: { label: 'Création cours', cls: 'tag-success' },
  update_course: { label: 'Modif. cours', cls: 'tag-neutral' },
  delete_course: { label: 'Suppr. cours', cls: 'tag-private' },
  create_session: { label: 'Ajout séance', cls: '' },
  delete_session: { label: 'Suppr. séance', cls: 'tag-private' },
  delete_material: { label: 'Suppr. fichier', cls: 'tag-private' },
  delete_note: { label: 'Suppr. note', cls: 'tag-private' },
  toggle_privacy: { label: 'Visibilité', cls: 'tag-neutral' },
  update_user_role: { label: 'Changement rôle', cls: 'tag-info' },
  delete_user: { label: 'Suppr. compte', cls: 'tag-private' },
  update_settings: { label: 'Paramètres', cls: 'tag-info' },
};

interface Props {
  currentUser: User;
  onBack: () => void;
  onOpenCourse: (courseId: number) => void;
}

export function AdminPanel({ currentUser, onBack, onOpenCourse }: Props) {
  const [tab, setTab] = useState<'logs' | 'users' | 'courses' | 'settings'>(() => {
    const params = new URLSearchParams(window.location.search);
    return params.get('admin_tab') === 'settings' ? 'settings' : 'logs';
  });
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [loading, setLoading] = useState(false);

  // Logs
  const [logs, setLogs] = useState<ActivityLogItem[]>([]);
  const [actionFilter, setActionFilter] = useState('all');
  const [logSearch, setLogSearch] = useState('');

  // Users
  const [users, setUsers] = useState<AdminUserSummary[]>([]);

  // Courses
  const [courses, setCourses] = useState<CourseSummary[]>([]);

  // Settings (Auth & Google Drive)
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
      setError(err instanceof Error ? err.message : 'Erreur chargement du journal.');
    } finally {
      setLoading(false);
    }
  }, [actionFilter, logSearch]);

  const loadUsers = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await api.adminUsers();
      setUsers(res.users);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur chargement des utilisateurs.');
    } finally {
      setLoading(false);
    }
  }, []);

  const loadCourses = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await api.adminCourses();
      setCourses(res.courses);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur chargement des cours.');
    } finally {
      setLoading(false);
    }
  }, []);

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
      setError(err instanceof Error ? err.message : 'Erreur chargement des paramètres.');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const gd = params.get('gdrive');
    const gdErr = params.get('gdrive_error');
    if (gd === 'connected') {
      setNotice('Google Drive connecté et activé avec succès !');
      params.delete('gdrive');
      params.delete('admin_tab');
      const next = params.toString();
      window.history.replaceState({}, '', `${window.location.pathname}${next ? `?${next}` : ''}`);
    } else if (gdErr) {
      setError(`Erreur connexion Google Drive : ${gdErr}`);
      params.delete('gdrive_error');
      params.delete('admin_tab');
      const next = params.toString();
      window.history.replaceState({}, '', `${window.location.pathname}${next ? `?${next}` : ''}`);
    }
  }, []);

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
      setError(err instanceof Error ? err.message : 'Impossible de changer le rôle.');
    }
  }

  async function handleDeleteUser(u: AdminUserSummary) {
    if (!window.confirm(`Supprimer le compte de ${u.display_name} (${u.email}) ?`)) return;
    try {
      await api.adminDeleteUser(u.id);
      await loadUsers();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Suppression impossible.');
    }
  }

  async function handleToggleCoursePrivacy(c: CourseSummary) {
    try {
      await api.toggleCoursePrivacy(c.id, !c.is_private);
      await loadCourses();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Modification impossible.');
    }
  }

  async function handleDeleteCourse(c: CourseSummary) {
    if (!window.confirm(`Supprimer définitivement le cours « ${c.title} » ?`)) return;
    try {
      await api.deleteCourse(c.id);
      await loadCourses();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Suppression impossible.');
    }
  }

  async function handleToggleLocalAuth(nextEnabled: boolean) {
    setError('');
    setNotice('');
    setSavingSettings(true);
    try {
      await api.adminUpdateAuthSettings(nextEnabled);
      setNotice(
        nextEnabled
          ? 'Authentification locale (sans SSO) activée.'
          : 'Authentification locale désactivée : seul le SSO oussamma.tn est autorisé.',
      );
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Impossible de modifier ce paramètre.');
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
      setNotice('Paramètres de stockage enregistrés.');
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur enregistrement du stockage.');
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
      setNotice(`Connexion Google Drive OK (${res.connected_email || 'compte vérifié'}, dossier ${res.folder_id}).`);
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Test Google Drive échoué.');
    } finally {
      setSavingSettings(false);
    }
  }

  async function handleDisconnectGdrive() {
    if (!window.confirm('Déconnecter Google Drive et revenir au stockage local VPS ?')) return;
    setError('');
    setNotice('');
    setSavingSettings(true);
    try {
      await api.adminGdriveDisconnect();
      setNotice('Google Drive déconnecté. Les nouveaux uploads iront sur le VPS.');
      await loadSettings();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur déconnexion Google Drive.');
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
        <ArrowLeft size={16} /> Retour au catalogue
      </button>

      <div className="page-header" style={{ marginBottom: '1.25rem' }}>
        <div>
          <h1 style={{ display: 'flex', alignItems: 'center', gap: '0.55rem' }}>
            <Shield size={26} style={{ color: 'var(--accent)' }} />
            Administration Super-Admin
          </h1>
          <p>
            Journal d&apos;activité, gestion des utilisateurs, contrôle des cours, authentification
            sans SSO et stockage Google Drive.
          </p>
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
          <RefreshCw size={15} /> Actualiser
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
            <Activity size={16} /> Journal ({logs.length})
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === 'users' ? 'active' : ''}`}
            onClick={() => setTab('users')}
          >
            <Users size={16} /> Utilisateurs ({users.length})
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === 'courses' ? 'active' : ''}`}
            onClick={() => setTab('courses')}
          >
            <BookOpen size={16} /> Cours ({courses.length})
          </button>
          <button
            type="button"
            className={`tab-btn ${tab === 'settings' ? 'active' : ''}`}
            onClick={() => setTab('settings')}
          >
            <Settings size={16} /> Paramètres &amp; Drive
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
                  placeholder="Filtrer par nom, e-mail, fichier, cours..."
                  value={logSearch}
                  onChange={(e) => setLogSearch(e.target.value)}
                />
              </div>

              <select
                className="theme-select"
                value={actionFilter}
                onChange={(e) => setActionFilter(e.target.value)}
                aria-label="Filtrer par type d'action"
              >
                <option value="all">Toutes les actions</option>
                <option value="login_sso">Connexion SSO</option>
                <option value="login">Connexion locale</option>
                <option value="register">Inscription</option>
                <option value="view_course">Consultation cours</option>
                <option value="view_session">Consultation séance</option>
                <option value="view_material">Visionnage vidéo/doc</option>
                <option value="download_material">Téléchargement fichier</option>
                <option value="download_note">Téléchargement note</option>
                <option value="upload_material">Upload vidéo/doc</option>
                <option value="upload_note">Upload note</option>
                <option value="create_note">Création note</option>
                <option value="create_course">Création cours</option>
                <option value="toggle_privacy">Changement visibilité</option>
                <option value="update_user_role">Changement rôle</option>
                <option value="update_settings">Paramètres</option>
              </select>
            </div>

            <div className="table-wrap">
              <table className="admin-table">
                <thead>
                  <tr>
                    <th>Date &amp; heure</th>
                    <th>Utilisateur</th>
                    <th>Action</th>
                    <th>Cible</th>
                    <th>Détails</th>
                    <th>IP</th>
                  </tr>
                </thead>
                <tbody>
                  {logs.length === 0 ? (
                    <tr>
                      <td colSpan={6} style={{ textAlign: 'center', color: 'var(--text-muted)', padding: '2rem' }}>
                        {loading ? 'Chargement...' : 'Aucune activité enregistrée.'}
                      </td>
                    </tr>
                  ) : (
                    logs.map((l) => {
                      const meta = ACTION_LABELS[l.action] ?? {
                        label: l.action,
                        cls: 'tag-neutral',
                      };
                      return (
                        <tr key={l.id}>
                          <td className="mono" style={{ whiteSpace: 'nowrap', fontSize: '0.78rem' }}>
                            {formatDateTimeFr(l.created_at)}
                          </td>
                          <td>
                            <div style={{ fontWeight: 600 }}>{l.user_name}</div>
                            <div style={{ fontSize: '0.74rem', color: 'var(--text-muted)' }}>
                              {l.user_email}
                            </div>
                          </td>
                          <td>
                            <span className={`tag ${meta.cls}`} style={{ whiteSpace: 'nowrap' }}>
                              {meta.label}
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
          <div className="table-wrap">
            <table className="admin-table">
              <thead>
                <tr>
                  <th>Utilisateur</th>
                  <th>Rôle</th>
                  <th>Cours</th>
                  <th>Uploads</th>
                  <th>Notes</th>
                  <th>Dernière connexion</th>
                  <th>Actions</th>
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
                        aria-label={`Rôle de ${u.display_name}`}
                      >
                        <option value="member">Membre</option>
                        <option value="admin">Admin</option>
                        <option value="super-admin">Super-Admin</option>
                      </select>
                    </td>
                    <td className="mono">{u.course_count}</td>
                    <td className="mono">{u.material_count}</td>
                    <td className="mono">{u.note_count}</td>
                    <td className="mono" style={{ fontSize: '0.78rem', whiteSpace: 'nowrap' }}>
                      {u.last_login_at ? formatDateTimeFr(u.last_login_at) : '—'}
                    </td>
                    <td>
                      {u.id !== currentUser.id && (
                        <button
                          type="button"
                          className="btn btn-danger btn-sm"
                          onClick={() => handleDeleteUser(u)}
                          title="Supprimer ce compte"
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
        )}

        {/* ================= COURSES TAB ================= */}
        {tab === 'courses' && (
          <div className="table-wrap">
            <table className="admin-table">
              <thead>
                <tr>
                  <th>Cours</th>
                  <th>Auteur</th>
                  <th>Visibilité</th>
                  <th>Séances</th>
                  <th>Vidéos / Docs</th>
                  <th>Notes</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                {courses.map((c) => (
                  <tr key={c.id}>
                    <td>
                      <div style={{ fontWeight: 600 }}>{c.title}</div>
                      <div style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                        {c.category} • {formatDateFr(c.updated_at)}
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
                            <Lock size={13} /> Privé
                          </>
                        ) : (
                          <>
                            <Globe size={13} /> Public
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
                          title="Ouvrir"
                        >
                          <ExternalLink size={14} />
                        </button>
                        <button
                          type="button"
                          className="btn btn-danger btn-sm"
                          onClick={() => handleDeleteCourse(c)}
                          title="Supprimer"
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
                    Authentification sans SSO (compte local)
                  </h3>
                  <p style={{ fontSize: '0.85rem', color: 'var(--text-secondary)' }}>
                    Activez ou désactivez la connexion/inscription par e-mail et mot de passe.
                    Quand elle est désactivée, seul le SSO <strong>oussamma.tn</strong> est autorisé.
                  </p>
                </div>
                <button
                  type="button"
                  className={`btn btn-sm ${settings.auth.local_auth_enabled ? 'btn-danger' : 'btn-primary'}`}
                  disabled={savingSettings}
                  onClick={() => handleToggleLocalAuth(!settings.auth.local_auth_enabled)}
                >
                  {settings.auth.local_auth_enabled
                    ? 'Désactiver sans SSO'
                    : 'Activer sans SSO'}
                </button>
              </div>
              <div style={{ display: 'flex', gap: '0.6rem', flexWrap: 'wrap' }}>
                <span className={`tag ${settings.auth.local_auth_enabled ? 'tag-success' : 'tag-private'}`}>
                  Connexion locale : {settings.auth.local_auth_enabled ? 'Activée' : 'Désactivée'}
                </span>
                <span className={`tag ${settings.auth.sso_enabled ? 'tag-info' : 'tag-neutral'}`}>
                  SSO oussamma.tn : {settings.auth.sso_enabled ? 'Configuré' : 'Non configuré'}
                </span>
              </div>
            </div>

            {/* Storage Section */}
            <form onSubmit={handleSaveStorage} className="note-card">
              <div className="note-header">
                <div>
                  <h3 style={{ fontSize: '1.05rem', marginBottom: '0.25rem' }}>
                    Stockage des vidéos &amp; documents
                  </h3>
                  <p style={{ fontSize: '0.85rem', color: 'var(--text-secondary)' }}>
                    Choisissez où sont envoyés les nouveaux fichiers uploadés. Les anciens fichiers
                    restent toujours accessibles même si vous changez de mode.
                  </p>
                </div>
                {settings.storage.gdrive.connected && (
                  <span className="tag tag-success">
                    <CheckCircle2 size={13} /> Drive connecté
                  </span>
                )}
              </div>

              <div style={{ display: 'flex', gap: '0.65rem', flexWrap: 'wrap', marginBottom: '0.5rem' }}>
                <button
                  type="button"
                  className={`btn btn-sm ${storageMode === 'local' ? 'btn-primary' : 'btn-secondary'}`}
                  onClick={() => setStorageMode('local')}
                >
                  <HardDrive size={15} /> Stockage Local VPS
                </button>
                <button
                  type="button"
                  className={`btn btn-sm ${storageMode === 'gdrive' ? 'btn-primary' : 'btn-secondary'}`}
                  onClick={() => setStorageMode('gdrive')}
                >
                  <Cloud size={15} /> Google Drive personnel
                </button>
              </div>

              <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                <label>URI de redirection OAuth à ajouter dans Google Cloud Console</label>
                <input
                  className="form-control mono"
                  type="text"
                  readOnly
                  value={settings.storage.gdrive.redirect_uri}
                  onFocus={(e) => e.target.select()}
                  style={{ fontSize: '0.82rem' }}
                />
              </div>

              <div className="form-row">
                <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                  <label htmlFor="gd-client-id">Google OAuth Client ID</label>
                  <input
                    id="gd-client-id"
                    className="form-control mono"
                    type="text"
                    placeholder="xxxx.apps.googleusercontent.com"
                    value={gdClientId}
                    onChange={(e) => setGdClientId(e.target.value)}
                  />
                </div>
                <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                  <label htmlFor="gd-client-secret">
                    Google OAuth Client Secret{' '}
                    {settings.storage.gdrive.has_client_secret && (
                      <span style={{ color: 'var(--success)', fontWeight: 500 }}>
                        (déjà enregistré)
                      </span>
                    )}
                  </label>
                  <input
                    id="gd-client-secret"
                    className="form-control mono"
                    type="password"
                    placeholder={
                      settings.storage.gdrive.has_client_secret
                        ? 'Laisser vide pour conserver'
                        : 'GOCSPX-...'
                    }
                    value={gdClientSecret}
                    onChange={(e) => setGdClientSecret(e.target.value)}
                  />
                </div>
              </div>

              <div className="form-group" style={{ marginBottom: '0.75rem' }}>
                <label htmlFor="gd-folder-id">
                  ID du dossier Google Drive (optionnel — créé automatiquement sinon :{' '}
                  <code>Oussama Cours</code>)
                </label>
                <input
                  id="gd-folder-id"
                  className="form-control mono"
                  type="text"
                  placeholder="Ex. 1A2B3C4D5E..."
                  value={gdFolderId}
                  onChange={(e) => setGdFolderId(e.target.value)}
                />
              </div>

              {settings.storage.gdrive.connected && (
                <p style={{ fontSize: '0.82rem', color: 'var(--text-secondary)', marginBottom: '0.5rem' }}>
                  Compte connecté :{' '}
                  <strong>{settings.storage.gdrive.connected_email || 'Google Drive'}</strong>
                </p>
              )}

              <div style={{ display: 'flex', gap: '0.6rem', flexWrap: 'wrap', marginTop: '0.35rem' }}>
                <button type="submit" className="btn btn-primary btn-sm" disabled={savingSettings}>
                  Enregistrer
                </button>
                <a
                  href={adminGdriveStartUrl()}
                  className="btn btn-secondary btn-sm"
                  onClick={(e) => {
                    if (!gdClientId.trim()) {
                      e.preventDefault();
                      setError('Renseignez et enregistrez d’abord votre Google OAuth Client ID & Secret.');
                    }
                  }}
                >
                  <Cloud size={15} /> Connecter mon Google Drive
                </a>
                {settings.storage.gdrive.connected && (
                  <>
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={savingSettings}
                      onClick={handleTestGdrive}
                    >
                      Tester la connexion
                    </button>
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      disabled={savingSettings}
                      onClick={handleDisconnectGdrive}
                    >
                      <Unlink size={14} /> Déconnecter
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
