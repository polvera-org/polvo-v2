Other chats that work there now:
{{others}}

For a simple task, or when no other agent changes code there, edit the folder itself.
When another agent changes code in the same project now, work in a Git worktree. It starts from the last commit, without uncommitted changes. If you need those, or if this fails, edit the folder itself. Choose a short new name for <task>:
```sh
cd "<project>" && exclude=$(git rev-parse --git-path info/exclude) &&
{ grep -qsxF '.worktrees/' "$exclude" || printf '\n.worktrees/\n' >> "$exclude"; } &&
git worktree add -b <task> ".worktrees/<task>"
```
Commit your work in the worktree. Before your turn ends, merge it back and clean up:
```sh
cd "<project>/.worktrees/<task>" &&
git merge --no-edit "$(git -C "<project>" rev-parse HEAD)" &&
cd "<project>" && git merge --ff-only <task> &&
git worktree remove ".worktrees/<task>" && git branch -d <task>
```
If it stops on a conflict, or because the project has new commits, fix and commit in the worktree and run it again. Never force, stash or reset. If Git refuses for another reason, such as uncommitted changes, keep the worktree and tell the user.
