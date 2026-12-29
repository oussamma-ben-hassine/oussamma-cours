# Oussama Cours (`cours.oussamma.tn`)

Application **standalone** auto-hébergée (Rust `Axum` + SQLite WAL + React/TypeScript/Vite) pour la **gestion de cours collaboratifs**, prête pour un déploiement VPS via **Docker / Coolify**.

## Fonctionnalités

- **Multi-utilisateurs** : inscription et connexion sécurisées (**Argon2id** + JWT). Le premier compte créé devient `admin`.
- **Gestion de cours** : création, édition, suppression, recherche temps réel, filtrage par catégorie et niveau.
- **Séances organisées par date** : chaque cours contient plusieurs séances classées chronologiquement (`date`, `titre`, `durée`, `résumé`).
- **Vidéos & Documents** : téléversement multi-fichiers (glisser-déposer), **streaming vidéo HTTP Range (`206 Partial Content`)**, lecteur vidéo HTML5 intégré, aperçu PDF / images / texte / Markdown, téléchargement direct.
- **Notes partagées & téléchargeables** : rédaction de notes Markdown directement dans chaque séance **et** téléversement de fichiers de notes (`.pdf`, `.md`, `.txt`, `.docx`, etc.), téléchargement en un clic (fichier original ou export `.md`).
- **Thèmes écosystème `oussamma.tn`** : synchronisation automatique avec `OUSSAMMA_BASE_URL/api/bootstrap` et sélecteur intégré (`obsidian-brass`, `mediterranean-day`, `terminal-emerald`, `sand-espresso`, `wavex-dark`, `wavex-light`).

## Déploiement VPS (Docker / Coolify)

1. Créez un nouveau service Docker Compose (ou Dockerfile) dans Coolify pointant vers ce dépôt.
2. Configurez les variables d'environnement (voir `.env.example`), notamment un `JWT_SECRET` fort.
3. Montez le volume persistant sur `/app/data` (contient `cours.db` et le dossier `files/`).
4. Exposez le port `8102` derrière votre reverse proxy HTTPS (ex: `https://cours.oussamma.tn`).

### Lancement rapide via Docker Compose

```bash
cp .env.example .env
# Modifiez JWT_SECRET dans .env
docker compose up -d --build
```

## Développement local

```bash
# 1. Frontend
cd frontend && npm install && npm run build

# 2. Backend (sert l'API + le frontend sur http://localhost:8102)
cd ../backend
DATABASE_PATH=../data/cours.db STORAGE_PATH=../data/files SEED_DEMO=true cargo run
```
