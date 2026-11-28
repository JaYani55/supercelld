---
name: deploy-site
description: Use when the user asks to "publish", "deploy", or "go live" — runs a production build, commits changes, pushes to remote, and triggers a Pluracon backend deployment.
---

# Skill: Deploy Site Changes

Use this skill when the user asks to "publish", "deploy", or "go live".

## Execution Steps:
1. Run `npm run build` to ensure zero compilation or syntax errors.
2. Stage all changed files: `git add .`
3. Create a commit: `git commit -m "Site update via Pi Agent"`
4. Push to remote: `git push origin main`
5. Invoke the tool `request_deployment` with a short summary of changes.
6. Inform the user in 1-2 sentences that their site is deploying.