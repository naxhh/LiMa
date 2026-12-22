# Lima Importer privacy policy

Lima Importer is a browser extension that sends 3D model pages from Printables, MakerWorld and
Thingiverse to a Lima server that you run yourself. It has no server of its own.

**The extension's developer collects no data.** There are no accounts, analytics, telemetry,
advertising or crash reporting, and nothing is sent to the developer or to any third party chosen by
the developer.

## What stays in your browser

The extension stores, in the browser's extension storage on your device:

- the address of your Lima server,
- the API token you pasted in the options, for each Lima address (a Lima with accounts needs one; you create it on your Lima's Profile page and can revoke it there at any time),
- your import preferences (which kinds of files to preselect, whether to show notifications),
- the ids of import jobs that are still running, so the popup can resume showing their progress.

Uninstalling the extension deletes all of it.

## What the extension sends, and where

Everything below goes only to **the Lima server address you entered**. You own that server.

- Your API token, in an `Authorization` header with every request, so your Lima knows which account the extension acts for. It is sent only to the address it was saved for.
- The link of the model or collection you ask to import, or the links on a page you are viewing, so
  the server can tell whether it already has them and can read the model's public page.
- Your import choices (selected files and images, cover image, the "keep in sync" option).
- When you import files from MakerWorld or Printables, which only give files to signed-in users, the
  extension reads your own login cookie for that site (`token` on makerworld.com, `auth.access_token`
  on printables.com) and sends it to your Lima server in a request header, so the server can download
  the files on your behalf. The cookie is read only at the moment you start such an import, only
  after you have allowed the extension access to that site, and is not stored by the extension. Your
  Lima server uses it for that import and does not keep it.

The extension does not read or send the content of the pages you browse, your browsing history, or
cookies of any other site.

## Where the permissions are used

- **Site access** (printables.com, makerworld.com, thingiverse.com): to show the "Send to Lima" button
  on model pages and to read the login cookie described above.
- **Access to your Lima address**: requested at setup for that one address, so the extension can talk
  to your server.
- **cookies**: to read the two login cookies above.
- **activeTab**: to read the link of the page you open the popup on.
- **contextMenus**: the "Send link to Lima" right-click item.
- **notifications**: the optional "import finished" notification.
- **alarms**: to resume checking on running imports after the browser has put the extension to sleep.
- **storage**: the settings listed above.

## Other parties

Your Lima server contacts Printables, MakerWorld and Thingiverse to read model pages and download
files. Those sites' own privacy policies apply to that traffic.

## Changes and contact

If this policy changes, the new version is published here and the change is described in the
release notes. Questions: open an issue at https://github.com/naxhh/LiMa/issues.

Last updated: 2026-12-22
