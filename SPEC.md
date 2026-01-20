# stow-tui

A terminal UI for dotfiles management that wraps GNU Stow and integrates SOPS encryption.

## Philosophy

**Don't reinvent, integrate.** Stow handles symlinks perfectly. SOPS handles encryption perfectly. This tool provides a unified TUI that makes common workflows discoverable and fast.

## Goals

1. **Visualize** - See all stow packages, their files, symlink status, and encrypted files at a glance
2. **Simplify** - One-key actions for common operations (stow, unstow, adopt, edit secrets)
3. **Integrate** - Bridge the gap between stow and sops workflows

## Non-Goals

- Replacing stow (shell out to it)
- Replacing sops (shell out to it)
- Git integration (use git/jj directly)
- Cross-machine sync (that's what git is for)

---

## Reference: Current Setup

This tool is designed around an existing stow + sops workflow. Understanding this setup informs the design.

### Dotfiles Structure

```
~/dotfiles/
├── sops/.sops.yaml              # SOPS config (stowed to ~/.sops.yaml)
├── zsh/
│   ├── .zshrc                   # → symlink → ~/.zshrc
│   ├── .zshenv                  # → symlink → ~/.zshenv
│   └── secrets.env              # 🔒 SOPS encrypted (ENV format)
├── ssh/.ssh/
│   ├── config                   # → symlink → ~/.ssh/config
│   ├── id_ed25519.encrypted     # 🔒 SOPS encrypted (JSON format)
│   └── id_ed25519.pub           # → symlink → ~/.ssh/id_ed25519.pub
├── git/
├── tmux/
├── wezterm/
├── lazygit/
└── ... (20+ packages)
```

### SOPS Configuration

`~/dotfiles/sops/.sops.yaml`:

```yaml
creation_rules:
  # Environment variables and API keys
  - path_regex: zsh/secrets\.env$
    age: age1pu9eskg36npprtn74vwe8hd0m4spyxck6hgfx93u8nxhr2pagagsmwv7d2

  # SSH private keys
  - path_regex: ssh/\.ssh/id_ed25519\.encrypted$
    age: age1pu9eskg36npprtn74vwe8hd0m4spyxck6hgfx93u8nxhr2pagagsmwv7d2

  # Files with locked_ prefix
  - path_regex: locked_.*
    age: age1pu9eskg36npprtn74vwe8hd0m4spyxck6hgfx93u8nxhr2pagagsmwv7d2
```

### Encrypted Files

**`zsh/secrets.env`** - SOPS-encrypted ENV file:
```bash
export OPENAI_API_KEY=ENC[AES256_GCM,data:96v9AMI...]
export ANTHROPIC_API_KEY=ENC[AES256_GCM,data:7pVfN2...]
export GITHUB_TOKEN=ENC[AES256_GCM,data:4ixb0J...]
# ... more API keys
```

**`ssh/.ssh/id_ed25519.encrypted`** - SOPS-encrypted JSON (binary-safe):
```json
{
  "data": "ENC[AES256_GCM,data:KccTfD05...]",
  "sops": { ... }
}
```

### Current Workflows

#### New Machine Bootstrap

1. Restore age key from backup → `~/.config/sops/age/key.txt`
2. Clone dotfiles repo → `~/dotfiles`
3. Stow all packages → `cd ~/dotfiles && stow */`
4. Run `restore-secrets` script to decrypt SSH key and configure apps

**`restore-secrets`** (existing bash script at `~/.local/bin/restore-secrets`):
- Decrypts SSH key: `sops -d ~/dotfiles/ssh/.ssh/id_ed25519.encrypted > ~/.ssh/id_ed25519`
- Extracts tokens from `secrets.env`, configures GitHub CLI keyring and Graphite

#### Editing Secrets

```bash
sops ~/dotfiles/zsh/secrets.env   # Opens decrypted in $EDITOR, auto-encrypts on save
```

#### Shell Startup

`.zshenv` sources `secrets.env` via sops on shell startup to load API keys into environment.

### What stow-tui Provides

A TUI wrapper that makes these workflows visual and discoverable:

1. **See all packages** - which are stowed, which have conflicts
2. **See encrypted files** - detected from `.sops.yaml` rules
3. **One-key operations** - stow, unstow, edit secrets
4. **Run restore-secrets** - trigger the existing script from TUI (or future built-in equivalent)

---

## Features

### Package Management

| Feature | Description | Implementation |
|---------|-------------|----------------|
| List packages | Show all stow packages in dotfiles dir | Read `$DOTFILES/*/` directories |
| Package contents | Tree view of files in selected package | Recursive directory listing |
| Symlink status | Show if files are linked, broken, or conflicting | Check target exists and points to source |
| Stow package | Create symlinks for package | `stow <package>` |
| Unstow package | Remove symlinks for package | `stow -D <package>` |
| Restow package | Unstow then stow (fix conflicts) | `stow -R <package>` |
| Adopt file | Move existing file into package and link | `stow --adopt <package>` |
| Add file | Interactive: select file, choose package, move, stow | File picker + move + stow |

### Secrets Management (SOPS Integration)

| Feature | Description | Implementation |
|---------|-------------|----------------|
| Detect encrypted files | Find files matching `.sops.yaml` rules | Parse `.sops.yaml` path_regex patterns |
| Edit encrypted file | Open in editor with auto-decrypt/encrypt | `sops <file>` |
| View decrypted | Preview decrypted content (redacted) | `sops -d` with value masking |
| Run restore-secrets | Trigger bootstrap script | Shell out to `restore-secrets` |

### Status & Health

| Feature | Description |
|---------|-------------|
| Broken symlinks | Detect and highlight symlinks pointing to missing targets |
| Conflicts | Files that exist in target but aren't symlinks |
| Untracked | Common dotfiles in ~ that aren't managed |
| Age key status | Check if `~/.config/sops/age/key.txt` exists |

### Machine Profiles

Profiles let you define named sets of packages for different machines (work laptop, personal desktop, server).

| Feature | Description | Implementation |
|---------|-------------|----------------|
| Define profiles | Named lists of packages | `.stow-profiles.toml` in dotfiles root |
| List profiles | Show available profiles | Parse config, show in TUI |
| Apply profile | Stow profile packages, unstow others | `stow` / `stow -D` commands |
| Preview changes | Show what will be stowed/unstowed | Diff current state vs profile |

**Config file** (`~/dotfiles/.stow-profiles.toml`):

```toml
[profiles.work]
packages = ["git", "zsh", "ssh", "tmux", "neovim", "wezterm", "slack"]

[profiles.personal]
packages = ["git", "zsh", "ssh", "tmux", "neovim", "wezterm", "gaming", "discord"]

[profiles.server]
packages = ["git", "zsh", "tmux", "neovim"]
```

**How it works:**
- A profile is just a list of package names
- Applying a profile: stow packages in the list, unstow packages not in the list
- No inheritance or complexity - duplicate package names across profiles if needed
- Optional state file (`~/.local/state/stow-tui/profile`) remembers active profile

---

## UI Design

### Main Layout

```
┌─ stow-tui ──────────────────────────────────────────────────────────────┐
│ Packages        │ Files (zsh)      │ Status                             │
│─────────────────│──────────────────│────────────────────────────────────│
│ > zsh           │ > .zshrc         │ ─── zsh ───                        │
│   git           │   .zshenv        │                                    │
│   ssh           │   secrets.env    │ ✓ 3 linked                         │
│   tmux          │                  │ ⚠ 1 conflict                       │
│   wezterm       │                  │                                    │
│   lazygit       │                  │ ─── Conflicts ───                  │
│   oh-my-posh    │                  │   ⚠ .zshrc                         │
│                 │                  │                                    │
├─────────────────┴──────────────────│ ─── Diff: .zshrc ───               │
│ Encrypted Files (2)                │ @@ -1,3 +1,4 @@                    │
│────────────────────────────────────│ +# new line                        │
│ > zsh/secrets.env                  │  existing line                     │
│   ssh/.ssh/id_ed25519.encrypted    │                                    │
├────────────────────────────────────┴────────────────────────────────────┤
│ Packages  [s]tow [u]nstow [r]estow [a]dopt  [Tab] switch  [?] help     │
└─────────────────────────────────────────────────────────────────────────┘
```

**Layout Structure:**
- Status panel extends full height on the right (40% width)
- Packages + Files + Encrypted Files share the left side (60% width)
- Encrypted Files panel sits below Packages and Files columns only

### Panels

1. **Packages Panel** (top-left)
   - List of stow package directories
   - Highlight selected
   - Icons for status (✓ fully stowed, ◐ partial, ○ unstowed, ⚠ conflicts)

2. **Files Panel** (top-center)
   - Contents of selected package
   - Tree view with indentation
   - Status indicators per file

3. **Status Panel** (right, full height)
   - Package summary: counts of linked, not linked, conflicts, broken
   - Lists of files needing attention (conflicts, not linked)
   - Diff preview when a conflict file is selected
   - Scrollable with j/k or PgUp/PgDn when focused

4. **Encrypted Files Panel** (bottom-left, under Packages and Files)
   - List of encrypted files detected from `.sops.yaml`
   - Quick actions (edit with sops, run restore-secrets)

5. **Status Bar** (footer)
   - Current focus indicator
   - Context-sensitive keybindings

### File Status Icons

| Icon | Meaning |
|------|---------|
| ✓ | Correctly symlinked |
| ✗ | Not linked (unstowed) |
| ⚠ | Conflict (file exists but not symlink) |
| 🔗 | Broken symlink |
| 🔒 | SOPS encrypted |
| 📁 | Directory |

### Color Scheme

- Use terminal colors (respects user theme)
- Green: healthy/linked
- Yellow: warnings/stale cache
- Red: errors/broken/conflicts
- Cyan: encrypted files
- Dim: unstowed/inactive

---

## Architecture

```
stow-tui/
├── Cargo.toml
├── src/
│   ├── main.rs              # Entry point, CLI args
│   ├── app.rs               # Application state and event loop
│   ├── config.rs            # Configuration (dotfiles path, etc.)
│   ├── tui.rs               # Terminal setup/teardown
│   ├── ui/
│   │   ├── mod.rs
│   │   ├── layout.rs        # Main layout composition
│   │   ├── packages.rs      # Packages panel
│   │   ├── files.rs         # Files panel
│   │   ├── secrets.rs       # Secrets panel
│   │   └── help.rs          # Help overlay
│   ├── stow/
│   │   ├── mod.rs
│   │   ├── package.rs       # Package discovery and representation
│   │   ├── symlink.rs       # Symlink status checking
│   │   └── commands.rs      # Stow command execution
│   ├── sops/
│   │   ├── mod.rs
│   │   ├── config.rs        # Parse .sops.yaml
│   │   ├── detect.rs        # Find encrypted files
│   │   ├── cache.rs         # Cache management
│   │   └── commands.rs      # SOPS command execution
│   └── utils/
│       ├── mod.rs
│       └── fs.rs            # File system helpers
└── tests/
    └── integration_test.rs
```

### Core Types

```rust
/// A stow package (directory in dotfiles repo)
struct Package {
    name: String,
    path: PathBuf,
    files: Vec<PackageFile>,
    status: PackageStatus,
}

enum PackageStatus {
    FullyStowed,
    PartiallyStowed,
    Unstowed,
    Conflicts,
}

/// A file within a package
struct PackageFile {
    relative_path: PathBuf,  // path relative to package root
    source: PathBuf,         // absolute path in dotfiles
    target: PathBuf,         // where it would be symlinked (e.g., ~/.zshrc)
    status: FileStatus,
    encrypted: bool,
}

enum FileStatus {
    Linked,           // symlink exists and points to source
    NotLinked,        // no symlink at target
    Conflict,         // file exists at target but isn't a symlink
    BrokenLink,       // symlink exists but points to wrong/missing location
}

/// An encrypted file tracked by SOPS
struct EncryptedFile {
    source: PathBuf,           // encrypted file in dotfiles (relative to dotfiles root)
    absolute_path: PathBuf,    // full path to encrypted file
}

/// Application state
struct App {
    packages: Vec<Package>,
    encrypted_files: Vec<EncryptedFile>,
    selected_package: usize,
    selected_file: usize,
    focus: Focus,
    dotfiles_path: PathBuf,
}

enum Focus {
    Packages,
    Files,
    EncryptedFiles,
    Profiles,
}

/// A machine profile (named set of packages)
struct Profile {
    name: String,
    packages: Vec<String>,
}

/// Profile configuration
struct ProfilesConfig {
    profiles: HashMap<String, Profile>,
    active_profile: Option<String>,
}
```

---

## Configuration

### Default Paths

| Setting | Default | Environment Override |
|---------|---------|---------------------|
| Dotfiles directory | `~/dotfiles` | `$DOTFILES` |
| SOPS age key | `~/.config/sops/age/key.txt` | `$SOPS_AGE_KEY_FILE` |
| Target directory | `~` | `$HOME` |
| restore-secrets script | `~/.local/bin/restore-secrets` | - |

### Optional Config File

`~/.config/stow-tui/config.toml`:

```toml
dotfiles_path = "~/dotfiles"
restore_secrets_script = "~/.local/bin/restore-secrets"

# Files to suggest when running "Add file"
[suggestions]
common_dotfiles = [
    ".bashrc",
    ".zshrc",
    ".vimrc",
    ".tmux.conf",
    ".gitconfig",
]

# Package-specific settings
[packages.ssh]
# Don't show these in the UI (handled specially)
hidden_files = [".ssh/known_hosts"]
```

---

## Key Bindings

### Global

| Key | Action |
|-----|--------|
| `q` / `Ctrl+c` | Quit |
| `?` | Show help |
| `Tab` | Cycle focus between panels |
| `j` / `↓` | Move down (scroll diff when Status focused) |
| `k` / `↑` | Move up (scroll diff when Status focused) |
| `←` | Move focus: Files → Packages |
| `→` | Move focus: Packages → Files |
| `PgUp` / `PgDn` | Scroll diff preview (always works) |
| `Enter` | Select / Expand |
| `Esc` | Return to Packages panel |

### Packages Panel

| Key | Action |
|-----|--------|
| `s` | Stow selected package |
| `u` | Unstow selected package |
| `r` | Restow selected package |
| `a` | Adopt (move conflicting files into package) |
| `A` | Add new file to package |

### Files Panel

| Key | Action |
|-----|--------|
| `e` | Edit file (opens in `$EDITOR`) |
| `E` | Edit with sops (if encrypted) |
| `v` | View file contents |
| `y` | Yank (copy) file path |

### Encrypted Files Panel

| Key | Action |
|-----|--------|
| `E` | Edit selected with sops |
| `V` | View decrypted (redacted preview) |
| `R` | Run restore-secrets script |

### Profiles

| Key | Action |
|-----|--------|
| `P` | Open profiles panel |
| `Enter` | Apply selected profile |
| `p` | Preview changes before applying |

---

## Dependencies

```toml
[dependencies]
ratatui = "0.29"
crossterm = "0.28"
clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
toml = "0.8"
dirs = "5"
walkdir = "2"
regex = "1"
color-eyre = "0.6"  # error handling

[dev-dependencies]
tempfile = "3"
assert_cmd = "2"
```

### External Dependencies (runtime)

- `stow` - GNU Stow (required)
- `sops` - Mozilla SOPS (required for secrets features)
- `age` - Age encryption (required for secrets features)

---

## Implementation Phases

### Phase 1: Core TUI + Package Viewing ✓

- [x] Project scaffold (cargo init, deps)
- [x] Basic ratatui setup (terminal init, event loop)
- [x] Package discovery (read dotfiles dir)
- [x] Packages panel (list, navigate)
- [x] Files panel (tree view of package contents)
- [x] Symlink status detection
- [x] Status indicators

**Deliverable:** Read-only viewer of stow packages and their status

### Phase 2: Stow Operations ✓

- [x] Stow command execution
- [x] Unstow command execution
- [x] Restow command execution
- [x] Operation feedback (success/error messages)
- [x] Confirmation dialogs for destructive operations (unstow, restow, adopt)
- [x] Refresh after operations

**Deliverable:** Can stow/unstow packages from TUI

### Phase 3: SOPS Integration ✓

- [x] Parse `.sops.yaml` to find encryption rules
- [x] Detect encrypted files in packages
- [x] Encrypted files panel UI
- [x] Edit with sops (`sops <file>`) - `E` key in Encrypted Files panel
- [x] View decrypted (redacted preview) - `V` key in Encrypted Files panel
- [x] Run restore-secrets script - `R` key in Encrypted Files panel

**Deliverable:** Secrets visibility and editing from TUI

### Phase 4: Add/Adopt Workflow ✓

- [x] File picker dialog
- [x] Adopt existing file (`stow --adopt`)
- [x] Add new file (move to package + stow)
- [x] Choose target package dialog

**Deliverable:** Can add new files to dotfiles management

### Phase 5: Polish ✓

- [x] Help overlay (`?`)
- [x] Config file support (CLI args: --dotfiles, --target)
- [x] Error handling with color-eyre
- [x] Broken symlink detection
- [x] Conflict detection with diff preview
- [x] Conflict resolution helpers
- [x] Mouse support

**Additional features implemented:**
- [x] Left/right arrow navigation between Packages and Files
- [x] Status panel with package summary (linked, not linked, conflicts, broken counts)
- [x] Scrollable diff preview in Status panel
- [x] Full-height Status panel layout
- [x] First-run setup with auto-discovery
- [x] Interactive path input with tab completion

**Deliverable:** Production-ready tool

### Phase 6: Reverse Detection (Unmanaged Files)

- [ ] Define common config locations to scan (`~/.config/`, `~/.*`, etc.)
- [ ] Detect files in target that aren't symlinks to dotfiles
- [ ] Show "Unmanaged Files" section in Status panel or new panel
- [ ] Filter out noise (caches, generated files, etc.)
- [ ] "Add to dotfiles" action: move file to package + stow

**Use case:** Find `~/.config/starship.toml` that exists but isn't symlinked from dotfiles

**Deliverable:** Discover and adopt orphaned config files

### Phase 7: Machine Profiles

- [ ] Parse `.stow-profiles.toml` config
- [ ] Profiles panel UI (`P` to open)
- [ ] Preview changes before applying
- [ ] Apply profile (stow/unstow packages)
- [ ] Track active profile in state file

**Deliverable:** Can switch between machine profiles

---

## Example Workflows

### New Machine Setup

1. Restore age key from backup
2. Clone dotfiles repo
3. Run `stow-tui`
4. See all packages listed
5. Press `s` to stow each desired package (or select all)
6. Navigate to Encrypted Files panel, press `R` to run restore-secrets
7. Done - dotfiles linked, secrets decrypted

### Add New Config File

1. Install new tool, configure it (e.g., `~/.config/starship.toml`)
2. Run `stow-tui`
3. Navigate to appropriate package (or create new one)
4. Press `A` to add file
5. Select `~/.config/starship.toml` in file picker
6. File moved to package, symlink created

### Edit Secrets

1. Run `stow-tui`
2. Navigate to Encrypted Files panel
3. Select `secrets.env`
4. Press `E` to edit with sops
5. Editor opens with decrypted content
6. Save and close - auto re-encrypted by sops

### Check Dotfiles Status

1. Run `stow-tui`
2. See all packages with status indicators
3. Quickly identify broken symlinks (🔗) or conflicts (⚠)
4. Press `r` to restow and fix issues

### Switch Machine Profile

1. Run `stow-tui`
2. Press `P` to open profiles panel
3. Select "work" profile
4. Press `p` to preview: will unstow `gaming`, `discord`; will stow `slack`
5. Press `Enter` to apply
6. Done - work packages stowed, personal packages unstowed

---

## Future Considerations

- **Secrets caching**: Decrypt secrets to cache file to speed up shell startup (avoid `sops -d` on every shell). Would require shell config changes to source cached file instead of calling sops.
- **Built-in restore-secrets**: Replace external script with built-in functionality (keyring integration, token extraction)
- **Dry-run mode**: Preview what stow would do
- **Diff view**: Show changes between source and target
- **Backup management**: View/restore stow backups
- **Package templates**: Scaffold new packages with common structures
- **Nushell/fish support**: Shell-specific secrets loading (currently zsh-focused)
- **Profile inheritance**: Allow profiles to extend other profiles (e.g., `work` extends `base`)
