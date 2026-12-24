# opendefocus-update

Looks for a newer OpenDefocus release on GitHub. The plugin, the command-line renderer and the viewer use it to show a notice; it never downloads or installs anything. Every failure is silent.

Setting the environment variable `OPENDEFOCUS_NO_UPDATE_CHECK` turns the check off; no request is made then.
