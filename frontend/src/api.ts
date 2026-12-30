import type {
  ActivityLogItem,
  AdminUserSummary,
  BootstrapInfo,
  CourseSummary,
  MaterialItem,
  NoteItem,
  SessionItem,
  User,
} from './types';

const TOKEN_KEY = 'oussamma_cours_token';

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

export function setToken(token: string | null) {
  if (token) {
    localStorage.setItem(TOKEN_KEY, token);
  } else {
    localStorage.removeItem(TOKEN_KEY);
  }
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const token = getToken();
  const headers = new Headers(init.headers);
  if (token) {
    headers.set('Authorization', `Bearer ${token}`);
  }
  if (init.body && !(init.body instanceof FormData) && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }

  const resp = await fetch(path, { ...init, headers });
  const data = await resp.json().catch(() => ({}));
  if (!resp.ok) {
    throw new Error(data.error || `Erreur HTTP ${resp.status}`);
  }
  return data as T;
}

export const api = {
  bootstrap: () => request<BootstrapInfo>('/api/bootstrap'),

  register: (payload: { email: string; display_name: string; password: string }) =>
    request<{ token: string; user: User }>('/api/auth/register', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  login: (payload: { email: string; password: string }) =>
    request<{ token: string; user: User }>('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  me: () => request<{ user: User }>('/api/auth/me'),

  listCourses: (q = '', category = '') => {
    const params = new URLSearchParams();
    if (q.trim()) params.set('q', q.trim());
    if (category && category !== 'Toutes') params.set('category', category);
    const qs = params.toString();
    return request<{ courses: CourseSummary[]; categories: string[] }>(
      `/api/courses${qs ? `?${qs}` : ''}`,
    );
  },

  createCourse: (payload: {
    title: string;
    description: string;
    category: string;
    level: string;
    cover_color: string;
    is_private: boolean;
  }) =>
    request<{ id: number; ok: boolean }>('/api/courses', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  getCourse: (id: number) =>
    request<{ course: CourseSummary; sessions: SessionItem[] }>(`/api/courses/${id}`),

  updateCourse: (
    id: number,
    payload: {
      title: string;
      description: string;
      category: string;
      level: string;
      cover_color: string;
      is_private: boolean;
    },
  ) =>
    request<{ ok: boolean }>(`/api/courses/${id}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  toggleCoursePrivacy: (id: number, is_private: boolean) =>
    request<{ ok: boolean; is_private: boolean }>(`/api/courses/${id}/privacy`, {
      method: 'PUT',
      body: JSON.stringify({ is_private }),
    }),

  deleteCourse: (id: number) =>
    request<{ ok: boolean }>(`/api/courses/${id}`, { method: 'DELETE' }),

  createSession: (
    courseId: number,
    payload: {
      title: string;
      summary: string;
      session_date: string;
      duration_minutes: number | null;
    },
  ) =>
    request<{ id: number; ok: boolean }>(`/api/courses/${courseId}/sessions`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  getSession: (id: number) =>
    request<{ session: SessionItem; materials: MaterialItem[]; notes: NoteItem[] }>(
      `/api/sessions/${id}`,
    ),

  updateSession: (
    id: number,
    payload: {
      title: string;
      summary: string;
      session_date: string;
      duration_minutes: number | null;
    },
  ) =>
    request<{ ok: boolean }>(`/api/sessions/${id}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  deleteSession: (id: number) =>
    request<{ ok: boolean }>(`/api/sessions/${id}`, { method: 'DELETE' }),

  uploadMaterialWithProgress: (
    sessionId: number,
    files: File[],
    title: string,
    isPrivate: boolean,
    onProgress: (pct: number) => void,
  ): Promise<{ ok: boolean; ids: number[] }> => {
    return new Promise((resolve, reject) => {
      const fd = new FormData();
      if (title.trim()) fd.append('title', title.trim());
      fd.append('is_private', isPrivate ? 'true' : 'false');
      files.forEach((f) => fd.append('file', f));

      const xhr = new XMLHttpRequest();
      xhr.open('POST', `/api/sessions/${sessionId}/materials`);
      const token = getToken();
      if (token) xhr.setRequestHeader('Authorization', `Bearer ${token}`);

      xhr.upload.onprogress = (ev) => {
        if (ev.lengthComputable) {
          onProgress(Math.round((ev.loaded / ev.total) * 100));
        }
      };
      xhr.onload = () => {
        try {
          const data = JSON.parse(xhr.responseText || '{}');
          if (xhr.status >= 200 && xhr.status < 300) {
            resolve(data);
          } else {
            reject(new Error(data.error || `Erreur HTTP ${xhr.status}`));
          }
        } catch {
          reject(new Error(`Erreur HTTP ${xhr.status}`));
        }
      };
      xhr.onerror = () => reject(new Error('Erreur réseau pendant le téléversement.'));
      xhr.send(fd);
    });
  },

  toggleMaterialPrivacy: (id: number, is_private: boolean) =>
    request<{ ok: boolean; is_private: boolean }>(`/api/materials/${id}/privacy`, {
      method: 'PUT',
      body: JSON.stringify({ is_private }),
    }),

  deleteMaterial: (id: number) =>
    request<{ ok: boolean }>(`/api/materials/${id}`, { method: 'DELETE' }),

  createNote: (
    sessionId: number,
    payload: { title: string; content: string; is_private: boolean },
  ) =>
    request<{ id: number; ok: boolean }>(`/api/sessions/${sessionId}/notes`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  uploadNoteFile: (sessionId: number, file: File, title: string, isPrivate: boolean) => {
    const fd = new FormData();
    if (title.trim()) fd.append('title', title.trim());
    fd.append('is_private', isPrivate ? 'true' : 'false');
    fd.append('file', file);
    return request<{ id: number; ok: boolean }>(`/api/sessions/${sessionId}/notes/upload`, {
      method: 'POST',
      body: fd,
    });
  },

  updateNote: (
    id: number,
    payload: { title: string; content: string; is_private: boolean },
  ) =>
    request<{ ok: boolean }>(`/api/notes/${id}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  toggleNotePrivacy: (id: number, is_private: boolean) =>
    request<{ ok: boolean; is_private: boolean }>(`/api/notes/${id}/privacy`, {
      method: 'PUT',
      body: JSON.stringify({ is_private }),
    }),

  deleteNote: (id: number) =>
    request<{ ok: boolean }>(`/api/notes/${id}`, { method: 'DELETE' }),

  // Super-Admin
  adminLogs: (action = 'all', q = '', limit = 300) => {
    const params = new URLSearchParams();
    if (action && action !== 'all') params.set('action', action);
    if (q.trim()) params.set('q', q.trim());
    params.set('limit', String(limit));
    return request<{ logs: ActivityLogItem[] }>(`/api/admin/logs?${params.toString()}`);
  },

  adminUsers: () => request<{ users: AdminUserSummary[] }>('/api/admin/users'),

  adminCreateUser: (payload: {
    display_name: string;
    email: string;
    password: string;
    role: string;
  }) =>
    request<{ ok: boolean; id: number }>('/api/admin/users', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  adminUpdateUserRole: (id: number, role: string) =>
    request<{ ok: boolean }>(`/api/admin/users/${id}/role`, {
      method: 'PUT',
      body: JSON.stringify({ role }),
    }),

  adminDeleteUser: (id: number) =>
    request<{ ok: boolean }>(`/api/admin/users/${id}`, { method: 'DELETE' }),

  adminCourses: () => request<{ courses: CourseSummary[] }>('/api/admin/courses'),

  adminGetSettings: () =>
    request<import('./types').AdminSettings>('/api/admin/settings'),

  adminUpdateAuthSettings: (local_auth_enabled: boolean) =>
    request<{ ok: boolean; local_auth_enabled: boolean }>('/api/admin/settings/auth', {
      method: 'PUT',
      body: JSON.stringify({ local_auth_enabled }),
    }),

  adminUpdateStorageSettings: (payload: {
    mode: 'local' | 'gdrive' | string;
    client_id?: string;
    client_secret?: string;
    folder_id?: string;
  }) =>
    request<{ ok: boolean; mode: string }>('/api/admin/settings/storage', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  adminGdriveTest: () =>
    request<{ ok: boolean; connected_email: string; folder_id: string }>(
      '/api/admin/storage/gdrive/test',
      { method: 'POST' },
    ),

  adminGdriveDisconnect: () =>
    request<{ ok: boolean }>('/api/admin/storage/gdrive/disconnect', { method: 'POST' }),
};

export function adminGdriveStartUrl(): string {
  const token = encodeURIComponent(getToken() || '');
  return `/api/admin/storage/gdrive/start?token=${token}`;
}

export function materialStreamUrl(id: number): string {
  const token = encodeURIComponent(getToken() || '');
  return `/api/materials/${id}/stream?token=${token}`;
}

export function materialDownloadUrl(id: number): string {
  const token = encodeURIComponent(getToken() || '');
  return `/api/materials/${id}/download?token=${token}`;
}

export function noteDownloadUrl(id: number): string {
  const token = encodeURIComponent(getToken() || '');
  return `/api/notes/${id}/download?token=${token}`;
}

export function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return '—';
  const units = ['o', 'Ko', 'Mo', 'Go'];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`;
}

export function formatDateFr(isoDate: string | null | undefined, locale = 'fr-FR'): string {
  if (!isoDate) return '—';
  const d = new Date(isoDate.length === 10 ? `${isoDate}T12:00:00` : isoDate);
  if (Number.isNaN(d.getTime())) return isoDate;
  return d.toLocaleDateString(locale, {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
  });
}

export function formatDateTimeFr(isoDate: string | null | undefined, locale = 'fr-FR'): string {
  if (!isoDate) return '—';
  const d = new Date(isoDate);
  if (Number.isNaN(d.getTime())) return isoDate;
  return d.toLocaleString(locale, {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}
