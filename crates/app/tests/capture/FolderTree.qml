import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// Capture driver for the folder tree of an IMAP account with shared mailboxes: the sidebar and
// the "Choose folders" dialog.
//   hb.py capture crates/app/tests/capture/FolderTree.qml /tmp/folder-tree-dark.png 1280 800 dark
Rectangle {
    id: test
    property bool busy: true
    width: 1280
    height: 800
    color: Theme.canvas

    readonly property var account: ({ id: 4, tone: 2, name: "Work", address: "someone@example.com",
        provider: "generic", signIn: "password", server: "imap.example.com · smtp.example.com",
        folderPicker: true, addresses: [] })
    readonly property var folders: [
        ["Invoices", 0, false, false, 0], ["shared", 0, true, true, -1], ["shared/ana@example.com", 1, true, true, -1],
        ["shared/ana@example.com/Inbox", 2, false, true, 3], ["shared/ana@example.com/Inbox/Bills", 3, false, false, 0],
        ["shared/bob@example.com", 1, true, true, -1], ["shared/bob@example.com/Inbox", 2, false, false, 0],
        ["Travel", 0, false, true, 0], ["Travel/2026", 1, false, false, 0]
    ].map(([folder, depth, group, parent, count]) => ({ key: "", id: group ? "" : folder, folder: folder,
        label: folder.split("/").pop(), icon: "folder", depth: depth, group: group, parent: parent, count: count,
        hidden: folder === "shared/bob@example.com/Inbox" || folder === "shared/ana@example.com/Inbox/Bills" }))

    RowLayout {
        anchors.fill: parent
        spacing: 0
        Sidebar {
            selectedAccount: 4
            selectedFolder: "shared/ana@example.com/Inbox"
            accounts: [Object.assign({ rows: [{ key: "inbox", folder: "", label: "Inbox", icon: "inbox", depth: 0, count: 0 }].concat(test.folders) }, test.account)]
            closedFolders: ({ "4:travel": true })
        }
        AccountPage {
            id: page
            Layout.fillWidth: true
            Layout.fillHeight: true
            account: test.account
            accounts: [test.account]
        }
    }
    Timer {
        running: true
        interval: 100
        onTriggered: { page.folderDialog.show(test.folders); opened.start() }
    }
    Timer { id: opened; interval: 500; onTriggered: test.busy = false }
}
