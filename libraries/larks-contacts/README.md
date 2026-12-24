# larks-contacts

The phone's contacts, read from a folder of vCard files:
`$XDG_DATA_HOME/contacts`, else `~/.local/share/contacts`. Messages names its
conversations with them; Calls writes them, and vdirsyncer can
sync the folder with a CardDAV server later.

- `Contacts::load` reads every `.vcf` file in the folder, vCard 2.1, 3.0
  and 4.0:
  FN (else N), each TEL with its type, and PHOTO inline in base64 or from a
  `file:` URI. Several cards per file are fine. Subfolders one level down
  are read too, as vdirsyncer keeps one collection per subfolder; a contact
  in two collections, by UID, is taken once.
- `Contacts::find` gives the contact a number reaches. `same_number` is the
  rule, the one dmail files conversations by: the last 9 digits match, or the
  whole numbers when either has fewer than 7. `dialable` turns a written
  number into the form dmail takes.
- `Contacts::extend` adds cards that are in no file, such as an app's
  samples, in name order with the rest.
- `create`, `update` and `remove` write a contact. An update keeps every line
  of the card it does not change. Files are replaced whole, never half written.
- `Import` works out what a file of cards would change, then does it: new
  people, and numbers and addresses known people lack.
- `Watch` follows the folder and its collections with inotify, their creation
  and removal too, and wakes once per burst of changes, so a sync rereads the
  folder once.

No dependency parses vCards: the subset above is in
`src/vcard.rs`. `async-io` drives the inotify descriptor, so `Watch` works
under GPUI's executors and under `futures_lite::future::block_on`.
