# Chrome Web Store listing

Everything to paste into the developer dashboard (https://chrome.google.com/webstore/devconsole).
Images are in this folder.

## Store listing tab

**Name**: Lima Importer

**Summary** (max 132 characters):
Send 3D models from Printables, MakerWorld and Thingiverse to your own Lima library in one click.

**Category**: Productivity  
**Language**: English

**Description**:

```
Lima Importer sends 3D models from Printables, MakerWorld and Thingiverse to your own Lima server.

Lima is a self-hosted library for 3D printing projects (https://github.com/naxhh/LiMa). This extension is the quickest way to fill it: open a model page, click the toolbar icon, pick what you want and import. The download runs on your Lima server, so you can close the tab.

• Import a model with the files and images you choose, and pick the cover image.
• Import a whole collection, and optionally keep it in sync with the site.
• Already have the model? The extension tells you and can update that project instead of making a copy.
• A "Send to Lima" button on model pages and a "Send link to Lima" right-click item.
• Optional notification when an import ends.

Works with your own sign-in. MakerWorld and Printables only give files to signed-in users, so the extension passes your login on those sites to your Lima server for the import. Nothing is sent anywhere else.

Requires a running Lima server (version 0.3.0 or newer). A Lima with accounts (0.4.0 and newer) needs an API token: create one on your Profile page in Lima and paste it in the extension's options. The extension has no server of its own, collects no data and has no analytics. Privacy policy: https://github.com/naxhh/LiMa/blob/main/extension/PRIVACY.md

Open source: https://github.com/naxhh/LiMa/tree/main/extension
```

**Icon** (128×128): `icon-128.png`  
**Screenshots** (1280×800, up to 5): everything in `screenshots/`, in numbered order  
**Small promo tile** (440×280): `promo-small-440x280.png`  
**Marquee promo tile** (1400×560, optional): `promo-marquee-1400x560.png`  
**Homepage URL**: https://github.com/naxhh/LiMa  
**Support URL**: https://github.com/naxhh/LiMa/issues

## Privacy tab

**Single purpose**:

```
Send 3D model pages from Printables, MakerWorld and Thingiverse to the user's own Lima server to import them into a self-hosted 3D print library.
```

**Permission justifications** (one field per permission):

| Permission | Justification |
|---|---|
| `storage` | Saves the user's Lima server address, import preferences and the ids of running imports. |
| `cookies` | Reads the user's own login cookie on makerworld.com (`token`) and printables.com (`auth.access_token`) when they import files, because those sites only give files to signed-in users. The value is passed to the user's own Lima server for that import and is not stored by the extension. No other cookies are read. |
| `activeTab` | Reads the address of the page the user opens the popup on, to know which model to import. |
| `contextMenus` | Adds the "Send link to Lima" right-click item on links and pages. |
| `notifications` | Optional notification when an import finishes or fails. |
| `alarms` | Resumes checking the progress of running imports after the browser suspends the extension's background worker. |
| Host permissions (`makerworld.com`, `printables.com`, `thingiverse.com`) | Shows the "Send to Lima" button on model pages of these three sites, and reads the login cookie described above. |
| Optional host permissions (`http://*/*`, `https://*/*`) | Requested at runtime for the single address of the user's own Lima server, which can be any address (a home network IP, a hostname, a domain). The extension asks the browser for that one address only, never for all sites. |

**Remote code**: No, the extension does not use remote code.

**Data usage** (the "what user data do you collect" boxes):
- Tick **Authentication information** (the login cookie), **Website content** is not collected; nothing else.
- Check all three certifications: not sold to third parties, not used for unrelated purposes, not used for creditworthiness or lending.

If the form wants it in one sentence: "The extension collects nothing itself. When the user imports files from MakerWorld or Printables, their own login for that site is sent to the Lima server address they entered, and nowhere else."

**Privacy policy URL**: https://github.com/naxhh/LiMa/blob/main/extension/PRIVACY.md

## Distribution tab

**Visibility**: Unlisted  
**Regions**: all regions

## Test instructions (the "Test instructions" box, if shown)

```
The extension needs a Lima server to talk to, which reviewers can run with Docker:
docker run -p 6767:6767 -v lima-library:/library -v lima-state:/state ghcr.io/naxhh/lima:latest
Then open the extension's options page, enter http://localhost:6767 and press Save, allow access when asked, and open any model page on printables.com, e.g. https://www.printables.com/model/3161-3d-benchy and click the toolbar icon. Importing files from Printables and MakerWorld needs the tester to be signed in to those sites; importing images only does not.
```
