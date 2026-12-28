# Build a notes app

Build on the project from `hl new --app`. The app shows notes from a
server. You can add a note and delete it from the window. The server
keeps the notes in a SQLite database file.

The [finished workspace](../tests/guide) contains the files from the
guide. Use the package versions in the root manifest.

## 1. Create and run the project

```sh
hl new notes --app
cd notes
```

Open `hilen.toml`. A manifest tells Hilen what to build and what
packages it needs. This one defines a workspace, which groups three
packages in one project.

```toml
[workspace]
members = ["api", "server", "app"]

[dependencies]
db = "1.2.0"
sqlite = "1.1.2"
ui = "0.2.2"
web = "1.4.5"

[apple]
bundle-id = "org.example.notes"
macos-version = "0.1.0"

[app-store]
project = "app"
version = "0.1.0"
build = "1"
```

- `api/messages.hl` describes the request for a message and the reply.
  Both programs use these definitions.
- `server/main.hl` starts the server. It reads a message from SQLite.
  `server/migrations/001_messages.sql` creates the table and adds the
  first message.
- `app/main.hl` opens a window. Its button asks the server for the
  message.

Each member has its own `hilen.toml`. For example, `api/hilen.toml`
lists `web` by name to take its version from the root
manifest.

```toml
[package]
name = "api"

[dependencies]
web
```

A type can define `static default -> Self`. An omitted struct field calls
its type's default unless the field has its own initializer. Use
`Type.default` to call it directly. `Weak<T>` defaults to an empty reference.
Each defaulted `Channel<T>` field gets a fresh channel.

Run the server from the workspace root.

```sh
hl run server
```

Leave it running. Open another terminal in the workspace root and run
the app.

```sh
hl run app
```

Press **Load message**. The window shows **Hello from the server**.
Close the window when you are ready to edit the project. Stop the
server with Ctrl+C before starting it again after an edit.

## 2. Accept a note

An endpoint pairs an HTTP method and path with the types of its input
and reply. Add `api/add_note.hl`. The input carries the text the user
entered. The reply carries the note text and its ID.

```hilen
import web { Endpoint Method }

NewNote { body: Text }
Note { id: I64 body: Text }

ADD_NOTE = Endpoint<NewNote, Note> {
    method: Method.Post
    path: "/api/notes"
}
```

Append these names to `api/export.hl` so the other packages can use them.

```text
NewNote
Note
ADD_NOTE
```

Add `server/add_note.hl`. For now, echo the note with a sample ID.
`Failure.Public` gives the client an HTTP status and an error message.

```hilen
import api
import web { Failure }
import std.text

note_body(input: NewNote) -> Result<Text, Failure> {
    body = input.body.trim.clone()
    if body.is_empty {
        return Err(Failure.Public(400 "write a note first"))
    }
    Ok(body)
}

add_note(input: NewNote) -> Result<Note, Failure> {
    body = note_body(input)?
    Ok(Note { id: 0 body: body })
}
```

In `server/main.hl`, add this registration just after the one for
`READ_MESSAGE`. The router picks the handler for the request. The
argument `a` is the decoded `NewNote`.

```hilen
    router.on(ADD_NOTE) { add_note(a) }?
```

Restart the server with `hl run server`. Send a note and then send
one with no text.

```sh
curl -i -H 'Content-Type: application/json' \
  -d '{"body":"Call Lee"}' http://127.0.0.1:8080/api/notes
curl -i -H 'Content-Type: application/json' \
  -d '{"body":""}' http://127.0.0.1:8080/api/notes
```

The first request returns status 200 and a note with ID 0. The second
returns status 400 and the message **write a note first**.

## 3. Save and list notes

Add `server/migrations/002_notes.sql` beside `001_messages.sql`.
A migration is a numbered change to the database. This one creates the
notes table and gives you one note to read.

```sql
CREATE TABLE notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    body TEXT NOT NULL
);
INSERT INTO notes (body) VALUES ('Buy bread');
```

Move the database setup into `server/storage.hl`. The call to
`embed_folder` includes the migration files in the server build.
`db.migrate_folder` applies pending files in order and records them
in `_hl_migrations`.

```hilen
import db
import sqlite
import std.file

open_notes(path: Text) -> Result<db.Database> {
    connection = sqlite.open_database(path)?
    db.migrate_folder(connection, embed_folder("migrations"), "_hl_migrations")?
    Ok(connection)
}
```

In `server/main.hl`, replace the lines that open the database and
call `db.migrate_folder` with this line. Remove the `sqlite` and
`std.file` imports from `main.hl`.

```hilen
    connection = open_notes(config.database_path)?
```

Keep `note_body` in `server/add_note.hl`. Add the `db` import and
replace `add_note` with this version. `db.bind` passes the note text
as a value for `$1`. The insert returns the saved row. `first<Note>`
reads that row as a `Note` and returns an option because a query can
return no rows.

```hilen
import db
```

```hilen
add_note(connection: db.Database, input: NewNote) -> Result<Note, Failure> {
    body = note_body(input)?
    row = connection.first<Note>("INSERT INTO notes (body) VALUES ($1) RETURNING id, body", [db.bind(body)])?
    row.ok_or(Failure.Inner("insert did not return a note"))
}
```

Replace the `READ_MESSAGE` and `ADD_NOTE` registrations with these
lines. Each handler keeps its own handle to the same open database.
Cloning the handle keeps the original available for the next handler.

```hilen
    message_connection = connection.clone()
    router.on_empty(READ_MESSAGE) { read_message(message_connection, a.id) }?
    add_connection = connection.clone()
    router.on(ADD_NOTE) { add_note(add_connection, a) }?
```

Add `api/list_notes.hl` and append `NoteList` and `LIST_NOTES` to
`api/export.hl`.

```hilen
import web { Empty Endpoint Method }

NoteList { notes: [Note] }

LIST_NOTES = Endpoint<Empty, NoteList> {
    method: Method.Get
    path: "/api/notes"
}
```

Add `server/list_notes.hl`. The database maps each result row to a
`Note`.

```hilen
import api
import db
import web { Failure }

list_notes(connection: db.Database) -> Result<NoteList, Failure> {
    notes = connection.mapped<Note>("SELECT id, body FROM notes ORDER BY id", [])?
    Ok(NoteList { notes: notes })
}
```

Register the list handler after `ADD_NOTE`. Use `on_empty` because
this request has no body.

```hilen
    list_connection = connection.clone()
    router.on_empty(LIST_NOTES) { list_notes(list_connection) }?
```

Restart the server. Send the first POST from step 2 again. The reply
now has a database ID. Read the notes with a GET request.

```sh
curl -sS http://127.0.0.1:8080/api/notes
```

The reply contains **Buy bread** and **Call Lee**. Restart the server
and read the list again. Both notes are still there. The migration
records keep **Buy bread** from being added again.

## 4. Delete a note by ID

Add `api/delete_note.hl` and append `NotePath` and `DELETE_NOTE` to
`api/export.hl`. The named part `:id` matches the `id` field of
`NotePath`. The router turns the path text into an `I64`.

```hilen
import web { Empty Endpoint Method }

NotePath { id: I64 }

DELETE_NOTE = Endpoint<Empty, Empty, NotePath> {
    method: Method.Delete
    path: "/api/notes/:id"
}
```

Add `server/delete_note.hl`. The query returns the ID of the row it
deleted. When no row matches, the handler returns status 404.

```hilen
import db
import web { Empty Failure }

delete_note(connection: db.Database, id: I64) -> Result<Empty, Failure> {
    row = connection.first<NoteId>("DELETE FROM notes WHERE id = $1 RETURNING id", [db.bind(id)])?
    row {
        Some(_) Ok(Empty {})
        None Err(Failure.Public(404 "note not found"))
    }
}

NoteId { id: I64 }
```

Register the delete handler after `LIST_NOTES`. The request has no body.
The handler receives the path value as `a`.

```hilen
    router.on_empty(DELETE_NOTE) { delete_note(connection, a.id) }?
```

Restart the server. On a fresh database that followed the guide,
**Call Lee** has ID 2. If yours has a different ID, use the number
from the list.

```sh
curl -i -X DELETE http://127.0.0.1:8080/api/notes/2
```

The first delete returns status 204 with no body. A GET request for
the list shows that the note is gone. Repeat the delete. You get
status 404 and the message **note not found**.

## 5. Set the server environment

The generated server already uses `from_env<Config>`. Keep that
call as the server grows. It reads environment variables using the
config field names in uppercase. The defaults apply when the
variables are absent.

Move the original `read_message` function and its imports to
`server/messages.hl`.

```hilen
import api
import db
import web { Failure }

read_message(connection: db.Database, id: I64) -> Result<MessageReply, Failure> {
    row = connection.first<MessageReply>("SELECT message FROM messages WHERE id = $1", [db.bind(id)])?
    row.ok_or(Failure.Public(404 "message not found"))
}
```

Use this full `server/main.hl` with all four routes.

```hilen
import api
import web { PublicRouter }
import std { net system }

Config {
    port: I64 = 8080
    database_path: Text = "messages.db"
}

async main {
    config = from_env<Config>()?
    connection = open_notes(config.database_path)?

    router = PublicRouter {}
    message_connection = connection.clone()
    router.on_empty(READ_MESSAGE) { read_message(message_connection, a.id) }?
    add_connection = connection.clone()
    router.on(ADD_NOTE) { add_note(add_connection, a) }?
    list_connection = connection.clone()
    router.on_empty(LIST_NOTES) { list_notes(list_connection) }?
    router.on_empty(DELETE_NOTE) { delete_note(connection, a.id) }?
    listener = tcp_listen("127.0.0.1", config.port)?
    web.serve_router(listener, router).await?
}
```

Stop the server and run it on port 8081 with a new database file.

```sh
PORT=8081 DATABASE_PATH=other.db hl run server
```

In the other terminal, read the new database through the server.

```sh
curl -sS http://127.0.0.1:8081/api/notes
```

The reply contains the seed note **Buy bread**. The database from
the previous steps is in `messages.db`. Stop this server and start
`hl run server` again to use the default port and database for the
rest of the guide.

## 6. Show and add notes in the window

Add `app/notes_client.hl`. The client uses the same endpoint types
as the server. If you use a custom `PORT`, set it for the app too.

```hilen
import api
import web
import std.system

Config { port: I64 = 8080 }

notes_client -> Result<web.HttpsClient> {
    config = from_env<Config>()?
    Ok(web.http_at("127.0.0.1", config.port))
}

async fetch_notes -> Result<NoteList> {
    client = notes_client?
    client.call(LIST_NOTES, web.Empty {}).await
}

async save_note(body: Text) -> Result<Note> {
    client = notes_client?
    client.call(ADD_NOTE, NewNote { body: body }).await
}
```

Replace `app/main.hl` with the screen below. A view is a part of the
window. The screen places a table, a text field and two buttons.
The theme constants give the background and text a color for light
and dark appearance.

The `on_tap` methods connect the buttons to the screen methods.
`loader.load` starts each request off the main thread. The screen
gets the result back on the main thread, where it can change the
table and text field.

```hilen
import api
import ui
import std.text

const PAGE_FILL = theme_hex(0xf2f2f6, 0x111113)
const PAGE_INK = theme_hex(0x1c1c1e, 0xf2f2f5)

NotesScreen: View {
    loader: View
    table: TableView
    field: TextField
    add: Button
    refresh: Button
    status: Label
    notes: [Note] = []
    busy: Bool = false
}

NotesScreen {
    setup {
        set_theme_fill(PAGE_FILL)
        field.placeholder = "New note"
        field.place.t(12).l(12).r(192).h(36)
        add.set_text("Add")
        add.place.t(12).r(104).w(80).h(36)
        add.on_tap(add_note)
        refresh.set_text("Refresh")
        refresh.place.t(12).r(12).w(84).h(36)
        refresh.on_tap(refresh_notes)
        status.set_theme_ink(PAGE_INK)
        status.set_text("Use Refresh to load notes")
        status.place.lr(12).t(54).h(32)
        table.place.lr(12).t(92).b(12)
        table.drag_enabled = true
    }

    refresh_notes {
        if busy {
            return
        }
        busy = true
        status.set_text("Loading notes")
        _ = loader.load(fetch_notes(), show_notes)
    }

    show_notes(reply: Result<NoteList>) {
        busy = false
        reply {
            Ok(list) {
                notes = list.notes
                render_notes()
            }
            Err(reason) { status.set_text(reason) }
        }
    }

    add_note {
        if busy {
            return
        }
        body = field.text.trim.clone()
        if body.is_empty {
            status.set_text("Write a note first")
            return
        }
        busy = true
        field.input_enabled = false
        _ = loader.load(save_note(body), show_added)
    }

    show_added(reply: Result<Note>) {
        busy = false
        field.input_enabled = true
        reply {
            Ok(note) {
                notes.append(note)
                field.clear()
                render_notes()
            }
            Err(reason) { status.set_text(reason) }
        }
    }

    render_notes {
        rows: [TableRow] = []
        for note in notes {
            rows.append(TableRow { title: note.body.clone() height: 40 background: PAGE_FILL.light })
        }
        table.reload(rows)
        status.set_text("Notes: {notes.count}")
    }
}

main {
    ui.run<NotesScreen>("Notes", 500, 360)?
}
```

Run `hl run app` while the server is running. Press **Refresh**.
The table shows **Buy bread**. Enter a note and press **Add**. It
appears in the table and the field clears. Press **Add** with an
empty field to see **Write a note first**.

## 7. Confirm a delete in a dialog

Add `app/delete_dialog.hl`. A `ModalLayer` covers the window
and blocks taps on the screen behind it. The buttons
are placed inside its card. The screen keeps the note ID so it
can delete the same note when the user confirms.

```hilen
import api
import ui
import web

DeleteDialog: ModalLayer {
    question: Label
    cancel_button: Button
    delete_button: Button
}

NotesScreen {
    pick_note {
        if busy {
            return
        }
        index = table.index_at(interaction.pointer_position)
        note = notes.get(index) else {
            return
        }
        ask_delete(note)
    }

    ask_delete(note: Note) {
        delete_id = note.id
        dialog.card.set_theme_fill(PAGE_FILL)
        dialog.question.set_theme_ink(PAGE_INK)
        dialog.question.set_text("Delete this note?")
        dialog.question.place.lr(12).t(12).h(32)
        dialog.cancel_button.set_text("Cancel")
        dialog.cancel_button.place.l(12).b(12).w(108).h(36)
        dialog.delete_button.set_text("Delete")
        dialog.delete_button.place.r(12).b(12).w(108).h(36)
        dialog.present(260, 110, 0.35, true)
    }

    close_dialog { dialog.dismiss() }

    remove_note {
        dialog.dismiss()
        busy = true
        _ = loader.load(erase_note(delete_id), show_removed)
    }

    show_removed(reply: Result<I64>) {
        busy = false
        reply {
            Ok(id) {
                notes.retain { a.id != id }
                render_notes()
            }
            Err(reason) { status.set_text(reason) }
        }
    }
}

async erase_note(id: I64) -> Result<I64> {
    client = notes_client?
    client.call(DELETE_NOTE, web.Empty {}, NotePath { id: id }).await?
    Ok(id)
}
```

Add these fields to `NotesScreen` in `app/main.hl`.

```hilen
    dialog: DeleteDialog
    delete_id: I64 = 0
```

Add these registrations at the end of `setup`. Tapping a table
row opens the dialog. The dialog buttons call the methods on the
screen.

```hilen
        table.on_tap(pick_note)
        dialog.cancel_button.on_tap(close_dialog)
        dialog.delete_button.on_tap(remove_note)
```

Run `hl run app` and load the notes. Tap a row. The window
dims and shows **Delete this note?**. Press **Cancel** to keep
the note. Tap it again and press **Delete**. The row disappears.
Press **Refresh** to read the list from the server again.

## 8. Test the server and the screen

Add `server/notes_tests.hl`. The test uses a temporary SQLite
database in memory. It applies the same migrations as the server
and uses the server's note functions.

```hilen
import api
import web { Failure }

test notes_can_be_added_listed_and_deleted {
    connection = open_notes(":memory:")?
    initial = list_notes(connection)!
    expect(initial.notes.count == 1)
    expect(initial.notes[0].body == "Buy bread")

    add_note(connection, NewNote { body: " " }) {
        Err(failure) { expect(failure.response.status == 400) }
        Ok(_) { expect(false) }
    }

    note = add_note(connection, NewNote { body: "Call Lee" })!
    saved = list_notes(connection)!
    expect(saved.notes.count == 2)
    expect(saved.notes[1].id == note.id)
    expect(saved.notes[1].body == "Call Lee")

    _ = delete_note(connection, note.id)!
    remaining = list_notes(connection)!
    expect(remaining.notes.count == 1)
    delete_note(connection, note.id) {
        Err(failure) { expect(failure.response.status == 404) }
        Ok(_) { expect(false) }
    }
}
```

Add `app/notes_tests.hl`. It opens the real screen in a test
scene with no desktop window. `scene.tap` sends a tap to the
center of the Cancel button. This test needs no server.

```hilen
import api
import ui

test cancel_keeps_the_note {
    scene = ui.new_test<NotesScreen>("cancel_keeps_the_note", 500, 360)?
    note = Note { id: 1 body: "Buy bread" }
    scene.root.notes.append(note.clone())
    scene.root.render_notes()
    scene.root.ask_delete(note)
    expect(not scene.root.dialog.hidden)
    scene.tap(scene.root.dialog.cancel_button.weak_view)?
    expect(scene.root.dialog.hidden)
    expect(scene.root.notes.count == 1)
}
```

Run both tests from the workspace root.

```sh
hl test .
```

Look for `ok notes_can_be_added_listed_and_deleted` and
`ok cancel_keeps_the_note`.

## 9. Build the workspace

From the workspace root, run

```sh
hl build .
```

Hilen builds the API library at `api/api.hllib`, the server at
`server/target/server` and the app at `app/target/app`.

The root manifest keeps the workspace members and the shared
dependency versions. It also holds the Apple app identity.
`[apple].bundle-id` identifies the app. `[apple].macos-version`
is the macOS app version. `[app-store].project` selects the app
member, while `version` and `build` give its App Store version
and build number. The app member's manifest holds its display name.
