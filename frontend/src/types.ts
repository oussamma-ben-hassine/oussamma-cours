export interface DesignConfig {
  theme: string;
  custom_accent?: string | null;
}

export interface BootstrapInfo {
  app_name: string;
  oussamma_base_url: string;
  design: DesignConfig;
  allow_registration: boolean;
  local_auth_enabled: boolean;
  sso_enabled: boolean;
  storage_mode: 'local' | 'gdrive' | string;
  max_upload_mb: number;
}

export interface AdminSettings {
  auth: {
    local_auth_enabled: boolean;
    sso_enabled: boolean;
  };
  storage: {
    mode: 'local' | 'gdrive' | string;
    gdrive: {
      client_id: string;
      has_client_secret: boolean;
      folder_id: string;
      connected: boolean;
      connected_email: string;
      redirect_uri: string;
    };
  };
}

export type UserRole = 'super-admin' | 'admin' | 'member';

export interface User {
  id: number;
  email: string;
  display_name: string;
  role: UserRole | string;
  created_at: string;
}

export interface AdminUserSummary {
  id: number;
  email: string;
  display_name: string;
  role: UserRole | string;
  created_at: string;
  last_login_at: string | null;
  course_count: number;
  material_count: number;
  note_count: number;
}

export interface ActivityLogItem {
  id: number;
  user_id: number | null;
  user_email: string;
  user_name: string;
  action: string;
  target_type: string | null;
  target_id: number | null;
  target_title: string | null;
  details: string;
  ip_address: string | null;
  created_at: string;
}

export interface CourseSummary {
  id: number;
  title: string;
  description: string;
  category: string;
  level: string;
  cover_color: string;
  is_private: boolean;
  author_id: number;
  author_name: string;
  session_count: number;
  video_count: number;
  document_count: number;
  note_count: number;
  latest_session_date: string | null;
  created_at: string;
  updated_at: string;
}

export interface SessionItem {
  id: number;
  course_id: number;
  title: string;
  summary: string;
  session_date: string;
  duration_minutes: number | null;
  author_id: number;
  author_name: string;
  video_count: number;
  document_count: number;
  note_count: number;
  created_at: string;
  updated_at: string;
}

export interface MaterialItem {
  id: number;
  session_id: number;
  course_id: number;
  title: string;
  kind: 'video' | 'document';
  is_private: boolean;
  original_filename: string;
  mime_type: string;
  size_bytes: number;
  uploader_id: number;
  uploader_name: string;
  created_at: string;
}

export interface NoteItem {
  id: number;
  session_id: number;
  course_id: number;
  title: string;
  content: string;
  is_private: boolean;
  has_file: boolean;
  original_filename: string | null;
  mime_type: string | null;
  size_bytes: number | null;
  author_id: number;
  author_name: string;
  created_at: string;
  updated_at: string;
}
