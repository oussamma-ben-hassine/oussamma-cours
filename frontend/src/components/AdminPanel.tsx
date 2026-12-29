import { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  ArrowLeft,
  BookOpen,
  ExternalLink,
  Globe,
  Lock,
  RefreshCw,
  Search,
  Shield,
  Trash2,
  Users,
} from 'lucide-react';
import { api, formatDateFr, formatDateTimeFr } from '../api';
import type { ActivityLogItem, AdminUserSummary, CourseSummary, User } from '../types';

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
};

interface Props {
  currentUser: User;
  onBack: () => void;
  onOpenCourse: (courseId: number) => void;
}

export function AdminPanel({ currentUser, onBack, onOpenCourse }: Props) {
  const [tab, setTab] = useState<'logs' | 'users' | 'courses'>('logs');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);

  // Logs
  const [logs, setLogs] = useState<ActivityLogItem[]>([]);
  const [actionFilter, setActionFilter] = useState('all');
  const [logSearch, setLogSearch] = useState('');

  // Users
  const [users, setUsers] = useState<AdminUserSummary[]>([]);

  // Courses
  const [courses, setCourses] = useState<CourseSummary[]>([]);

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

  useEffect(() => {
    if (tab === 'logs') loadLogs();
    else if (tab === 'users') loadUsers();
    else loadCourses();
  }, [tab, loadLogs, loadUsers, loadCourses]);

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
            Journal d&apos;activité complet (connexions, visionnages, uploads, téléchargements),
            gestion des utilisateurs et contrôle de tous les cours.
          </p>
        </div>
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          onClick={() => (tab === 'logs' ? loadLogs() : tab === 'users' ? loadUsers() : loadCourses())}
          disabled={loading}
        >
          <RefreshCw size={15} /> Actualiser
        </button>
      </div>

      {error && <div className="alert-error">{error}</div>}

      <div className="panel">
        <div className="tabs">
          <button
            type="button"
            className={`tab-btn ${tab === 'logs' ? 'active' : ''}`}
            onClick={() => setTab('logs')}
          >
            <Activity size={16} /> Journal d&apos;activité ({logs.length})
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
            <BookOpen size={16} /> Tous les cours ({courses.length})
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
      </div>
    </div>
  );
}
