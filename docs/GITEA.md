# Publishing mods on Gitea for Natsupak

Natsupak can use a Gitea (or Forgejo) server as a mod source next to
Modrinth. Mods from it show up in **Browse** (source "Gitea") and install,
update and lock like any other mod. This page explains how a repository has to
look to be picked up.

The easy way is to let Natsupak do it: in an instance's **Mods** tab, open a
mod's ⋯ menu and choose **Save to Gitea…**. It creates the repo, the topics,
the release and the metadata for you. The rest of this page is for setting a
mod up by hand.

## 1. Connect Natsupak

**Settings → Gitea**:

| Field | Value |
|---|---|
| Server | e.g. `https://gitea.example.com` |
| Topic | the tag that marks mod repos (default `minecraft-mod`) |
| Owner | the user or organisation that uploads go to (optional) |
| Token | a Gitea access token (kept in the system keyring, never in files) |

Public repos work without a token. Token scopes: `read:repository` to see
private repos;
`write:repository` to upload releases; `write:user` to let Natsupak create
repos; `read:user` only when Owner is left empty.

## 2. One repository per mod

- **Topic:** add the configured topic (`minecraft-mod`) to the repo. Repos
  without it are ignored. Any owner works, as long as the token can see
  the repo (private repos included).
- **Name, description, avatar:** the repo's description is the mod's short
  description, the repo avatar is its icon, and the README is its page.
  The owner is shown as the author.
- **Kind:** a repo is a mod unless it also has the topic `resourcepack` or
  `shader`.
- **Loader and Minecraft topics** (used when a release has no metadata
  block, see below): add the loader (`fabric`, `quilt`, `forge`,
  `neoforge`) and every Minecraft version as a topic, e.g. `neoforge`,
  `1.21.1`.
- Other topics show up as categories (e.g. `optimization`, `technology`).

Example topics: `minecraft-mod neoforge 1.21.1 technology`

## 3. One release per version

- Every published release (not a draft) is a version. Newest first, as
  Gitea orders them.
- **Attach the file as a release asset**: a `.jar` for mods, a `.zip` for
  resource and shader packs. If there are several, the one without
  `-sources`, `-dev`, `-api`, `-javadoc` or `-slim` in its name is used.
- **Tag:** the version number (`v1.2.0` is shown as `1.2.0`).
- **Pre-release** flag → beta channel. Natsupak only offers updates on the
  same channel or a more stable one than the installed file.
- The release notes are the changelog.

A release without any matching asset is skipped.

## 4. Optional: the metadata block

For full control, end the release notes with a hidden TOML block. Natsupak
writes it itself on upload; by hand it looks like this:

```
Fixed the crash when opening the config screen.

<!-- natsupak
title = "My Cool Mod"
version_number = "1.2.0"
version_type = "release"          # release, beta or alpha
loaders = ["neoforge"]
game_versions = ["1.21.1"]

[[dependencies]]
project_id = "P7dR8mSH"           # a Modrinth project id, or gitea:owner/repo
dependency_type = "required"      # required, optional, incompatible, embedded

[files."mycoolmod-1.2.0.jar"]
sha1 = "da39a3ee5e6b4b0d3255bfef95601890afd80709"
-->
```

Everything is optional. What the block gives you over topics:

| Key | Without it |
|---|---|
| `title` | the repo name is shown (e.g. `my-cool-mod`) |
| `loaders`, `game_versions` | taken from the repo topics, the same for every release |
| `version_type` | the pre-release flag (beta) or release |
| `dependencies` | none: required mods are not installed with it |
| `files.*.sha1` | computed after download; update checks can't match the file in advance |

Get a SHA-1 with `sha1sum mycoolmod-1.2.0.jar`.

## 5. Check it

In Natsupak: **Browse → source Gitea**. New repos and releases appear within
30 seconds. Install the mod into an instance; it then shows **Up to date**,
and a newer release later shows **Update** in the Mods tab.
