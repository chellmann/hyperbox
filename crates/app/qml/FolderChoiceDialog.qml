import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// Settings › Accounts › an IMAP account › "Folders": the account's folders as a tree of check
// boxes. A box changes the folder and every folder under it. `show(folders)` opens it with
// MailService.folderChoices; `saved` gives the ids of the folders that are off.
Dialog {
    id: root

    // [{ id, label, folder, depth, group, parent, hidden }], each parent before its sub-folders.
    property var folders: []
    // The ids that are off, as { id: true }.
    property var off: ({})
    readonly property alias list: list

    signal saved(var ids)

    function show(choices) {
        const hidden = {}
        for (const f of choices) if (f.hidden) hidden[f.id] = true
        off = hidden
        folders = choices
        open()
    }
    // The ids of the row and of the rows under it; a group has none of its own.
    function branch(index) {
        const ids = []
        for (let i = index; i < folders.length && (i === index || folders[i].depth > folders[index].depth); i++)
            if (!folders[i].group) ids.push(folders[i].id)
        return ids
    }
    function toggle(index) {
        const ids = branch(index)
        const hide = ids.every(id => !off[id])
        const next = Object.assign({}, off)
        for (const id of ids) {
            if (hide) next[id] = true
            else delete next[id]
        }
        off = next
    }

    title: qsTr("Choose folders")
    body: qsTr("Hyperbox shows and syncs only these folders. Nothing changes on the server or in other mail apps.")
    confirmText: qsTr("Save")
    cardWidth: 480
    onAccepted: saved(Object.keys(off))

    fields: ListView {
        id: list
        objectName: "folderChoiceList"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(contentHeight, Theme.px(360), (root.parent?.height ?? 800) - 320)
        clip: true
        reuseItems: true
        interactive: false
        boundsBehavior: Flickable.StopAtBounds
        // The rows stay when a box changes: only `off` does.
        model: root.folders
        WheelScroller { flickable: list }

        delegate: T.AbstractButton {
            id: row
            required property var modelData
            required property int index
            readonly property var ids: root.branch(index)
            readonly property int shown: ids.filter(id => !root.off[id]).length

            width: ListView.view.width
            implicitHeight: 32
            leftPadding: 8 + 20 * Math.min(modelData.depth, 6)
            rightPadding: 8
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            Accessible.ignored: true
            onClicked: root.toggle(index)
            background: Rectangle {
                radius: Theme.radiusMd
                color: row.hovered ? Theme.surfaceHover : "transparent"
            }
            contentItem: RowLayout {
                spacing: 10
                Checkbox {
                    id: box
                    text: row.modelData.folder
                    checkable: false
                    checked: row.shown === row.ids.length
                    mixed: row.shown > 0 && row.shown < row.ids.length
                    onActiveFocusChanged: if (activeFocus) list.positionViewAtIndex(row.index, ListView.Contain)
                    onClicked: root.toggle(row.index)
                }
                Label {
                    Layout.fillWidth: true
                    style: Theme.text.control
                    color: row.shown > 0 ? Theme.fg : Theme.fgMuted
                    elide: Text.ElideRight
                    text: row.modelData.label
                }
            }
        }
    }
}
