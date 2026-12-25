import QtQuick
import QtTest
import QtQuick.Templates as T
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"
import "../../../ui/tests/support/reveal.js" as Scroll

// Run by crates/app/tests/qml.rs. Settings › Accounts › an IMAP account, "Folders": "Choose…"
// asks for the folders; the dialog shows them as a tree; a click on a parent hides every folder
// under it, a click on one of them makes the parent mixed; Save gives the hidden ids, Cancel
// nothing; a Gmail account has no row.
Item {
    id: test
    readonly property bool busy: driver.busy
    width: 760
    height: 900

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function findBy(item, match) {
        for (const c of item.children) {
            if (!c.visible) continue
            if (match(c)) return c
            const found = findBy(c, match)
            if (found) return found
        }
        return null
    }
    function click(item) {
        check(item !== null, "a control to click")
        if (item) events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function button() { return findBy(page, c => c.objectName === "chooseFolders") }
    function box(folder) {
        return findBy(dialog.list.contentItem, c => c.mixed !== undefined && c.text === folder)
    }
    function press(text) {
        click(findBy(T.Overlay.overlay, c => c.clicked !== undefined && c.text === text))
    }
    function off() { return Object.keys(dialog.off).sort().join() }
    TestEvent { id: events }

    readonly property var imap: ({ id: 4, tone: 2, name: "Work", address: "someone@example.com",
        provider: "generic", signIn: "password", server: "imap.example.com", folderPicker: true, addresses: [] })
    readonly property var folders: [
        { id: "", label: "shared", folder: "shared", depth: 0, group: true, parent: true, hidden: false },
        { id: "s/ana/INBOX", label: "Inbox", folder: "shared/Inbox", depth: 1, group: false, parent: false, hidden: false },
        { id: "s/ana/Bills", label: "Bills", folder: "shared/Bills", depth: 1, group: false, parent: false, hidden: false },
        { id: "Travel", label: "Travel", folder: "Travel", depth: 0, group: false, parent: false, hidden: true }]
    property int asked: 0
    property var saves: []

    AccountPage {
        id: page
        anchors.fill: parent
        account: test.imap
        accounts: [test.imap]
        onFoldersRequested: test.asked++
        onHiddenFoldersChosen: ids => test.saves.push(ids.slice().sort().join())
    }
    readonly property var dialog: page.folderDialog

    StepDriver {
        id: driver
        windows: [test.Window.window]
        steps: [
            { what: "the row", until: () => test.button() !== null,
              then: () => { Scroll.reveal(test.button()); test.click(test.button()) } },
            { what: "it asks for the folders", until: () => test.asked === 1,
              then: () => test.dialog.show(test.folders) },
            { what: "the tree", until: () => test.dialog.opened && test.box("Travel") !== null,
              then: () => {
                  check(test.box("shared").checked && !test.box("Travel").checked, "the boxes follow the choice")
                  test.click(test.box("shared"))
              } },
            { what: "a parent hides its folders", until: () => test.off() === "Travel,s/ana/Bills,s/ana/INBOX",
              then: () => test.click(test.box("shared/Bills")) },
            { what: "one of them shows again", until: () => test.off() === "Travel,s/ana/INBOX",
              then: () => {
                  check(test.box("shared").mixed && !test.box("shared").checked, "the parent is mixed")
                  test.press("Save")
              } },
            { what: "Save gives the hidden ids", until: () => test.saves.length === 1 && !test.dialog.visible,
              then: () => {
                  check(test.saves[0] === "Travel,s/ana/INBOX", "got " + test.saves[0])
                  test.dialog.show(test.folders)
              } },
            { what: "it opens with the saved choice", until: () => test.dialog.opened && test.off() === "Travel",
              then: () => { test.click(test.box("Travel")); test.press("Cancel") } },
            { what: "Cancel saves nothing", until: () => !test.dialog.visible,
              then: () => {
                  check(test.saves.length === 1, "no second save")
                  page.account = Object.assign({}, test.imap, { provider: "google", signIn: "google", folderPicker: false })
              } },
            { what: "a Gmail account has no row", until: () => test.button() === null, then: () => {} },
        ]
    }
}
