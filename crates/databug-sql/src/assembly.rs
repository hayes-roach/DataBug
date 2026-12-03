//! SQL Server CLR assemblies: `CREATE ASSEMBLY` for *New assembly…* and the
//! `ALTER` statements behind an assembly's *Properties…* (owner and
//! permission set; the name and the file can't change there).

use databug_core::Dialect;

/// What the assembly's code may do. SSMS calls `UNSAFE` "Unrestricted".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionSet {
    Safe,
    ExternalAccess,
    Unsafe,
}

impl PermissionSet {
    pub const ALL: [PermissionSet; 3] = [PermissionSet::Safe, PermissionSet::ExternalAccess, PermissionSet::Unsafe];

    pub fn label(self) -> &'static str {
        match self {
            PermissionSet::Safe => "Safe",
            PermissionSet::ExternalAccess => "External access",
            PermissionSet::Unsafe => "Unrestricted",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            PermissionSet::Safe => "Computation and local data only (the default).",
            PermissionSet::ExternalAccess => "Also files, the network and the registry.",
            PermissionSet::Unsafe => "Anything, unmanaged code included.",
        }
    }

    pub fn sql(self) -> &'static str {
        match self {
            PermissionSet::Safe => "SAFE",
            PermissionSet::ExternalAccess => "EXTERNAL_ACCESS",
            PermissionSet::Unsafe => "UNSAFE",
        }
    }

    /// From `sys.assemblies.permission_set_desc` ("SAFE_ACCESS",
    /// "EXTERNAL_ACCESS", "UNSAFE_ACCESS"), or the explorer's "safe access".
    pub fn parse(s: &str) -> Option<PermissionSet> {
        let s = s.to_ascii_uppercase().replace(' ', "_");
        if s.starts_with("SAFE") {
            Some(PermissionSet::Safe)
        } else if s.starts_with("EXTERNAL") {
            Some(PermissionSet::ExternalAccess)
        } else if s.starts_with("UNSAFE") {
            Some(PermissionSet::Unsafe)
        } else {
            None
        }
    }
}

/// `CREATE ASSEMBLY name AUTHORIZATION owner FROM 'path' WITH PERMISSION_SET = …`.
/// The path is read by the server, so it's a path on the server or a share
/// it can reach. An empty owner leaves it to the server (the current user).
pub fn create(name: &str, owner: &str, path: &str, perm: PermissionSet) -> String {
    let d = Dialect::MsSql;
    let auth = if owner.trim().is_empty() { String::new() } else { format!("\nAUTHORIZATION {}", d.quote_ident(owner.trim())) };
    format!("CREATE ASSEMBLY {}{auth}\nFROM {}\nWITH PERMISSION_SET = {};", d.quote_ident(name.trim()), quote_n(path.trim()), perm.sql())
}

/// The statements that change an assembly's owner and permission set, only
/// for what differs.
pub fn alter(name: &str, old_owner: &str, owner: &str, old_perm: Option<PermissionSet>, perm: PermissionSet) -> Vec<String> {
    let d = Dialect::MsSql;
    let q = d.quote_ident(name);
    let mut out = Vec::new();
    if !owner.trim().is_empty() && !owner.trim().eq_ignore_ascii_case(old_owner.trim()) {
        out.push(format!("ALTER AUTHORIZATION ON ASSEMBLY::{q} TO {};", d.quote_ident(owner.trim())));
    }
    if old_perm != Some(perm) {
        out.push(format!("ALTER ASSEMBLY {q} WITH PERMISSION_SET = {};", perm.sql()));
    }
    out
}

fn quote_n(s: &str) -> String {
    format!("N'{}'", s.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_alter() {
        assert_eq!(create("Tools", "dbo", r"C:\clr\Tools.dll", PermissionSet::ExternalAccess), "CREATE ASSEMBLY Tools\nAUTHORIZATION dbo\nFROM N'C:\\clr\\Tools.dll'\nWITH PERMISSION_SET = EXTERNAL_ACCESS;");
        assert_eq!(create("My Tools", "", r"\\srv\o'brien\t.dll", PermissionSet::Safe), "CREATE ASSEMBLY [My Tools]\nFROM N'\\\\srv\\o''brien\\t.dll'\nWITH PERMISSION_SET = SAFE;");
        assert!(alter("Tools", "dbo", "DBO", Some(PermissionSet::Safe), PermissionSet::Safe).is_empty());
        assert_eq!(alter("Tools", "dbo", "app_owner", Some(PermissionSet::Safe), PermissionSet::Unsafe), vec!["ALTER AUTHORIZATION ON ASSEMBLY::Tools TO app_owner;", "ALTER ASSEMBLY Tools WITH PERMISSION_SET = UNSAFE;"]);
        assert_eq!(PermissionSet::parse("external access"), Some(PermissionSet::ExternalAccess));
        assert_eq!(PermissionSet::parse("SAFE_ACCESS"), Some(PermissionSet::Safe));
        assert_eq!(PermissionSet::parse("unsafe access"), Some(PermissionSet::Unsafe));
    }
}
