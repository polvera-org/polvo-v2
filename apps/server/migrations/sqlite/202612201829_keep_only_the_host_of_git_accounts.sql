-- Older builds kept the host as it was typed. `https://github.com/org` becomes `github.com`.
UPDATE space_git_auth SET provider_host = lower(trim(provider_host));
UPDATE space_git_auth
SET provider_host = substr(provider_host, instr(provider_host, '://') + 3)
WHERE instr(provider_host, '://') > 0;
UPDATE space_git_auth
SET provider_host = substr(provider_host, 1, instr(provider_host, '/') - 1)
WHERE instr(provider_host, '/') > 0;
