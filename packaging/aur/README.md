# Berang on Arch and Omarchy

`berang-git` builds the GPUI app from Berang's main branch with the Rust toolchain pinned in
`app/rust-toolchain.toml`. The app downloads its voice on first launch. A versioned `berang` package can follow
once Berang publishes Linux releases.

## Build and install

From this directory, run `makepkg -si`. When pacman asks for an `onnxruntime` provider, pick `onnxruntime-cpu`
unless you already use a GPU build. Start **Berang** from your launcher. If the player cannot open, install
the [Vulkan driver for your GPU](https://wiki.archlinux.org/title/Vulkan#Installation).

To start Berang when you log in, run `systemctl --user enable berang.service`. To start it now too, add `--now`.
Run `systemctl --user disable --now berang.service` to turn off login startup.

Once the package is listed on the AUR, use `yay -S berang-git` to install it and `yay -Syu --devel` to update it.
For a manual build, pull this repository and run `makepkg -si` again. Pacman installs the new package.

## Publish to the AUR

Sign in to the AUR and add your SSH public key to your account. From the root of your Berang checkout, run:

```sh
git clone ssh://aur@aur.archlinux.org/berang-git.git ../berang-git
cp packaging/aur/{PKGBUILD,berang.service,org.berang.Berang.desktop,org.berang.Berang.png} ../berang-git/
cd ../berang-git
makepkg -s
namcap PKGBUILD berang-git-*.pkg.tar.zst
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO berang.service org.berang.Berang.desktop org.berang.Berang.png
git commit -m 'Add berang-git'
git push origin HEAD:master
```

For a packaging update, pull the AUR checkout and copy the changed files. If `pkgver` stays the same, increment
`pkgrel`. If `pkgver` changes, set `pkgrel=1`. Rebuild, run namcap, regenerate `.SRCINFO`, and commit and push
the changed files. Commits to Berang's main branch reach users through the AUR helper's development-package update
check. They need no new AUR commit.
