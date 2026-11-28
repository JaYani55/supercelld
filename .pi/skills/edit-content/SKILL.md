---
name: edit-content
description: Use for text, page, and blog post edits. Updates content only inside src/content/ or Markdown files per the system guardrails — never components, layouts, or config.
---

# Skill: Edit Site Content

Use this skill when the user asks to change text, add a page, or update a blog post.

## Execution Steps:
1. Read `knowledge_base/01_Ontology/ONTOLOGY.md` and `src/content/config.ts` to confirm the content schema.
2. Locate the relevant Markdown entry under `src/content/` (or create one matching the schema).
3. Apply the copy edit, keeping all existing frontmatter fields intact.
4. Do not modify components, layouts, styles, or config files for text edits.
5. Run `npm run build` to verify the site still builds cleanly.
6. Summarize the change in 2-3 plain-English bullet points.