---
name: change-theme
description: Use when the user asks to change colors, fonts, or visual styling. Updates theme variables in src/styles/global.css and brand values in knowledge_base/00_CORE/CORE.md.
---

# Skill: Change Site Theme

Use this skill when the user asks to change colors, fonts, or the look of the site.

## Execution Steps:
1. Read `knowledge_base/00_CORE/CORE.md` to confirm current brand values.
2. Map the requested colors/fonts to the theme variables in `src/styles/global.css`.
3. Update `knowledge_base/00_CORE/CORE.md` with the new brand values.
4. Check `knowledge_base/02_Components/COMPONENTS.md` to confirm which components rely on theme variables.
5. Run `npm run build` to verify the site still builds cleanly.
6. Summarize the visual change in 2-3 plain-English bullet points.