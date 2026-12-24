# <i class="fa-solid fa-wrench"></i> Installation

Download the installer for your system from the [latest release](https://github.com/opendefocus/opendefocus/releases/latest) on GitHub, then **restart your host**. A host that is already running does not see a new plugin.

| System | Download | Installs to |
| --- | --- | --- |
| Linux | `OpenDefocus-OFX-<version>-linux-<arch>.tar.gz` | `/usr/OFX/Plugins` |
| macOS | `OpenDefocus-OFX-<version>-macos-<arch>.pkg` | `/Library/OFX/Plugins` |
| Windows | `OpenDefocus-OFX-<version>-windows-x86_64-setup.exe` | `%LOCALAPPDATA%\Programs\Common\OFX\Plugins` (your user, default) or `%CommonProgramFiles%\OFX\Plugins` (all users) |

`<arch>` is `x86_64` or `aarch64` on Linux, and `arm64` (Apple silicon) or `x86_64` (Intel) on macOS.

**Linux:** extract the archive and run `./install.sh` (use `--prefix DIR` for another location). The folder also contains `uninstall.sh`.

**macOS:** open the `.pkg` and follow the installer. The package is not signed, so the first time macOS says it cannot verify the package. Click **Done**, open **System Settings > Privacy & Security**, click **Open Anyway** next to the message about the package and confirm. On macOS 14 and earlier, Control-click the package and choose **Open** instead. You can also install it from Terminal, which skips that step:

```sh
sudo installer -pkg OpenDefocus-OFX-<version>-macos-<arch>.pkg -target /
```

To uninstall, remove the bundle and the package receipt:

```sh
sudo rm -rf /Library/OFX/Plugins/OpenDefocus.ofx.bundle
sudo pkgutil --forget org.opendefocus.OpenDefocus.ofx
```

**Windows:** run the setup `.exe`. The installer is not signed yet, so Windows SmartScreen shows "Windows protected your PC". Click **More info**, then **Run anyway**. Choose **Install for me only** to install without administrator rights: the plugin goes into your user profile, and the installer adds that folder to your `OFX_PLUGIN_PATH` so hosts find it. Choose **Install for all users** to install into `%CommonProgramFiles%\OFX\Plugins`, which needs administrator rights; use that for a host that does not read `OFX_PLUGIN_PATH`. Uninstall it from **Settings > Apps**.

Each download has a matching `.sha256` file to verify it.

> [!IMPORTANT]
> The plugin renders on the GPU (through WGPU). The machine needs a GPU, or on Linux a software Vulkan driver such as Mesa lavapipe.

See [Nuke, Natron and Resolve](./hosts.md) for using the plugin in a host. To build from source, including the CLI and viewer, see the [building guide](./developer/building.md).

## Updating

When a newer release is out, the node shows it on the **Defocus** page, with what is new and an **Install update** button. The button downloads the release for your system, checks its SHA-256 checksum and installs it. On Linux it replaces the bundle in place, which needs write access to the plugin folder. On Windows, an install for your user updates silently, without prompts; an install for all users opens the installer. On macOS it opens the installer. Restart the host to load the new version.

The plugin checks GitHub once, in the background, when the host loads it, and never in batch or render-farm mode. The command-line renderer and the viewer look at most once a day and show a line with a link; the command line only does so in a terminal. To turn all of these checks off, for example on studio machines, set the environment variable `OPENDEFOCUS_NO_UPDATE_CHECK` to any value.
