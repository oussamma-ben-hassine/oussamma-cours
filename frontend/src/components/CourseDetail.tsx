import { useCallback, useEffect, useRef, useState, type DragEvent, type FormEvent } from 'react';
import {
  ArrowLeft,
  ArrowUpDown,
  Calendar,
  Clock,
  Download,
  Edit3,
  Eye,
  FileText,
  Film,
  Globe,
  Lock,
  Plus,
  StickyNote,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import {
  api,
  formatBytes,
  formatDateFr,
  materialDownloadUrl,
  materialStreamUrl,
  noteDownloadUrl,
} from '../api';
import type { CourseSummary, MaterialItem, NoteItem, SessionItem, User } from '../types';
import { CourseModal } from './CourseModal';
import { SessionModal } from './SessionModal';

interface Props {
  courseId: number;
  currentUser: User;
  maxUploadMb: number;
  onBack: () => void;
  onDeleted: () => void;
}

export function CourseDetail({ courseId, currentUser, maxUploadMb, onBack, onDeleted }: Props) {
  const [course, setCourse] = useState<CourseSummary | null>(null);
  const [sessions, setSessions] = useState<SessionItem[]>([]);
  const [selectedSessionId, setSelectedSessionId] = useState<number | null>(null);
  const [sortAsc, setSortAsc] = useState(true);
  const [activeTab, setActiveTab] = useState<'materials' | 'notes'>('materials');

  const [sessionDetail, setSessionDetail] = useState<SessionItem | null>(null);
  const [materials, setMaterials] = useState<MaterialItem[]>([]);
  const [notes, setNotes] = useState<NoteItem[]>([]);
  const [previewItem, setPreviewItem] = useState<MaterialItem | null>(null);

  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');

  // Modals
  const [showEditCourse, setShowEditCourse] = useState(false);
  const [sessionModal, setSessionModal] = useState<{ open: boolean; editing: SessionItem | null }>({
    open: false,
    editing: null,
  });

  // Upload state
  const [dragging, setDragging] = useState(false);
  const [uploadTitle, setUploadTitle] = useState('');
  const [uploadPrivate, setUploadPrivate] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [uploadProgress, setUploadProgress] = useState(0);
  const [uploadMsg, setUploadMsg] = useState('');
  const fileInputRef = useRef<HTMLInputElement>(null);
  const noteFileInputRef = useRef<HTMLInputElement>(null);

  // Notes editor state
  const [showNoteForm, setShowNoteForm] = useState(false);
  const [editingNote, setEditingNote] = useState<NoteItem | null>(null);
  const [noteTitle, setNoteTitle] = useState('');
  const [noteContent, setNoteContent] = useState('');
  const [notePrivate, setNotePrivate] = useState(false);
  const [savingNote, setSavingNote] = useState(false);

  const isSuperAdmin = currentUser.role === 'super-admin';

  const loadCourse = useCallback(
    async (preferSessionId?: number) => {
      try {
        setError('');
        const res = await api.getCourse(courseId);
        setCourse(res.course);
        setSessions(res.sessions);
        setSelectedSessionId((prev) => {
          if (preferSessionId && res.sessions.some((s) => s.id === preferSessionId)) {
            return preferSessionId;
          }
          if (prev && res.sessions.some((s) => s.id === prev)) {
            return prev;
          }
          return res.sessions[0]?.id ?? null;
        });
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Erreur de chargement du cours.');
      } finally {
        setLoading(false);
      }
    },
    [courseId],
  );

  const loadSession = useCallback(async (sid: number) => {
    try {
      const res = await api.getSession(sid);
      setSessionDetail(res.session);
      setMaterials(res.materials);
      setNotes(res.notes);
      setPreviewItem((prev) => {
        if (prev && res.materials.some((m) => m.id === prev.id)) return prev;
        return res.materials.find((m) => m.kind === 'video') ?? null;
      });
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur de chargement de la séance.');
    }
  }, []);

  useEffect(() => {
    loadCourse();
  }, [loadCourse]);

  useEffect(() => {
    if (selectedSessionId) {
      loadSession(selectedSessionId);
    } else {
      setSessionDetail(null);
      setMaterials([]);
      setNotes([]);
      setPreviewItem(null);
    }
  }, [selectedSessionId, loadSession]);

  const sortedSessions = [...sessions].sort((a, b) => {
    const cmp = a.session_date.localeCompare(b.session_date) || a.id - b.id;
    return sortAsc ? cmp : -cmp;
  });

  const canManageCourse =
    !!course && (course.author_id === currentUser.id || isSuperAdmin);
  const canManageSession =
    !!sessionDetail && (sessionDetail.author_id === currentUser.id || isSuperAdmin);

  async function handleToggleCoursePrivacy() {
    if (!course) return;
    try {
      await api.toggleCoursePrivacy(course.id, !course.is_private);
      await loadCourse(selectedSessionId ?? undefined);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Impossible de modifier la visibilité.');
    }
  }

  async function handleDeleteCourse() {
    if (!course || !window.confirm(`Supprimer le cours « ${course.title} » et toutes ses séances ?`)) {
      return;
    }
    try {
      await api.deleteCourse(course.id);
      onDeleted();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Suppression impossible.');
    }
  }

  async function handleDeleteSession(s: SessionItem) {
    if (!window.confirm(`Supprimer la séance « ${s.title} » (${formatDateFr(s.session_date)}) ?`)) {
      return;
    }
    try {
      await api.deleteSession(s.id);
      await loadCourse();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Suppression impossible.');
    }
  }

  async function handleUploadFiles(fileList: FileList | File[]) {
    if (!selectedSessionId) return;
    const files = Array.from(fileList);
    if (files.length === 0) return;
    setError('');
    setUploadMsg('');
    setUploading(true);
    setUploadProgress(0);
    try {
      await api.uploadMaterialWithProgress(
        selectedSessionId,
        files,
        uploadTitle,
        uploadPrivate,
        setUploadProgress,
      );
      setUploadTitle('');
      setUploadPrivate(false);
      setUploadMsg(
        files.length > 1
          ? `${files.length} fichiers ajoutés avec succès.`
          : 'Fichier ajouté avec succès.',
      );
      await Promise.all([loadSession(selectedSessionId), loadCourse(selectedSessionId)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur lors du téléversement.');
    } finally {
      setUploading(false);
      if (fileInputRef.current) fileInputRef.current.value = '';
    }
  }

  function handleDrop(e: DragEvent) {
    e.preventDefault();
    setDragging(false);
    if (e.dataTransfer.files?.length) {
      handleUploadFiles(e.dataTransfer.files);
    }
  }

  async function handleToggleMaterialPrivacy(m: MaterialItem) {
    if (!selectedSessionId) return;
    try {
      await api.toggleMaterialPrivacy(m.id, !m.is_private);
      await loadSession(selectedSessionId);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Modification impossible.');
    }
  }

  async function handleDeleteMaterial(m: MaterialItem) {
    if (!selectedSessionId || !window.confirm(`Supprimer « ${m.title} » ?`)) return;
    try {
      await api.deleteMaterial(m.id);
      await Promise.all([loadSession(selectedSessionId), loadCourse(selectedSessionId)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Suppression impossible.');
    }
  }

  async function handleSaveNote(e: FormEvent) {
    e.preventDefault();
    if (!selectedSessionId) return;
    setSavingNote(true);
    setError('');
    try {
      if (editingNote) {
        await api.updateNote(editingNote.id, {
          title: noteTitle,
          content: noteContent,
          is_private: notePrivate,
        });
      } else {
        await api.createNote(selectedSessionId, {
          title: noteTitle,
          content: noteContent,
          is_private: notePrivate,
        });
      }
      setShowNoteForm(false);
      setEditingNote(null);
      setNoteTitle('');
      setNoteContent('');
      setNotePrivate(false);
      await Promise.all([loadSession(selectedSessionId), loadCourse(selectedSessionId)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur de sauvegarde de la note.');
    } finally {
      setSavingNote(false);
    }
  }

  async function handleUploadNoteFile(files: FileList | null) {
    if (!selectedSessionId || !files || files.length === 0) return;
    setError('');
    setSavingNote(true);
    try {
      await api.uploadNoteFile(selectedSessionId, files[0], noteTitle, notePrivate);
      setNoteTitle('');
      setNotePrivate(false);
      await Promise.all([loadSession(selectedSessionId), loadCourse(selectedSessionId)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Erreur d’envoi du fichier de note.');
    } finally {
      setSavingNote(false);
      if (noteFileInputRef.current) noteFileInputRef.current.value = '';
    }
  }

  async function handleToggleNotePrivacy(n: NoteItem) {
    if (!selectedSessionId) return;
    try {
      await api.toggleNotePrivacy(n.id, !n.is_private);
      await loadSession(selectedSessionId);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Modification impossible.');
    }
  }

  async function handleDeleteNote(n: NoteItem) {
    if (!selectedSessionId || !window.confirm(`Supprimer la note « ${n.title} » ?`)) return;
    try {
      await api.deleteNote(n.id);
      await Promise.all([loadSession(selectedSessionId), loadCourse(selectedSessionId)]);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Suppression impossible.');
    }
  }

  function isPdf(m: MaterialItem) {
    return m.mime_type === 'application/pdf' || m.original_filename.toLowerCase().endsWith('.pdf');
  }

  function isImage(m: MaterialItem) {
    return m.mime_type.startsWith('image/');
  }

  function isTextLike(m: MaterialItem) {
    return (
      m.mime_type.startsWith('text/') ||
      /\.(md|txt|csv|json|log)$/i.test(m.original_filename)
    );
  }

  if (loading) {
    return <div className="empty-state">Chargement du cours...</div>;
  }

  if (!course) {
    return (
      <div className="empty-state">
        <h3>{error || 'Cours introuvable'}</h3>
        <button type="button" className="btn btn-secondary" onClick={onBack}>
          <ArrowLeft size={16} /> Retour aux cours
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
        <ArrowLeft size={16} /> Tous les cours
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
                  <Lock size={11} /> Privé
                </span>
              ) : (
                <span className="tag tag-success">
                  <Globe size={11} /> Public
                </span>
              )}
              <span style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                Par <strong>{course.author_name}</strong>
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
                <Calendar size={14} /> {course.session_count} séance{course.session_count > 1 ? 's' : ''}
              </span>
              <span className="stat-item">
                <Film size={14} /> {course.video_count} vidéo{course.video_count > 1 ? 's' : ''}
              </span>
              <span className="stat-item">
                <FileText size={14} /> {course.document_count} document{course.document_count > 1 ? 's' : ''}
              </span>
              <span className="stat-item">
                <StickyNote size={14} /> {course.note_count} note{course.note_count > 1 ? 's' : ''}
              </span>
            </div>
          </div>

          <div style={{ display: 'flex', gap: '0.5rem', flexWrap: 'wrap' }}>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={() => setSessionModal({ open: true, editing: null })}
            >
              <Plus size={16} /> Nouvelle séance
            </button>
            {canManageCourse && (
              <>
                <button
                  type="button"
                  className={`btn btn-sm ${course.is_private ? 'btn-danger' : 'btn-secondary'}`}
                  onClick={handleToggleCoursePrivacy}
                  title="Basculer entre Public et Privé"
                >
                  {course.is_private ? (
                    <>
                      <Lock size={14} /> Privé
                    </>
                  ) : (
                    <>
                      <Globe size={14} /> Public
                    </>
                  )}
                </button>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setShowEditCourse(true)}
                >
                  <Edit3 size={15} /> Modifier
                </button>
                <button type="button" className="btn btn-danger btn-sm" onClick={handleDeleteCourse}>
                  <Trash2 size={15} />
                </button>
              </>
            )}
          </div>
        </div>
      </div>

      {/* Main Workspace */}
      <div className="workspace-grid">
        {/* Sessions Sidebar */}
        <aside className="panel">
          <div className="panel-header">
            <h2>Séances par date</h2>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => setSortAsc((v) => !v)}
              title="Inverser l'ordre chronologique"
            >
              <ArrowUpDown size={14} /> {sortAsc ? 'Ancien' : 'Récent'}
            </button>
          </div>

          {sortedSessions.length === 0 ? (
            <div className="empty-state" style={{ padding: '1.75rem 0.5rem' }}>
              <Calendar size={28} />
              <p style={{ fontSize: '0.86rem' }}>Aucune séance pour ce cours.</p>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => setSessionModal({ open: true, editing: null })}
              >
                <Plus size={15} /> Ajouter la 1ère séance
              </button>
            </div>
          ) : (
            <div className="session-list">
              {sortedSessions.map((s) => (
                <button
                  key={s.id}
                  type="button"
                  className={`session-item ${s.id === selectedSessionId ? 'active' : ''}`}
                  onClick={() => setSelectedSessionId(s.id)}
                >
                  <span className="session-date">
                    <Calendar size={12} /> {formatDateFr(s.session_date)}
                    {s.duration_minutes ? (
                      <span style={{ color: 'var(--text-muted)', marginLeft: 'auto' }}>
                        {s.duration_minutes} min
                      </span>
                    ) : null}
                  </span>
                  <span className="session-item-title">{s.title}</span>
                  <span className="session-item-counts">
                    <span className="stat-item">
                      <Film size={12} /> {s.video_count}
                    </span>
                    <span className="stat-item">
                      <FileText size={12} /> {s.document_count}
                    </span>
                    <span className="stat-item">
                      <StickyNote size={12} /> {s.note_count}
                    </span>
                  </span>
                </button>
              ))}
            </div>
          )}
        </aside>

        {/* Active Session Area */}
        <section className="panel">
          {!sessionDetail ? (
            <div className="empty-state">
              <Calendar size={34} />
              <h3>Sélectionnez ou créez une séance</h3>
              <p style={{ maxWidth: 380, fontSize: '0.88rem' }}>
                Chaque séance regroupe ses vidéos, documents et notes classés par date.
              </p>
            </div>
          ) : (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'flex-start',
                  justifyContent: 'space-between',
                  gap: '1rem',
                  flexWrap: 'wrap',
                  marginBottom: '0.85rem',
                }}
              >
                <div>
                  <div className="detail-meta-row">
                    <span className="tag mono">
                      <Calendar size={12} /> {formatDateFr(sessionDetail.session_date)}
                    </span>
                    {sessionDetail.duration_minutes && (
                      <span className="tag tag-neutral mono">
                        <Clock size={12} /> {sessionDetail.duration_minutes} min
                      </span>
                    )}
                    <span style={{ fontSize: '0.79rem', color: 'var(--text-muted)' }}>
                      Ajoutée par {sessionDetail.author_name}
                    </span>
                  </div>
                  <h2 style={{ fontSize: '1.35rem' }}>{sessionDetail.title}</h2>
                  {sessionDetail.summary && (
                    <p
                      style={{
                        color: 'var(--text-secondary)',
                        fontSize: '0.9rem',
                        marginTop: '0.35rem',
                      }}
                    >
                      {sessionDetail.summary}
                    </p>
                  )}
                </div>

                {canManageSession && (
                  <div style={{ display: 'flex', gap: '0.4rem' }}>
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => setSessionModal({ open: true, editing: sessionDetail })}
                    >
                      <Edit3 size={14} /> Modifier
                    </button>
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() => handleDeleteSession(sessionDetail)}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                )}
              </div>

              {/* Tabs */}
              <div className="tabs">
                <button
                  type="button"
                  className={`tab-btn ${activeTab === 'materials' ? 'active' : ''}`}
                  onClick={() => setActiveTab('materials')}
                >
                  <Film size={16} /> Vidéos &amp; Documents ({materials.length})
                </button>
                <button
                  type="button"
                  className={`tab-btn ${activeTab === 'notes' ? 'active' : ''}`}
                  onClick={() => setActiveTab('notes')}
                >
                  <StickyNote size={16} /> Notes ({notes.length})
                </button>
              </div>

              {activeTab === 'materials' ? (
                <div>
                  {/* Embedded Preview Player */}
                  {previewItem && (
                    <div className="preview-box">
                      <div className="preview-header">
                        <div style={{ display: 'flex', alignItems: 'center', gap: '0.5rem', minWidth: 0 }}>
                          {previewItem.kind === 'video' ? (
                            <Film size={16} style={{ color: 'var(--accent)', flexShrink: 0 }} />
                          ) : (
                            <FileText size={16} style={{ color: 'var(--info)', flexShrink: 0 }} />
                          )}
                          <strong style={{ fontSize: '0.9rem' }}>{previewItem.title}</strong>
                          {previewItem.is_private && (
                            <span className="tag tag-private" style={{ padding: '0.1rem 0.45rem' }}>
                              <Lock size={10} /> Privé
                            </span>
                          )}
                          <span className="mono" style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                            {formatBytes(previewItem.size_bytes)}
                          </span>
                        </div>
                        <div style={{ display: 'flex', gap: '0.4rem' }}>
                          <a
                            className="btn btn-secondary btn-sm"
                            href={materialDownloadUrl(previewItem.id)}
                            download={previewItem.original_filename}
                          >
                            <Download size={14} /> Télécharger
                          </a>
                          <button
                            type="button"
                            className="btn btn-ghost btn-icon"
                            onClick={() => setPreviewItem(null)}
                            aria-label="Fermer l'aperçu"
                          >
                            <X size={16} />
                          </button>
                        </div>
                      </div>

                      {previewItem.kind === 'video' ? (
                        <video
                          key={previewItem.id}
                          className="preview-video"
                          controls
                          preload="metadata"
                          src={materialStreamUrl(previewItem.id)}
                        >
                          Votre navigateur ne supporte pas la lecture vidéo.
                        </video>
                      ) : isPdf(previewItem) ? (
                        <iframe
                          key={previewItem.id}
                          className="preview-iframe"
                          src={materialStreamUrl(previewItem.id)}
                          title={previewItem.title}
                        />
                      ) : isImage(previewItem) ? (
                        <div style={{ padding: '1rem' }}>
                          <img
                            className="preview-image"
                            src={materialStreamUrl(previewItem.id)}
                            alt={previewItem.title}
                          />
                        </div>
                      ) : isTextLike(previewItem) ? (
                        <iframe
                          key={previewItem.id}
                          className="preview-iframe"
                          src={materialStreamUrl(previewItem.id)}
                          title={previewItem.title}
                        />
                      ) : (
                        <div className="empty-state" style={{ padding: '2rem' }}>
                          <FileText size={32} />
                          <p style={{ fontSize: '0.88rem' }}>
                            Aperçu non disponible pour ce format. Utilisez le bouton{' '}
                            <strong>Télécharger</strong>.
                          </p>
                        </div>
                      )}
                    </div>
                  )}

                  {/* Upload Dropzone */}
                  <div
                    className={`dropzone ${dragging ? 'dragging' : ''}`}
                    onDragOver={(e) => {
                      e.preventDefault();
                      setDragging(true);
                    }}
                    onDragLeave={() => setDragging(false)}
                    onDrop={handleDrop}
                  >
                    <input
                      ref={fileInputRef}
                      type="file"
                      multiple
                      hidden
                      accept="video/*,.pdf,.doc,.docx,.ppt,.pptx,.xls,.xlsx,.txt,.md,.zip,.png,.jpg,.jpeg,.webp"
                      onChange={(e) => {
                        if (e.target.files) handleUploadFiles(e.target.files);
                      }}
                    />
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: '0.75rem',
                        flexWrap: 'wrap',
                      }}
                    >
                      <input
                        className="form-control"
                        style={{ maxWidth: 260, padding: '0.45rem 0.75rem', fontSize: '0.85rem' }}
                        type="text"
                        placeholder="Titre optionnel (ex. Vidéo partie 1)"
                        value={uploadTitle}
                        onChange={(e) => setUploadTitle(e.target.value)}
                      />
                      <label className="checkbox-row">
                        <input
                          type="checkbox"
                          checked={uploadPrivate}
                          onChange={(e) => setUploadPrivate(e.target.checked)}
                        />
                        <span>Privé</span>
                      </label>
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={uploading}
                        onClick={() => fileInputRef.current?.click()}
                      >
                        <Upload size={15} /> Téléverser vidéo / document
                      </button>
                    </div>
                    <p style={{ fontSize: '0.78rem', color: 'var(--text-muted)', marginTop: '0.55rem' }}>
                      Glissez-déposez vos fichiers ici (MP4, WebM, PDF, DOCX, PPTX, images, ZIP — max{' '}
                      {maxUploadMb} Mo)
                    </p>
                    {uploading && (
                      <div className="progress-bar">
                        <div className="progress-bar-fill" style={{ width: `${uploadProgress}%` }} />
                      </div>
                    )}
                    {uploadMsg && (
                      <div
                        className="alert-success"
                        style={{ marginTop: '0.75rem', marginBottom: 0, textAlign: 'left' }}
                      >
                        {uploadMsg}
                      </div>
                    )}
                  </div>

                  {/* Materials List */}
                  {materials.length === 0 ? (
                    <div className="empty-state" style={{ padding: '2rem 1rem' }}>
                      <Film size={30} />
                      <p style={{ fontSize: '0.88rem' }}>
                        Aucune vidéo ni document n&apos;a encore été ajouté à cette séance.
                      </p>
                    </div>
                  ) : (
                    <div className="resource-list">
                      {materials.map((m) => {
                        const canManage = m.uploader_id === currentUser.id || isSuperAdmin;
                        return (
                          <div
                            key={m.id}
                            className={`resource-row ${previewItem?.id === m.id ? 'selected' : ''}`}
                          >
                            <div className="resource-info">
                              <div className={`resource-icon ${m.kind}`}>
                                {m.kind === 'video' ? <Film size={18} /> : <FileText size={18} />}
                              </div>
                              <div style={{ minWidth: 0 }}>
                                <div className="resource-title" style={{ display: 'flex', alignItems: 'center', gap: '0.45rem', flexWrap: 'wrap' }}>
                                  <span>{m.title}</span>
                                  {m.is_private && (
                                    <span className="tag tag-private" style={{ padding: '0.08rem 0.45rem', fontSize: '0.68rem' }}>
                                      <Lock size={10} /> Privé
                                    </span>
                                  )}
                                </div>
                                <div className="resource-meta">
                                  <span>{m.kind === 'video' ? 'Vidéo' : 'Document'}</span>
                                  <span>•</span>
                                  <span className="mono">{formatBytes(m.size_bytes)}</span>
                                  <span>•</span>
                                  <span>{m.uploader_name}</span>
                                </div>
                              </div>
                            </div>

                            <div className="resource-actions">
                              <button
                                type="button"
                                className="btn btn-secondary btn-sm"
                                onClick={() => setPreviewItem(m)}
                              >
                                <Eye size={14} /> {m.kind === 'video' ? 'Lire' : 'Aperçu'}
                              </button>
                              <a
                                className="btn btn-secondary btn-sm"
                                href={materialDownloadUrl(m.id)}
                                download={m.original_filename}
                                title="Télécharger"
                              >
                                <Download size={14} />
                              </a>
                              {canManage && (
                                <>
                                  <button
                                    type="button"
                                    className={`btn btn-sm ${m.is_private ? 'btn-danger' : 'btn-secondary'}`}
                                    onClick={() => handleToggleMaterialPrivacy(m)}
                                    title={m.is_private ? 'Rendre public' : 'Rendre privé'}
                                  >
                                    {m.is_private ? <Lock size={14} /> : <Globe size={14} />}
                                  </button>
                                  <button
                                    type="button"
                                    className="btn btn-danger btn-sm"
                                    onClick={() => handleDeleteMaterial(m)}
                                    title="Supprimer"
                                  >
                                    <Trash2 size={14} />
                                  </button>
                                </>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              ) : (
                /* ================= NOTES TAB ================= */
                <div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: '0.65rem',
                      flexWrap: 'wrap',
                      marginBottom: '1.15rem',
                    }}
                  >
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      onClick={() => {
                        setEditingNote(null);
                        setNoteTitle('');
                        setNoteContent('');
                        setNotePrivate(false);
                        setShowNoteForm((v) => !v);
                      }}
                    >
                      <Plus size={15} /> Rédiger une note
                    </button>

                    <input
                      ref={noteFileInputRef}
                      type="file"
                      hidden
                      accept=".pdf,.md,.txt,.doc,.docx,.odt,.png,.jpg,.jpeg"
                      onChange={(e) => handleUploadNoteFile(e.target.files)}
                    />
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={savingNote}
                      onClick={() => noteFileInputRef.current?.click()}
                    >
                      <Upload size={15} /> Importer un fichier de notes
                    </button>
                  </div>

                  {showNoteForm && (
                    <form
                      onSubmit={handleSaveNote}
                      style={{
                        background: 'var(--bg-surface)',
                        border: '1px solid var(--border-subtle)',
                        borderRadius: 14,
                        padding: '1.1rem',
                        marginBottom: '1.25rem',
                      }}
                    >
                      <div className="form-group">
                        <label htmlFor="note-title">Titre de la note *</label>
                        <input
                          id="note-title"
                          className="form-control"
                          type="text"
                          placeholder="Ex. Résumé du cours, exercices corrigés..."
                          value={noteTitle}
                          onChange={(e) => setNoteTitle(e.target.value)}
                          required
                        />
                      </div>
                      <div className="form-group">
                        <label htmlFor="note-content">Contenu (texte / Markdown)</label>
                        <textarea
                          id="note-content"
                          className="form-control mono"
                          style={{ minHeight: 150, fontSize: '0.86rem' }}
                          placeholder="# Points clés&#10;- Formule importante...&#10;- À revoir pour la prochaine séance..."
                          value={noteContent}
                          onChange={(e) => setNoteContent(e.target.value)}
                        />
                      </div>
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: '0.5rem',
                          flexWrap: 'wrap',
                        }}
                      >
                        <label className="checkbox-row">
                          <input
                            type="checkbox"
                            checked={notePrivate}
                            onChange={(e) => setNotePrivate(e.target.checked)}
                          />
                          <span>Note privée (moi &amp; Super-Admin uniquement)</span>
                        </label>
                        <div style={{ display: 'flex', gap: '0.5rem' }}>
                          <button
                            type="button"
                            className="btn btn-secondary btn-sm"
                            onClick={() => {
                              setShowNoteForm(false);
                              setEditingNote(null);
                            }}
                          >
                            Annuler
                          </button>
                          <button type="submit" className="btn btn-primary btn-sm" disabled={savingNote}>
                            {savingNote ? 'Enregistrement...' : editingNote ? 'Mettre à jour' : 'Publier la note'}
                          </button>
                        </div>
                      </div>
                    </form>
                  )}

                  {notes.length === 0 ? (
                    <div className="empty-state" style={{ padding: '2rem 1rem' }}>
                      <StickyNote size={30} />
                      <p style={{ fontSize: '0.88rem' }}>
                        Aucune note partagée pour cette séance. Rédigez une note ou importez un fichier !
                      </p>
                    </div>
                  ) : (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: '0.9rem' }}>
                      {notes.map((n) => {
                        const canManage = n.author_id === currentUser.id || isSuperAdmin;
                        return (
                          <article key={n.id} className="note-card">
                            <div className="note-header">
                              <div style={{ display: 'flex', alignItems: 'center', gap: '0.7rem' }}>
                                <div className="resource-icon note">
                                  <StickyNote size={18} />
                                </div>
                                <div>
                                  <h3 style={{ fontSize: '0.98rem', display: 'flex', alignItems: 'center', gap: '0.45rem', flexWrap: 'wrap' }}>
                                    <span>{n.title}</span>
                                    {n.is_private && (
                                      <span className="tag tag-private" style={{ padding: '0.08rem 0.45rem', fontSize: '0.68rem' }}>
                                        <Lock size={10} /> Privée
                                      </span>
                                    )}
                                  </h3>
                                  <div className="resource-meta">
                                    <span>Par {n.author_name}</span>
                                    <span>•</span>
                                    <span>{formatDateFr(n.updated_at)}</span>
                                    {n.has_file && n.original_filename && (
                                      <>
                                        <span>•</span>
                                        <span className="tag tag-success" style={{ padding: '0.1rem 0.5rem' }}>
                                          {n.original_filename} ({formatBytes(n.size_bytes)})
                                        </span>
                                      </>
                                    )}
                                  </div>
                                </div>
                              </div>

                              <div className="resource-actions">
                                <a
                                  className="btn btn-secondary btn-sm"
                                  href={noteDownloadUrl(n.id)}
                                  download={n.original_filename ?? `${n.title}.md`}
                                >
                                  <Download size={14} /> Télécharger
                                </a>
                                {canManage && (
                                  <button
                                    type="button"
                                    className={`btn btn-sm ${n.is_private ? 'btn-danger' : 'btn-secondary'}`}
                                    onClick={() => handleToggleNotePrivacy(n)}
                                    title={n.is_private ? 'Rendre publique' : 'Rendre privée'}
                                  >
                                    {n.is_private ? <Lock size={14} /> : <Globe size={14} />}
                                  </button>
                                )}
                                {canManage && !n.has_file && (
                                  <button
                                    type="button"
                                    className="btn btn-secondary btn-sm"
                                    onClick={() => {
                                      setEditingNote(n);
                                      setNoteTitle(n.title);
                                      setNoteContent(n.content);
                                      setNotePrivate(n.is_private);
                                      setShowNoteForm(true);
                                    }}
                                  >
                                    <Edit3 size={14} />
                                  </button>
                                )}
                                {canManage && (
                                  <button
                                    type="button"
                                    className="btn btn-danger btn-sm"
                                    onClick={() => handleDeleteNote(n)}
                                  >
                                    <Trash2 size={14} />
                                  </button>
                                )}
                              </div>
                            </div>

                            {n.content.trim() && <div className="note-content">{n.content}</div>}
                          </article>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </>
          )}
        </section>
      </div>

      {showEditCourse && (
        <CourseModal
          course={course}
          onClose={() => setShowEditCourse(false)}
          onSaved={() => {
            setShowEditCourse(false);
            loadCourse(selectedSessionId ?? undefined);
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
            loadCourse(sid);
          }}
        />
      )}
    </div>
  );
}
