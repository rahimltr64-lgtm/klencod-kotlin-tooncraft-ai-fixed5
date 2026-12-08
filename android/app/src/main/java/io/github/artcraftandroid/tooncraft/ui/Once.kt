package io.github.artcraftandroid.tooncraft.ui

/**
 * [action] the first time it is called, never again: a field's Done and the focus it then loses
 * both end one edit, which must be taken once (a project renamed twice under the name it had
 * before failed, its file already moved).
 */
class Once(private val action: () -> Unit) {
    private var done = false

    operator fun invoke() {
        if (done) return
        done = true
        action()
    }
}
