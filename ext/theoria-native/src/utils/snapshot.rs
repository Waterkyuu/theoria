use std::io;
use std::path::Path;

/// Expose shared skills to Claude via a relative link or a directory populated by the snapshot service.
pub(crate) fn create_claude_skill_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("../.agents/skills", path)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(path)
    }
}

/// Unlock only owner writes. Setting readonly to false on Unix would also grant group and world writes.
pub(crate) fn set_writable(permissions: &mut std::fs::Permissions) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(permissions.mode() | 0o200);
    }
    #[cfg(not(unix))]
    permissions.set_readonly(false);
}
