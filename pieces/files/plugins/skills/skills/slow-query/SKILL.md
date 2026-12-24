---
name: slow-query
description: Use when a query of a database is slow, or somebody wants to know which index is missing.
---

Ask the database for its plan, look for the step that reads the most rows, and say which index would avoid it and what it costs to write.
