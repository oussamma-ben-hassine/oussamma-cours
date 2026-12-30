import { useState, type FormEvent } from 'react';
import { GraduationCap } from 'lucide-react';
import { api, setToken } from '../api';
import { LanguageSelect, useI18n } from '../i18n';
import type { User } from '../types';

interface Props {
  allowRegistration: boolean;
  localAuthEnabled: boolean;
  ssoEnabled: boolean;
  ssoError?: string;
  onAuth: (user: User) => void;
}

export function AuthView({
  allowRegistration,
  localAuthEnabled,
  ssoEnabled,
  ssoError,
  onAuth,
}: Props) {
  const { t } = useI18n();
  const [mode, setMode] = useState<'login' | 'register'>('login');
  const [email, setEmail] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState(ssoError || '');
  const [loading, setLoading] = useState(false);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError('');
    setLoading(true);
    try {
      const res =
        mode === 'login'
          ? await api.login({ email, password })
          : await api.register({ email, display_name: displayName, password });
      setToken(res.token);
      onAuth(res.user);
    } catch (err) {
      setError(err instanceof Error ? err.message : t('authError'));
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="auth-page">
      <div className="auth-card">
        <div className="auth-lang-bar">
          <LanguageSelect />
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: '0.8rem' }}>
          <div className="brand-mark" style={{ width: 44, height: 44 }}>
            <GraduationCap size={24} />
          </div>
          <div>
            <h1 style={{ fontSize: '1.35rem' }}>{t('appName')}</h1>
            <p style={{ fontSize: '0.84rem', color: 'var(--text-secondary)' }}>
              {t('authTagline')}
            </p>
          </div>
        </div>

        {ssoEnabled && (
          <div style={{ marginTop: '1.4rem' }}>
            <a
              href="/api/auth/sso/oussamma/start"
              className="btn btn-primary"
              style={{ width: '100%', padding: '0.72rem', fontSize: '0.92rem' }}
            >
              {t('ssoButton')}
            </a>
            {localAuthEnabled && (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '0.75rem',
                  margin: '1.15rem 0 0',
                  color: 'var(--text-muted)',
                  fontSize: '0.78rem',
                }}
              >
                <span style={{ flex: 1, height: 1, background: 'var(--border-subtle)' }} />
                <span>{t('orLocal')}</span>
                <span style={{ flex: 1, height: 1, background: 'var(--border-subtle)' }} />
              </div>
            )}
          </div>
        )}

        {error && (
          <div className="alert-error" style={{ marginTop: '1rem' }}>
            {error}
          </div>
        )}

        {!localAuthEnabled ? (
          <p
            style={{
              fontSize: '0.82rem',
              color: 'var(--text-muted)',
              marginTop: '1rem',
              textAlign: 'center',
            }}
          >
            {t('localDisabledNote')}
          </p>
        ) : (
          <>
            {allowRegistration && (
              <div className="auth-tabs" role="tablist">
                <button
                  type="button"
                  className={`auth-tab ${mode === 'login' ? 'active' : ''}`}
                  onClick={() => {
                    setMode('login');
                    setError('');
                  }}
                >
                  {t('loginTab')}
                </button>
                <button
                  type="button"
                  className={`auth-tab ${mode === 'register' ? 'active' : ''}`}
                  onClick={() => {
                    setMode('register');
                    setError('');
                  }}
                >
                  {t('registerTab')}
                </button>
              </div>
            )}

            <form onSubmit={handleSubmit} style={{ marginTop: allowRegistration ? 0 : '1.4rem' }}>
              {mode === 'register' && (
                <div className="form-group">
                  <label htmlFor="auth-name">{t('fullName')}</label>
                  <input
                    id="auth-name"
                    className="form-control"
                    type="text"
                    placeholder={t('fullNamePlaceholder')}
                    value={displayName}
                    onChange={(e) => setDisplayName(e.target.value)}
                    required
                  />
                </div>
              )}

              <div className="form-group">
                <label htmlFor="auth-email">{t('email')}</label>
                <input
                  id="auth-email"
                  className="form-control"
                  type="email"
                  placeholder={t('emailPlaceholder')}
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  required
                />
              </div>

              <div className="form-group">
                <label htmlFor="auth-password">{t('password')}</label>
                <input
                  id="auth-password"
                  className="form-control"
                  type="password"
                  placeholder="••••••••"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  required
                  minLength={mode === 'register' ? 6 : 1}
                />
              </div>

              <button
                id="auth-submit"
                type="submit"
                className="btn btn-primary"
                style={{ width: '100%', padding: '0.7rem' }}
                disabled={loading}
              >
                {loading
                  ? t('pleaseWait')
                  : mode === 'login'
                    ? t('signIn')
                    : t('createAccount')}
              </button>
            </form>

            {mode === 'register' && (
              <p
                style={{
                  fontSize: '0.77rem',
                  color: 'var(--text-muted)',
                  marginTop: '0.9rem',
                  textAlign: 'center',
                }}
              >
                {t('firstUserHint')}
              </p>
            )}
          </>
        )}
      </div>
    </div>
  );
}
