# Mistakes

Newest first. What happened, root cause, prevention.

## 2026-12-14: overwrote .gitignore

**What happened.** While scaffolding the Cargo workspace, `.gitignore` was written with
`cat >`, replacing the existing 149-line file with two lines (`target/`, `node_modules/`).

**Root cause.** The directory was listed with `ls -R`, which does not show dotfiles, so the
existing `.gitignore` was not seen before writing.

**Prevention.** List with `ls -a` before creating a file. Append to configuration files
(`>>`, or an edit) rather than writing them whole, unless the file is known not to exist.
